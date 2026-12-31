//! Engine-side loader for Rust gameplay cdylibs, including hot reload.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use libloading::Library;

use crate::plugin::{
    ABI_VERSION, FabrHost, FabrVal, KIND_BOOL, KIND_HANDLE, KIND_NUM, KIND_STR, KIND_VEC3,
};
use crate::runtime::{Op, Runtime};
use crate::value::Value;

static NEXT_LOAD: AtomicU64 = AtomicU64::new(1);

pub(crate) struct HostData {
    pub(crate) runtime: Runtime,
    pub(crate) out_str: RefCell<Vec<u8>>,
}

pub(crate) fn make_host(data: &HostData) -> FabrHost {
    FabrHost {
        userdata: (data as *const HostData).cast_mut().cast(),
        call: host_call,
    }
}

fn convert_in(v: &FabrVal) -> Value {
    match v.kind {
        KIND_BOOL => Value::Bool(v.num != 0.0),
        KIND_NUM => Value::Num(v.num),
        KIND_VEC3 => Value::Vec3([v.x as f32, v.y as f32, v.z as f32]),
        KIND_HANDLE => Value::Handle(v.num as u64),
        KIND_STR => {
            let bytes = if v.ptr.is_null() || v.len == 0 {
                &[][..]
            } else {
                unsafe { std::slice::from_raw_parts(v.ptr, v.len as usize) }
            };
            Value::Str(String::from_utf8_lossy(bytes).into_owned())
        }
        _ => Value::Nil,
    }
}

fn convert_out(data: &HostData, value: &Value) -> FabrVal {
    let mut out = FabrVal::nil();
    match value {
        Value::Nil => {}
        Value::Bool(b) => {
            out.kind = KIND_BOOL;
            out.num = if *b { 1.0 } else { 0.0 };
        }
        Value::Num(n) => {
            out.kind = KIND_NUM;
            out.num = *n;
        }
        Value::Vec3([x, y, z]) => {
            out.kind = KIND_VEC3;
            out.x = f64::from(*x);
            out.y = f64::from(*y);
            out.z = f64::from(*z);
        }
        Value::Handle(h) => {
            out.kind = KIND_HANDLE;
            out.num = *h as f64;
        }
        Value::Str(s) => {
            let mut buf = data.out_str.borrow_mut();
            buf.clear();
            buf.extend_from_slice(s.as_bytes());
            out.kind = KIND_STR;
            out.ptr = buf.as_ptr();
            out.len = buf.len() as u32;
        }
    }
    out
}

unsafe extern "C" fn host_call(
    userdata: *mut c_void,
    op: u32,
    args: *const FabrVal,
    argc: u32,
    out: *mut FabrVal,
) -> i32 {
    let data = unsafe { &*(userdata as *const HostData) };
    let mut values = Vec::with_capacity(argc as usize);
    if !args.is_null() {
        let slice = unsafe { std::slice::from_raw_parts(args, argc as usize) };
        values.extend(slice.iter().map(convert_in));
    }
    let Some(op) = Op::from_code(op) else {
        return 1;
    };
    match data.runtime.execute(op, &values) {
        Ok(value) => {
            if !out.is_null() {
                unsafe { *out = convert_out(data, &value) };
            }
            0
        }
        Err(err) => {
            let _ = data
                .runtime
                .execute(Op::Log, &[Value::Str(format!("[op error] {err}"))]);
            1
        }
    }
}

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
    start: StartFn,
    fixed_update: UpdateFn,
    update: UpdateFn,
    trigger: TriggerFn,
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
            let start = *lib
                .get::<StartFn>(b"fabr_plugin_start\0")
                .map_err(|e| format!("{}: missing fabr_plugin_start: {e}", path.display()))?;
            let update = *lib
                .get::<UpdateFn>(b"fabr_plugin_update\0")
                .map_err(|e| format!("{}: missing fabr_plugin_update: {e}", path.display()))?;
            let fixed_update =
                *lib.get::<UpdateFn>(b"fabr_plugin_fixed_update\0")
                    .map_err(|e| {
                        format!("{}: missing fabr_plugin_fixed_update: {e}", path.display())
                    })?;
            let trigger = *lib
                .get::<TriggerFn>(b"fabr_plugin_trigger\0")
                .map_err(|e| format!("{}: missing fabr_plugin_trigger: {e}", path.display()))?;
            let destroy = *lib
                .get::<DestroyFn>(b"fabr_plugin_destroy\0")
                .map_err(|e| format!("{}: missing fabr_plugin_destroy: {e}", path.display()))?;
            Ok(Self {
                path: path.to_owned(),
                load_path: load_path.clone(),
                modified,
                _lib: lib,
                create,
                start,
                fixed_update,
                update,
                trigger,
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

    pub fn trigger(&self, runtime: &Runtime, id: u64, object: u64, other: u64, entered: bool) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        unsafe { (self.trigger)(id, &host, object, other, u32::from(entered)) };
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
