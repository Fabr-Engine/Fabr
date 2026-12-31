//! Script engine: instantiates runtime scripts attached to scene objects and drives their
//! Start/Update hooks, hot-reloading Lua files and Rust cdylibs when they change.

use std::collections::HashMap;
use std::path::PathBuf;

use fabr_scene::{Scene, ScriptComponent};
use fabr_world::World;

use crate::csharp_host::CsPlugin;
use crate::lua::LuaBehaviour;
use crate::runtime::Runtime;
use crate::rust_host::RustPlugin;

enum Host {
    Lua(LuaBehaviour),
    Rust { id: u64 },
    Cs { id: i64 },
}

struct Instance {
    object: u64,
    name: String,
    path: PathBuf,
    host: Host,
    error: Option<String>,
}

pub struct ScriptEngine {
    runtime: Runtime,
    instances: Vec<Instance>,
    plugins: HashMap<PathBuf, RustPlugin>,
    cs_plugins: HashMap<PathBuf, CsPlugin>,
    errors: Vec<String>,
}

fn is_plugin_extension(path: &std::path::Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("so") | Some("dylib") | Some("dll")
    )
}

impl ScriptEngine {
    pub fn new(scene: &Scene) -> Self {
        let (world, map) = World::from_scene(scene);
        let runtime = Runtime::new(world);
        let mut instances = Vec::new();
        let mut plugins: HashMap<PathBuf, RustPlugin> = HashMap::new();
        let mut cs_plugins: HashMap<PathBuf, CsPlugin> = HashMap::new();
        let mut errors = Vec::new();
        for obj in &scene.objects {
            let Some(script) = obj.get::<ScriptComponent>() else {
                continue;
            };
            if script.script.trim().is_empty() {
                continue;
            }
            let Some(handle) = map.get(&obj.id) else {
                continue;
            };
            let object = handle.bits();
            let path = PathBuf::from(&script.script);
            let host = match path.extension().and_then(|e| e.to_str()) {
                Some("lua") => LuaBehaviour::load(&runtime, object, &path)
                    .map(Host::Lua)
                    .map_err(|e| e.to_string()),
                Some(_) if is_plugin_extension(&path) => {
                    if !plugins.contains_key(&path) {
                        match RustPlugin::load(&path) {
                            Ok(plugin) => {
                                plugins.insert(path.clone(), plugin);
                            }
                            Err(err) => {
                                errors.push(format!("{}: {err}", obj.name));
                                continue;
                            }
                        }
                    }
                    let plugin = plugins.get(&path).expect("just inserted");
                    let id = plugin.create(&runtime, object);
                    Ok(Host::Rust { id })
                }
                Some("cs") => {
                    if !cs_plugins.contains_key(&path) {
                        match CsPlugin::load(&path) {
                            Ok(plugin) => {
                                cs_plugins.insert(path.clone(), plugin);
                            }
                            Err(err) => {
                                errors.push(format!("{}: {err}", obj.name));
                                continue;
                            }
                        }
                    }
                    let plugin = cs_plugins.get(&path).expect("just inserted");
                    let id = plugin.create(&runtime, object);
                    Ok(Host::Cs { id })
                }
                Some(ext) => Err(format!("no script host for .{ext}")),
                None => Err("script path has no extension".to_owned()),
            };
            match host {
                Ok(host) => instances.push(Instance {
                    object,
                    name: obj.name.clone(),
                    path,
                    host,
                    error: None,
                }),
                Err(err) => {
                    let msg = format!("{} [{}]: {err}", obj.name, path.display());
                    errors.push(msg);
                }
            }
        }
        let mut engine = Self {
            runtime,
            instances,
            plugins,
            cs_plugins,
            errors,
        };
        engine.start_all();
        engine
    }

    fn start_all(&mut self) {
        let runtime = self.runtime.clone();
        for instance in &mut self.instances {
            let result = match &instance.host {
                Host::Lua(lua) => lua.start(),
                Host::Rust { id } => {
                    if let Some(plugin) = self.plugins.get(&instance.path) {
                        plugin.start(&runtime, *id, instance.object);
                    }
                    Ok(())
                }
                Host::Cs { id } => {
                    if let Some(plugin) = self.cs_plugins.get(&instance.path) {
                        plugin.start(&runtime, *id, instance.object);
                    }
                    Ok(())
                }
            };
            if let Err(err) = result {
                let msg = format!("{} [{}]: {err}", instance.name, instance.path.display());
                instance.error = Some(msg.clone());
                self.errors.push(msg);
            }
        }
    }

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

    /// Advances the runtime clock and runs every behaviour's Update, reloading changed scripts.
    pub fn update(&mut self, dt: f32) {
        self.runtime.step(dt);

        let stale_plugins: Vec<PathBuf> = self
            .plugins
            .iter()
            .filter(|(_, plugin)| plugin.changed())
            .map(|(path, _)| path.clone())
            .collect();
        for path in stale_plugins {
            self.reload_plugin(&path);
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
            if let Host::Lua(lua) = &self.instances[index].host
                && lua.changed()
            {
                let object = self.instances[index].object;
                let reloaded = match &mut self.instances[index].host {
                    Host::Lua(lua) => lua.reload(&runtime, object),
                    Host::Rust { .. } | Host::Cs { .. } => Ok(()),
                };
                if let Err(err) = reloaded {
                    let msg = format!(
                        "{} [{}]: {err}",
                        self.instances[index].name,
                        self.instances[index].path.display()
                    );
                    self.instances[index].error = Some(msg.clone());
                    self.errors.push(msg);
                    continue;
                }
            }
            let result = match &self.instances[index].host {
                Host::Lua(lua) => lua.update(&runtime),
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
                let instance = &mut self.instances[index];
                let msg = format!("{} [{}]: {err}", instance.name, instance.path.display());
                if instance.error.as_deref() != Some(msg.as_str()) {
                    instance.error = Some(msg.clone());
                    self.errors.push(msg);
                }
            }
        }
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
