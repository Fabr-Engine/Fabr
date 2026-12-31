//! Script engine: instantiates runtime scripts attached to scene objects and drives their
//! Start/Update hooks, hot-reloading Lua files and Rust cdylibs when they change.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use fabr_core::Handle;
use fabr_physics::{CollisionEvent, CollisionKind, PhysicsWorld, TriggerEvent, TriggerKind};
use fabr_scene::{Scene, ScriptComponent};
use fabr_world::{World, WorldObject};

use crate::csharp_host::CsPlugin;
#[cfg(feature = "lua")]
use crate::lua::LuaBehaviour;
use crate::runtime::{Op, Runtime};
#[cfg(feature = "rust")]
use crate::rust_host::RustPlugin;
use crate::value::Value;

enum Host {
    #[cfg(feature = "lua")]
    Lua(LuaBehaviour),
    #[cfg(feature = "rust")]
    Rust {
        id: u64,
    },
    Cs {
        id: i64,
    },
}

struct Instance {
    object: u64,
    name: String,
    path: PathBuf,
    host: Host,
    error: Option<String>,
    awake: bool,
    enabled_active: bool,
    started: bool,
}

pub struct ScriptEngine {
    runtime: Runtime,
    instances: Vec<Instance>,
    #[cfg(feature = "rust")]
    plugins: HashMap<PathBuf, RustPlugin>,
    cs_plugins: HashMap<PathBuf, CsPlugin>,
    physics: PhysicsWorld,
    accumulator: f32,
    errors: Vec<String>,
    script_scan_revision: u64,
    failed_scripts: HashMap<(u64, String), Option<std::time::SystemTime>>,
    audio_seen: HashSet<u64>,
}

fn is_plugin_extension(path: &std::path::Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("so") | Some("dylib") | Some("dll")
    )
}

impl ScriptEngine {
    pub fn new(scene: &Scene) -> Self {
        let (world, _map) = World::from_scene(scene);
        let runtime = Runtime::new(world);
        let mut engine = Self {
            runtime,
            instances: Vec::new(),
            #[cfg(feature = "rust")]
            plugins: HashMap::new(),
            cs_plugins: HashMap::new(),
            physics: PhysicsWorld::new(),
            accumulator: 0.0,
            errors: Vec::new(),
            script_scan_revision: u64::MAX,
            failed_scripts: HashMap::new(),
            audio_seen: HashSet::new(),
        };
        engine.discover_scripts();
        engine.refresh_lifecycle();
        engine
    }

    fn load_host(&mut self, object: u64, path: &Path, name: &str) -> Result<Host, String> {
        let _ = name;
        match path.extension().and_then(|e| e.to_str()) {
            Some("lua") => {
                #[cfg(feature = "lua")]
                {
                    LuaBehaviour::load(&self.runtime, object, path)
                        .map(Host::Lua)
                        .map_err(|e| e.to_string())
                }
                #[cfg(not(feature = "lua"))]
                {
                    let _ = name;
                    Err("Lua runtime not included in this build".to_owned())
                }
            }
            Some(_) if is_plugin_extension(path) => {
                #[cfg(feature = "rust")]
                {
                    if !self.plugins.contains_key(path) {
                        let plugin = RustPlugin::load(path)?;
                        self.plugins.insert(path.to_owned(), plugin);
                    }
                    let plugin = self.plugins.get(path).expect("just inserted");
                    let id = plugin.create(&self.runtime, object);
                    Ok(Host::Rust { id })
                }
                #[cfg(not(feature = "rust"))]
                {
                    let _ = name;
                    Err("Rust gameplay runtime not included in this build".to_owned())
                }
            }
            Some("cs") => {
                if self
                    .cs_plugins
                    .get(path)
                    .is_some_and(crate::csharp_host::CsPlugin::changed)
                {
                    self.reload_cs_plugin(&path.to_path_buf());
                }
                if !self.cs_plugins.contains_key(path) {
                    let plugin = CsPlugin::load(path)?;
                    self.cs_plugins.insert(path.to_owned(), plugin);
                }
                let plugin = self.cs_plugins.get(path).expect("just inserted");
                let id = plugin.create(&self.runtime, object);
                if id == 0 {
                    return Err("C# behaviour constructor failed".to_owned());
                }
                Ok(Host::Cs { id })
            }
            Some(ext) => Err(format!("no script host for .{ext}")),
            None => Err("script path has no extension".to_owned()),
        }
    }

