//! Engine-side loader for Rust gameplay cdylibs, including hot reload.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use libloading::Library;

use crate::host_bridge::{HostData, make_host};
use crate::plugin::{ABI_VERSION, FabrHost};
use crate::runtime::Runtime;

static NEXT_LOAD: AtomicU64 = AtomicU64::new(1);

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

type CreateFn = unsafe extern "C" fn(*const FabrHost, u64) -> u64;
type StartFn = unsafe extern "C" fn(u64, *const FabrHost, u64);
type UpdateFn = unsafe extern "C" fn(u64, *const FabrHost, u64, f32);
type TriggerFn = unsafe extern "C" fn(u64, *const FabrHost, u64, u64, u32);
type DestroyFn = extern "C" fn(u64);

/// A loaded gameplay cdylib. The library file is copied before loading so a rebuild can
/// replace the original while the old mapping is still live.
pub struct RustPlugin {
    path: PathBuf,
    load_path: PathBuf,
    modified: Option<SystemTime>,
    _lib: Library,
    create: CreateFn,
    awake: StartFn,
    on_enable: StartFn,
    on_disable: StartFn,
    on_destroy: StartFn,
    start: StartFn,
    fixed_update: UpdateFn,
    update: UpdateFn,
    late_update: UpdateFn,
    trigger: TriggerFn,
    collision: TriggerFn,
    destroy: DestroyFn,
}

impl RustPlugin {
    pub fn load(path: &Path) -> Result<Self, String> {
        let modified = mtime(path);
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("so");
        let load_path = std::env::temp_dir().join(format!(
            "fabr_plugin_{}_{}.{ext}",
            std::process::id(),
            NEXT_LOAD.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::copy(path, &load_path).map_err(|e| format!("copy {}: {e}", path.display()))?;
        let lib = unsafe { Library::new(&load_path) }
            .map_err(|e| format!("load {}: {e}", path.display()))?;
        unsafe {
            let abi = *lib
                .get::<extern "C" fn() -> u32>(b"fabr_plugin_abi\0")
                .map_err(|e| format!("{}: missing fabr_plugin_abi: {e}", path.display()))?;
            if abi() != ABI_VERSION {
                return Err(format!(
                    "{}: plugin ABI {} does not match engine ABI {ABI_VERSION}",
                    path.display(),
                    abi()
                ));
            }
            let create = *lib
                .get::<CreateFn>(b"fabr_plugin_create\0")
                .map_err(|e| format!("{}: missing fabr_plugin_create: {e}", path.display()))?;
            let awake = *lib
                .get::<StartFn>(b"fabr_plugin_awake\0")
                .map_err(|e| format!("{}: missing fabr_plugin_awake: {e}", path.display()))?;
            let on_enable = *lib
                .get::<StartFn>(b"fabr_plugin_on_enable\0")
                .map_err(|e| format!("{}: missing fabr_plugin_on_enable: {e}", path.display()))?;
            let on_disable = *lib
                .get::<StartFn>(b"fabr_plugin_on_disable\0")
                .map_err(|e| format!("{}: missing fabr_plugin_on_disable: {e}", path.display()))?;
            let on_destroy = *lib
                .get::<StartFn>(b"fabr_plugin_on_destroy\0")
                .map_err(|e| format!("{}: missing fabr_plugin_on_destroy: {e}", path.display()))?;
            let start = *lib
                .get::<StartFn>(b"fabr_plugin_start\0")
                .map_err(|e| format!("{}: missing fabr_plugin_start: {e}", path.display()))?;
            let update = *lib
                .get::<UpdateFn>(b"fabr_plugin_update\0")
                .map_err(|e| format!("{}: missing fabr_plugin_update: {e}", path.display()))?;
            let late_update = *lib
                .get::<UpdateFn>(b"fabr_plugin_late_update\0")
                .map_err(|e| format!("{}: missing fabr_plugin_late_update: {e}", path.display()))?;
            let fixed_update =
                *lib.get::<UpdateFn>(b"fabr_plugin_fixed_update\0")
                    .map_err(|e| {
                        format!("{}: missing fabr_plugin_fixed_update: {e}", path.display())
                    })?;
            let trigger = *lib
                .get::<TriggerFn>(b"fabr_plugin_trigger\0")
                .map_err(|e| format!("{}: missing fabr_plugin_trigger: {e}", path.display()))?;
            let collision = *lib
                .get::<TriggerFn>(b"fabr_plugin_collision\0")
                .map_err(|e| format!("{}: missing fabr_plugin_collision: {e}", path.display()))?;
            let destroy = *lib
                .get::<DestroyFn>(b"fabr_plugin_destroy\0")
                .map_err(|e| format!("{}: missing fabr_plugin_destroy: {e}", path.display()))?;
            Ok(Self {
                path: path.to_owned(),
                load_path: load_path.clone(),
                modified,
                _lib: lib,
                create,
                awake,
                on_enable,
                on_disable,
                on_destroy,
                start,
                fixed_update,
                update,
                late_update,
                trigger,
                collision,
                destroy,
            })
        }
    }

    pub fn create(&self, runtime: &Runtime, object: u64) -> u64 {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.create)(&host, object) }
    }

    pub fn awake(&self, runtime: &Runtime, id: u64, object: u64) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.awake)(id, &host, object) };
    }

    pub fn on_enable(&self, runtime: &Runtime, id: u64, object: u64) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.on_enable)(id, &host, object) };
    }

    pub fn on_disable(&self, runtime: &Runtime, id: u64, object: u64) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.on_disable)(id, &host, object) };
    }

    pub fn late_update(&self, runtime: &Runtime, id: u64, object: u64, dt: f32) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.late_update)(id, &host, object, dt) };
    }

    pub fn on_destroy(&self, runtime: &Runtime, id: u64, object: u64) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.on_destroy)(id, &host, object) };
    }

    pub fn start(&self, runtime: &Runtime, id: u64, object: u64) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.start)(id, &host, object) };
    }

    pub fn update(&self, runtime: &Runtime, id: u64, object: u64, dt: f32) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.update)(id, &host, object, dt) };
    }

    pub fn fixed_update(&self, runtime: &Runtime, id: u64, object: u64, dt: f32) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.fixed_update)(id, &host, object, dt) };
    }

    /// `kind`: 0 = Enter, 1 = Exit, 2 = Stay.
    pub fn trigger(&self, runtime: &Runtime, id: u64, object: u64, other: u64, kind: u32) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.trigger)(id, &host, object, other, kind) };
    }

    /// `kind`: 0 = Enter, 1 = Exit, 2 = Stay.
    pub fn collision(&self, runtime: &Runtime, id: u64, object: u64, other: u64, kind: u32) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.collision)(id, &host, object, other, kind) };
    }

    pub fn destroy(&self, id: u64) {
        (self.destroy)(id);
    }

    pub fn changed(&self) -> bool {
        mtime(&self.path) != self.modified
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for RustPlugin {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.load_path);
    }
}