    /// Scans the runtime world for `ScriptComponent`s when its structure changed: starts
    /// scripts on objects created at runtime (prefab instances, `SetScript`, added
    /// components) and stops instances whose component was removed or whose path changed.
    fn discover_scripts(&mut self) {
        let (revision, found) = self.runtime.with_state(|s| {
            let found: Vec<(u64, String, String)> = if s.world.has_column::<ScriptComponent>() {
                s.world
                    .objects()
                    .filter_map(|(h, o)| {
                        let script = s.world.get::<ScriptComponent>(h)?;
                        if script.script.trim().is_empty() {
                            return None;
                        }
                        Some((h.bits(), o.name.clone(), script.script.clone()))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            (s.world.revision(), found)
        });
        if revision == self.script_scan_revision && self.failed_scripts.is_empty() {
            return;
        }
        self.script_scan_revision = revision;
        let mut index = 0;
        while index < self.instances.len() {
            let object = self.instances[index].object;
            let path = self.instances[index].path.to_string_lossy().into_owned();
            let keep = found
                .iter()
                .any(|(h, _, script)| *h == object && *script == path);
            if keep {
                index += 1;
            } else {
                self.drop_instance(index);
            }
        }
        self.failed_scripts.retain(|(object, script), _| {
            found
                .iter()
                .any(|(handle, _, path)| handle == object && path == script)
        });
        for (object, name, script) in found {
            if self
                .instances
                .iter()
                .any(|instance| instance.object == object)
            {
                continue;
            }
            let path = PathBuf::from(&script);
            let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            if let Some(cached) = self.failed_scripts.get(&(object, script.clone()))
                && *cached == mtime
            {
                continue;
            }
            match self.load_host(object, &path, &name) {
                Ok(host) => {
                    self.failed_scripts.remove(&(object, script));
                    self.instances.push(Instance {
                        object,
                        name,
                        path,
                        host,
                        error: None,
                        awake: false,
                        enabled_active: false,
                        started: false,
                    });
                }
                Err(err) => {
                    self.failed_scripts.insert((object, script), mtime);
                    let msg = format!("{} [{}]: {err}", name, path.display());
                    self.errors.push(msg);
                }
            }
        }
        self.auto_play_audio();
    }

    fn drop_instance(&mut self, index: usize) {
        if self.instances[index].enabled_active {
            self.instances[index].enabled_active = false;
            self.call_on_disable(index);
        }
        let runtime = self.runtime.clone();
        let object = self.instances[index].object;
        let result: Result<(), String> = match &self.instances[index].host {
            #[cfg(feature = "lua")]
            Host::Lua(lua) => lua.on_destroy(),
            #[cfg(feature = "rust")]
            Host::Rust { id } => {
                if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                    plugin.on_destroy(&runtime, *id, object);
                    plugin.destroy(*id);
                }
                Ok(())
            }
            Host::Cs { id } => {
                if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                    plugin.on_destroy(&runtime, *id, object);
                    plugin.destroy(*id);
                }
                Ok(())
            }
        };
        if let Err(err) = result {
            self.record_error(index, err);
        }
        self.instances.remove(index);
    }

    fn auto_play_audio(&mut self) {
        let runtime = self.runtime.clone();
        let (handles, live) = runtime.with_state(|s| {
            let mut handles = Vec::new();
            let mut live = HashSet::new();
            for (h, _) in s.world.objects() {
                let bits = h.bits();
                live.insert(bits);
                let Some(source) = s.world.get::<fabr_scene::AudioSource>(h) else {
                    continue;
                };
                if source.play_on_awake
                    && source.clip.as_deref().is_some_and(|p| !p.trim().is_empty())
                {
                    handles.push(bits);
                }
            }
            (handles, live)
        });
        self.audio_seen.retain(|bits| live.contains(bits));
        for handle in handles {
            if !self.audio_seen.insert(handle) {
                continue;
            }
            if let Err(err) = runtime.execute(Op::AudioPlay, &[Value::Handle(handle)]) {
                self.errors.push(format!("audio: {err}"));
            }
        }
    }

    fn is_alive(&self, object: u64) -> bool {
        let h = Handle::<WorldObject>::from_bits(object);
        self.runtime.with_state(|s| s.world.object(h).is_some())
    }

    fn is_active_in_hierarchy(&self, object: u64) -> bool {
        let h = Handle::<WorldObject>::from_bits(object);
        self.runtime.with_state(|s| {
            s.world
                .object(h)
                .is_some_and(|o| s.world.hierarchy_active(o))
        })
    }

    fn instance_active_now(&self, index: usize) -> bool {
        let object = self.instances[index].object;
        self.is_alive(object) && self.is_active_in_hierarchy(object)
    }

    /// Drives activation transitions: inactive → active runs `Awake` (first time) then
    /// `OnEnable`; active → inactive runs `OnDisable`. Newly active instances then run
    /// `Start`. All `Awake` hooks run before any `Start`. Object state is rechecked after
    /// every user callback, so an `Awake`/`OnEnable`/`Start` that deactivates or destroys the
    /// object skips the remaining hooks and `Start` is retried the next time it is active.
    fn refresh_lifecycle(&mut self) {
        let active: Vec<bool> = (0..self.instances.len())
            .map(|i| self.is_active_in_hierarchy(self.instances[i].object))
            .collect();
        let transitions: Vec<(usize, bool)> = active
            .iter()
            .enumerate()
            .filter(|&(i, &is_active)| is_active != self.instances[i].enabled_active)
            .map(|(i, &is_active)| (i, is_active))
            .collect();
        for (index, _) in transitions {
            if !self.instance_active_now(index) {
                if self.instances[index].enabled_active {
                    self.instances[index].enabled_active = false;
                    self.call_on_disable(index);
                }
                continue;
            }
            if !self.instances[index].awake {
                self.instances[index].awake = true;
                self.call_awake(index);
                if !self.instance_active_now(index) {
                    continue;
                }
            }
            if self.instances[index].enabled_active {
                continue;
            }
            self.instances[index].enabled_active = true;
            self.call_on_enable(index);
        }
        let to_start: Vec<usize> = (0..self.instances.len())
            .filter(|&i| {
                !self.instances[i].started
                    && self.instances[i].awake
                    && self.instances[i].enabled_active
                    && self.instance_active_now(i)
            })
            .collect();
        for index in to_start {
            if !self.instance_active_now(index) {
                continue;
            }
            self.instances[index].started = true;
            self.call_start(index);
        }
    }

    fn call_awake(&mut self, index: usize) {
        let runtime = self.runtime.clone();
        let object = self.instances[index].object;
        let result: Result<(), String> = match &self.instances[index].host {
            #[cfg(feature = "lua")]
            Host::Lua(lua) => lua.awake(),
            #[cfg(feature = "rust")]
            Host::Rust { id } => {
                if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                    plugin.awake(&runtime, *id, object);
                }
                Ok(())
            }
            Host::Cs { id } => {
                if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                    plugin.awake(&runtime, *id, object);
                }
                Ok(())
            }
        };
        if let Err(err) = result {
            self.record_error(index, err);
        }
    }

    fn call_start(&mut self, index: usize) {
        let runtime = self.runtime.clone();
        let object = self.instances[index].object;
        let result: Result<(), String> = match &self.instances[index].host {
            #[cfg(feature = "lua")]
            Host::Lua(lua) => lua.start(),
            #[cfg(feature = "rust")]
            Host::Rust { id } => {
                if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                    plugin.start(&runtime, *id, object);
                }
                Ok(())
            }
            Host::Cs { id } => {
                if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                    plugin.start(&runtime, *id, object);
                }
                Ok(())
            }
        };
        if let Err(err) = result {
            self.record_error(index, err);
        }
    }

    fn call_on_enable(&mut self, index: usize) {
        let runtime = self.runtime.clone();
        let object = self.instances[index].object;
        let result: Result<(), String> = match &self.instances[index].host {
            #[cfg(feature = "lua")]
            Host::Lua(lua) => lua.on_enable(),
            #[cfg(feature = "rust")]
            Host::Rust { id } => {
                if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                    plugin.on_enable(&runtime, *id, object);
                }
                Ok(())
            }
            Host::Cs { id } => {
                if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                    plugin.on_enable(&runtime, *id, object);
                }
                Ok(())
            }
        };
        if let Err(err) = result {
            self.record_error(index, err);
        }
    }

    fn call_on_disable(&mut self, index: usize) {
        let runtime = self.runtime.clone();
        let object = self.instances[index].object;
        let result: Result<(), String> = match &self.instances[index].host {
            #[cfg(feature = "lua")]
            Host::Lua(lua) => lua.on_disable(),
            #[cfg(feature = "rust")]
            Host::Rust { id } => {
                if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                    plugin.on_disable(&runtime, *id, object);
                }
                Ok(())
            }
            Host::Cs { id } => {
                if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                    plugin.on_disable(&runtime, *id, object);
                }
                Ok(())
            }
        };
        if let Err(err) = result {
            self.record_error(index, err);
        }
    }

    fn run_late_update_hooks(&mut self, dt: f32) {
        let runtime = self.runtime.clone();
        for index in 0..self.instances.len() {
            let object = self.instances[index].object;
            if !self.is_alive(object)
                || !self.is_active_in_hierarchy(object)
                || !self.instances[index].enabled_active
                || !self.instances[index].started
            {
                continue;
            }
            let result: Result<(), String> = match &self.instances[index].host {
                #[cfg(feature = "lua")]
                Host::Lua(lua) => lua.late_update(),
                #[cfg(feature = "rust")]
                Host::Rust { id } => {
                    if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                        plugin.late_update(&runtime, *id, object, dt);
                    }
                    Ok(())
                }
                Host::Cs { id } => {
                    if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                        plugin.late_update(&runtime, *id, object, dt);
                    }
                    Ok(())
                }
            };
            if let Err(err) = result {
                self.record_error(index, err);
            }
        }
    }

    /// Runs `OnDestroy` for instances whose objects were destroyed since the last call and
    /// drops them from the engine.
    fn flush_destroyed(&mut self) {
        let destroyed = self.runtime.take_destroyed();
        if destroyed.is_empty() {
            return;
        }
        let mut index = 0;
        while index < self.instances.len() {
            if !destroyed.contains(&self.instances[index].object) {
                index += 1;
                continue;
            }
            if self.instances[index].enabled_active {
                self.instances[index].enabled_active = false;
                self.call_on_disable(index);
            }
            let runtime = self.runtime.clone();
            let object = self.instances[index].object;
            let result: Result<(), String> = match &self.instances[index].host {
                #[cfg(feature = "lua")]
                Host::Lua(lua) => lua.on_destroy(),
                #[cfg(feature = "rust")]
                Host::Rust { id } => {
                    if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                        plugin.on_destroy(&runtime, *id, object);
                        plugin.destroy(*id);
                    }
                    Ok(())
                }
                Host::Cs { id } => {
                    if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                        plugin.on_destroy(&runtime, *id, object);
                        plugin.destroy(*id);
                    }
                    Ok(())
                }
            };
            if let Err(err) = result {
                self.record_error(index, err);
            }
            self.instances.remove(index);
        }
    }

    /// Runs `OnDestroy` for every remaining script (scene unload). Called on drop.
    pub fn shutdown(&mut self) {
        let runtime = self.runtime.clone();
        for index in (0..self.instances.len()).rev() {
            if self.instances[index].enabled_active {
                self.instances[index].enabled_active = false;
                self.call_on_disable(index);
            }
            let object = self.instances[index].object;
            let result: Result<(), String> = match &self.instances[index].host {
                #[cfg(feature = "lua")]
                Host::Lua(lua) => lua.on_destroy(),
                #[cfg(feature = "rust")]
                Host::Rust { id } => {
                    if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                        plugin.on_destroy(&runtime, *id, object);
                        plugin.destroy(*id);
                    }
                    Ok(())
                }
                Host::Cs { id } => {
                    if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                        plugin.on_destroy(&runtime, *id, object);
                        plugin.destroy(*id);
                    }
                    Ok(())
                }
            };
            if let Err(err) = result {
                self.record_error(index, err);
            }
        }
        self.instances.clear();
    }

    #[cfg(feature = "rust")]
    fn reload_plugin(&mut self, path: &PathBuf) {
        let Some(old) = self.plugins.remove(path) else {
            return;
        };
        for instance in &self.instances {
            if &instance.path == path
                && let Host::Rust { id } = instance.host
            {
                old.destroy(id);
            }
        }
        let new_plugin = match RustPlugin::load(path) {
            Ok(plugin) => plugin,
            Err(err) => {
                self.errors.push(format!("{}: {err}", path.display()));
                return;
            }
        };
        let runtime = self.runtime.clone();
        for instance in &mut self.instances {
            if &instance.path != path {
                continue;
            }
            if let Host::Rust { id } = &mut instance.host {
                *id = new_plugin.create(&runtime, instance.object);
                new_plugin.start(&runtime, *id, instance.object);
            }
        }
        self.plugins.insert(path.clone(), new_plugin);
    }

    #[allow(irrefutable_let_patterns)]
    fn reload_cs_plugin(&mut self, path: &PathBuf) {
        let Some(old) = self.cs_plugins.remove(path) else {
            return;
        };
        for instance in &self.instances {
            if &instance.path == path
                && let Host::Cs { id } = instance.host
            {
                old.destroy(id);
            }
        }
        let new_plugin = match CsPlugin::load(path) {
            Ok(plugin) => plugin,
            Err(err) => {
                self.errors.push(format!("{}: {err}", path.display()));
                return;
            }
        };
        let runtime = self.runtime.clone();
        for instance in &mut self.instances {
            if &instance.path != path {
                continue;
            }
            if let Host::Cs { id } = &mut instance.host {
                *id = new_plugin.create(&runtime, instance.object);
                new_plugin.start(&runtime, *id, instance.object);
            }
        }
        self.cs_plugins.insert(path.clone(), new_plugin);
    }

    fn record_error(&mut self, index: usize, err: String) {
        let instance = &mut self.instances[index];
        let msg = format!("{} [{}]: {err}", instance.name, instance.path.display());
        if instance.error.as_deref() != Some(msg.as_str()) {
            instance.error = Some(msg.clone());
            self.errors.push(msg);
        }
    }

    #[allow(irrefutable_let_patterns)]
    fn run_fixed_update(&mut self, fixed_dt: f32) {
        let runtime = self.runtime.clone();
        for index in 0..self.instances.len() {
            let object = self.instances[index].object;
            if !self.is_alive(object)
                || !self.is_active_in_hierarchy(object)
                || !self.instances[index].enabled_active
                || !self.instances[index].started
            {
                continue;
            }
            let result: Result<(), String> = match &self.instances[index].host {
                #[cfg(feature = "lua")]
                Host::Lua(lua) => lua.fixed_update(&runtime),
                #[cfg(feature = "rust")]
                Host::Rust { id } => {
                    if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                        plugin.fixed_update(&runtime, *id, self.instances[index].object, fixed_dt);
                    }
                    Ok(())
                }
                Host::Cs { id } => {
                    if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                        plugin.fixed_update(&runtime, *id, self.instances[index].object, fixed_dt);
                    }
                    Ok(())
                }
            };
            if let Err(err) = result {
                self.record_error(index, err);
            }
        }
    }

    #[allow(irrefutable_let_patterns)]
    fn dispatch_triggers(&mut self, events: &[TriggerEvent]) {
        let runtime = self.runtime.clone();
        for event in events {
            let (code, hook) = match event.kind {
                TriggerKind::Enter => (0, "OnTriggerEnter"),
                TriggerKind::Exit => (1, "OnTriggerExit"),
                TriggerKind::Stay => (2, "OnTriggerStay"),
            };
            let trigger = event.trigger.bits();
            let other = event.other.bits();
            for index in 0..self.instances.len() {
                let object = self.instances[index].object;
                if !self.is_alive(object)
                    || !self.is_active_in_hierarchy(object)
                    || !self.instances[index].enabled_active
                    || !self.instances[index].started
                {
                    continue;
                }
                let other_side = if object == trigger {
                    other
                } else if object == other {
                    trigger
                } else {
                    continue;
                };
                let result: Result<(), String> = match &self.instances[index].host {
                    #[cfg(feature = "lua")]
                    Host::Lua(lua) => lua.object_hook(hook, other_side),
                    #[cfg(feature = "rust")]
                    Host::Rust { id } => {
                        if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                            plugin.trigger(
                                &runtime,
                                *id,
                                self.instances[index].object,
                                other_side,
                                code,
                            );
                        }
                        Ok(())
                    }
                    Host::Cs { id } => {
                        if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                            plugin.trigger(
                                &runtime,
                                *id,
                                self.instances[index].object,
                                other_side,
                                code as i32,
                            );
                        }
                        Ok(())
                    }
                };
                if let Err(err) = result {
                    self.record_error(index, err);
                }
            }
        }
    }

    fn dispatch_collisions(&mut self, events: &[CollisionEvent]) {
        let runtime = self.runtime.clone();
        for event in events {
            let (code, hook) = match event.kind {
                CollisionKind::Enter => (0, "OnCollisionEnter"),
                CollisionKind::Exit => (1, "OnCollisionExit"),
                CollisionKind::Stay => (2, "OnCollisionStay"),
            };
            let a = event.a.bits();
            let b = event.b.bits();
            for index in 0..self.instances.len() {
                let object = self.instances[index].object;
                if !self.is_alive(object)
                    || !self.is_active_in_hierarchy(object)
                    || !self.instances[index].enabled_active
                    || !self.instances[index].started
                {
                    continue;
                }
                let other_side = if object == a {
                    b
                } else if object == b {
                    a
                } else {
                    continue;
                };
                let result: Result<(), String> = match &self.instances[index].host {
                    #[cfg(feature = "lua")]
                    Host::Lua(lua) => lua.object_hook(hook, other_side),
                    #[cfg(feature = "rust")]
                    Host::Rust { id } => {
                        if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                            plugin.collision(
                                &runtime,
                                *id,
                                self.instances[index].object,
                                other_side,
                                code,
                            );
                        }
                        Ok(())
                    }
                    Host::Cs { id } => {
                        if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                            plugin.collision(
                                &runtime,
                                *id,
                                self.instances[index].object,
                                other_side,
                                code as i32,
                            );
                        }
                        Ok(())
                    }
                };
                if let Err(err) = result {
                    self.record_error(index, err);
                }
            }
        }
    }

    fn run_update_hooks(&mut self, dt: f32) {
        #[cfg(feature = "rust")]
        {
            let stale_plugins: Vec<PathBuf> = self
                .plugins
                .iter()
                .filter(|(_, plugin)| plugin.changed())
                .map(|(path, _)| path.clone())
                .collect();
            for path in stale_plugins {
                self.reload_plugin(&path);
            }
        }
        let stale_cs: Vec<PathBuf> = self
            .cs_plugins
            .iter()
            .filter(|(_, plugin)| plugin.changed())
            .map(|(path, _)| path.clone())
            .collect();
        for path in stale_cs {
            self.reload_cs_plugin(&path);
        }

        let runtime = self.runtime.clone();
        for index in 0..self.instances.len() {
            let object = self.instances[index].object;
            if !self.is_alive(object)
                || !self.is_active_in_hierarchy(object)
                || !self.instances[index].enabled_active
                || !self.instances[index].started
            {
                continue;
            }
            #[cfg(feature = "lua")]
            if let Host::Lua(lua) = &self.instances[index].host
                && lua.changed()
            {
                let object = self.instances[index].object;
                let reloaded: Result<(), String> = match &mut self.instances[index].host {
                    #[cfg(feature = "lua")]
                    Host::Lua(lua) => lua.reload(&runtime, object),
                    #[cfg(feature = "rust")]
                    Host::Rust { .. } => Ok(()),
                    Host::Cs { .. } => Ok(()),
                };
                if let Err(err) = reloaded {
                    self.record_error(index, err);
                    continue;
                }
            }
            let result: Result<(), String> = match &self.instances[index].host {
                #[cfg(feature = "lua")]
                Host::Lua(lua) => lua.update(&runtime),
                #[cfg(feature = "rust")]
                Host::Rust { id } => {
                    if let Some(plugin) = self.plugins.get(&self.instances[index].path) {
                        plugin.update(&runtime, *id, self.instances[index].object, dt);
                    }
                    Ok(())
                }
                Host::Cs { id } => {
                    if let Some(plugin) = self.cs_plugins.get(&self.instances[index].path) {
                        plugin.update(&runtime, *id, self.instances[index].object, dt);
                    }
                    Ok(())
                }
            };
            if let Err(err) = result {
                self.record_error(index, err);
            }
        }
    }

    /// Advances the frame clock, runs physics on the fixed timestep (`FixedUpdate` + trigger
    /// events) and then runs Update hooks, reloading changed scripts.
    pub fn update(&mut self, dt: f32) {
        self.discover_scripts();
        self.refresh_lifecycle();
        // Unity: maximumDeltaTime (default 0.3333 s) clamps the unscaled frame delta.
        let max_dt = self
            .runtime
            .with_state(|s| s.maximum_delta_time)
            .max(0.0001);
        let raw_dt = dt.clamp(0.0, max_dt);
        self.runtime.step(raw_dt);
        let frame_dt = self.runtime.with_state(|s| s.delta_time);
        self.accumulator += frame_dt;
        let fixed_dt = self.runtime.with_state(|s| s.fixed_delta_time).max(0.0001);
        let runtime = self.runtime.clone();
        while self.accumulator >= fixed_dt {
            self.accumulator -= fixed_dt;
            runtime.with_state(|s| {
                s.delta_time = fixed_dt;
                s.fixed_time += fixed_dt;
            });
            runtime.with_state(|s| self.physics.gravity = s.gravity);
            let events = runtime.with_state(|s| self.physics.step_events(&mut s.world, fixed_dt));
            self.run_fixed_update(fixed_dt);
            self.dispatch_triggers(&events.triggers);
            self.dispatch_collisions(&events.collisions);
            self.flush_destroyed();
        }
        runtime.with_state(|s| s.delta_time = frame_dt);
        self.run_update_hooks(frame_dt);
        self.run_late_update_hooks(frame_dt);
        self.flush_destroyed();
        runtime.input_end_frame();
    }

    pub fn physics(&self) -> &PhysicsWorld {
        &self.physics
    }

    /// Shared mixer the script audio ops feed.
    pub fn audio(&self) -> std::sync::Arc<std::sync::Mutex<fabr_audio::Mixer>> {
        self.runtime.audio()
    }

    /// Offline stereo render of the mixer (tests/capture).
    pub fn render_audio(&self, frames: usize) -> Vec<f32> {
        self.runtime.render_audio(frames)
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    /// Snapshot of the runtime world the scripts are mutating.
    pub fn world(&self) -> World {
        self.runtime.with_state(|s| s.world.clone())
    }

    pub fn logs(&self) -> Vec<String> {
        self.runtime.logs()
    }

    pub fn take_logs(&self) -> Vec<String> {
        self.runtime.take_logs()
    }

    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    pub fn take_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.errors)
    }

    pub fn script_count(&self) -> usize {
        self.instances.len()
    }
}

impl Drop for ScriptEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}
