//! C# host: compiles a `.cs` behaviour with Roslyn (`csc.dll`) against the embedded
//! `Fabr.Runtime.cs`, loads it through hostfxr and drives it over the shared op table.

use std::cell::RefCell;
use std::ffi::{CString, c_void};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use libloading::Library;

use crate::host_bridge::{HostData, make_host};
use crate::plugin::FabrHost;
use crate::runtime::Runtime;

static NEXT_BUILD: AtomicU64 = AtomicU64::new(1);

/// hostfxr runtime initialisation is not safe to run concurrently in one process.
fn load_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// The managed `ScriptHost` keeps the current host pointer in static fields, so entry points
/// must not be entered concurrently from several threads.
fn call_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

type CsCreateFn = unsafe extern "C" fn(*const FabrHost, u64) -> i64;
type CsStartFn = unsafe extern "C" fn(i64, *const FabrHost, u64);
type CsHookFn = unsafe extern "C" fn(i64, *const FabrHost, u64);
type CsUpdateFn = unsafe extern "C" fn(i64, *const FabrHost, u64, f32);
type CsTriggerFn = unsafe extern "C" fn(i64, *const FabrHost, u64, u64, i32);
type CsDestroyFn = extern "C" fn(i64);

type HostfxrInitFn = unsafe extern "C" fn(*const i8, *const c_void, *mut *mut c_void) -> i32;
type HostfxrGetDelegateFn = unsafe extern "C" fn(*mut c_void, i32, *mut *mut c_void) -> i32;
type HostfxrCloseFn = unsafe extern "C" fn(*mut c_void) -> i32;
type LoadAssemblyFn = unsafe extern "C" fn(
    *const i8,
    *const i8,
    *const i8,
    *const i8,
    *mut c_void,
    *mut *mut c_void,
) -> i32;

const HDT_LOAD_ASSEMBLY_AND_GET_FUNCTION_POINTER: i32 = 5;
const UNMANAGEDCALLERSONLY_METHOD: *const i8 = usize::MAX as *const i8;

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn dotnet_root() -> Result<PathBuf, String> {
    if let Ok(root) = std::env::var("DOTNET_ROOT") {
        let path = PathBuf::from(root);
        if path.is_dir() {
            return Ok(path);
        }
    }
    let output = Command::new("which")
        .arg("dotnet")
        .output()
        .map_err(|e| format!("which dotnet: {e}"))?;
    if !output.status.success() {
        return Err("dotnet is not installed".to_owned());
    }
    let link = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let real = std::fs::canonicalize(&link).map_err(|e| format!("resolve {link}: {e}"))?;
    real.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("dotnet root missing for {link}"))
}

fn newest_dir(parent: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(parent)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort_by(|a, b| {
        let an = a.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let bn = b.file_name().and_then(|n| n.to_str()).unwrap_or("");
        an.cmp(bn)
    });
    dirs.pop()
}

struct Dotnet {
    csc: PathBuf,
    refs: PathBuf,
    runtime_version: String,
    hostfxr: PathBuf,
}

impl Dotnet {
    fn discover() -> Result<Self, String> {
        let root = dotnet_root()?;
        let sdk = newest_dir(&root.join("sdk")).ok_or_else(|| "no .NET SDK found".to_owned())?;
        let csc = sdk.join("Roslyn/bincore/csc.dll");
        if !csc.is_file() {
            return Err(format!("csc not found at {}", csc.display()));
        }
        let packs = root.join("packs/Microsoft.NETCore.App.Ref");
        let pack = newest_dir(&packs).ok_or_else(|| "no .NET reference pack".to_owned())?;
        let refs = newest_dir(&pack.join("ref"))
            .ok_or_else(|| "no .NET reference pack tfm dir".to_owned())?;
        let runtime_version = newest_dir(&root.join("shared/Microsoft.NETCore.App"))
            .and_then(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_owned))
            .ok_or_else(|| "no .NET runtime installed".to_owned())?;
        let fxr = newest_dir(&root.join("host/fxr")).ok_or_else(|| "no hostfxr".to_owned())?;
        let hostfxr = fxr.join(format!(
            "{}hostfxr{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        ));
        if !hostfxr.is_file() {
            return Err(format!("hostfxr not found at {}", hostfxr.display()));
        }
        Ok(Self {
            csc,
            refs,
            runtime_version,
            hostfxr,
        })
    }
}

impl Dotnet {
    /// Compiles the runtime source plus the user script into `out_dir/<name>.dll`.
    fn compile(&self, script: &Path, out_dir: &Path, name: &str) -> Result<PathBuf, String> {
        std::fs::create_dir_all(out_dir)
            .map_err(|e| format!("create {}: {e}", out_dir.display()))?;
        let runtime_cs = out_dir.join("Fabr.Runtime.cs");
        std::fs::write(&runtime_cs, include_str!("Fabr.Runtime.cs"))
            .map_err(|e| format!("write runtime: {e}"))?;
        let dll = out_dir.join(format!("{name}.dll"));
        let mut cmd = Command::new("dotnet");
        cmd.arg(&self.csc)
            .arg("-nologo")
            .arg("-target:library")
            .arg("-optimize-")
            .arg("-langversion:latest")
            .arg("-nowarn:CS8632")
            .arg(format!("-out:{}", dll.display()));
        let entries = std::fs::read_dir(&self.refs)
            .map_err(|e| format!("read refs {}: {e}", self.refs.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("dll") {
                cmd.arg(format!("-r:{}", path.display()));
            }
        }
        let output = cmd
            .arg(&runtime_cs)
            .arg(script)
            .output()
            .map_err(|e| format!("run csc: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(format!(
                "C# compile failed: {}{}",
                stderr.trim(),
                stdout.trim()
            ));
        }
        let major = self.runtime_version.split('.').next().unwrap_or("11");
        let config = out_dir.join(format!("{name}.runtimeconfig.json"));
        let json = format!(
            r#"{{"runtimeOptions":{{"tfm":"net{major}.0","framework":{{"name":"Microsoft.NETCore.App","version":"{}"}}}}}}"#,
            self.runtime_version
        );
        std::fs::write(&config, json).map_err(|e| format!("write runtimeconfig: {e}"))?;
        Ok(dll)
    }
}

/// Process-wide hostfxr runtime: .NET allows only one runtime per process, so every compiled
/// behaviour assembly is loaded into it through the same `load_assembly_and_get_function_pointer`.
struct HostRuntime {
    load_fn: LoadAssemblyFn,
    _lib: Library,
}

// SAFETY: hostfxr's load_assembly_and_get_function_pointer is documented as callable from any
// thread once the runtime is initialised.
unsafe impl Send for HostRuntime {}
unsafe impl Sync for HostRuntime {}

fn host_runtime(config: &Path) -> Result<&'static HostRuntime, String> {
    static RUNTIME: OnceLock<Result<HostRuntime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            let dotnet = Dotnet::discover()?;
            let hostfxr = unsafe { Library::new(&dotnet.hostfxr) }
                .map_err(|e| format!("load hostfxr: {e}"))?;
            unsafe {
                let init = *hostfxr
                    .get::<HostfxrInitFn>(b"hostfxr_initialize_for_runtime_config\0")
                    .map_err(|e| format!("hostfxr init symbol: {e}"))?;
                let get_delegate = *hostfxr
                    .get::<HostfxrGetDelegateFn>(b"hostfxr_get_runtime_delegate\0")
                    .map_err(|e| format!("hostfxr delegate symbol: {e}"))?;
                let close = *hostfxr
                    .get::<HostfxrCloseFn>(b"hostfxr_close\0")
                    .map_err(|e| format!("hostfxr close symbol: {e}"))?;
                let config_c = CString::new(config.to_string_lossy().as_ref())
                    .map_err(|_| "runtimeconfig path contains NUL".to_owned())?;
                let mut ctx: *mut c_void = std::ptr::null_mut();
                let rc = init(config_c.as_ptr(), std::ptr::null(), &mut ctx);
                if rc < 0 || ctx.is_null() {
                    if !ctx.is_null() {
                        close(ctx);
                    }
                    return Err(format!("hostfxr init failed: 0x{rc:x}"));
                }
                let mut load_ptr: *mut c_void = std::ptr::null_mut();
                let rc = get_delegate(
                    ctx,
                    HDT_LOAD_ASSEMBLY_AND_GET_FUNCTION_POINTER,
                    &mut load_ptr,
                );
                close(ctx);
                if rc != 0 || load_ptr.is_null() {
                    return Err(format!("hostfxr get_delegate failed: 0x{rc:x}"));
                }
                let load_fn: LoadAssemblyFn = std::mem::transmute(load_ptr);
                Ok(HostRuntime {
                    load_fn,
                    _lib: hostfxr,
                })
            }
        })
        .as_ref()
        .map_err(std::clone::Clone::clone)
}

/// A compiled and loaded C# behaviour assembly.
pub struct CsPlugin {
    path: PathBuf,
    modified: Option<SystemTime>,
    out_dir: PathBuf,
    create: CsCreateFn,
    awake: CsHookFn,
    on_enable: CsHookFn,
    on_disable: CsHookFn,
    on_destroy: CsHookFn,
    start: CsStartFn,
    fixed_update: CsUpdateFn,
    update: CsUpdateFn,
    late_update: CsUpdateFn,
    trigger: CsTriggerFn,
    collision: CsTriggerFn,
    destroy: CsDestroyFn,
}

impl CsPlugin {
    pub fn load(script: &Path) -> Result<Self, String> {
        let _guard = load_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let modified = mtime(script);
        let dotnet = Dotnet::discover()?;
        let id = NEXT_BUILD.fetch_add(1, Ordering::Relaxed);
        let out_dir = std::env::temp_dir().join(format!("fabr_cs_{}_{id}", std::process::id()));
        let name = format!("FabrGame{id}");
        let dll = dotnet.compile(script, &out_dir, &name)?;
        let config = out_dir.join(format!("{name}.runtimeconfig.json"));

        let _call = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = host_runtime(&config)?;
        let (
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
        ) = unsafe {
            let load_fn = runtime.load_fn;
            let dll_c = CString::new(dll.to_string_lossy().as_ref())
                .map_err(|_| "assembly path contains NUL".to_owned())?;
            let type_c = CString::new(format!("Fabr.ScriptHost, {name}"))
                .map_err(|_| "type name contains NUL".to_owned())?;
            let resolve = |method: &str| -> Result<*mut c_void, String> {
                let method_c = CString::new(method).expect("method name");
                let mut fnptr: *mut c_void = std::ptr::null_mut();
                let rc = load_fn(
                    dll_c.as_ptr(),
                    type_c.as_ptr(),
                    method_c.as_ptr(),
                    UNMANAGEDCALLERSONLY_METHOD,
                    std::ptr::null_mut(),
                    &mut fnptr,
                );
                if rc != 0 || fnptr.is_null() {
                    return Err(format!("hostfxr resolve {method}: 0x{rc:x}"));
                }
                Ok(fnptr)
            };
            let create: CsCreateFn = std::mem::transmute(resolve("Create")?);
            let awake: CsHookFn = std::mem::transmute(resolve("Awake")?);
            let on_enable: CsHookFn = std::mem::transmute(resolve("OnEnable")?);
            let on_disable: CsHookFn = std::mem::transmute(resolve("OnDisable")?);
            let on_destroy: CsHookFn = std::mem::transmute(resolve("OnDestroy")?);
            let start: CsStartFn = std::mem::transmute(resolve("Start")?);
            let fixed_update: CsUpdateFn = std::mem::transmute(resolve("FixedUpdate")?);
            let update: CsUpdateFn = std::mem::transmute(resolve("Update")?);
            let late_update: CsUpdateFn = std::mem::transmute(resolve("LateUpdate")?);
            let trigger: CsTriggerFn = std::mem::transmute(resolve("Trigger")?);
            let collision: CsTriggerFn = std::mem::transmute(resolve("Collision")?);
            let destroy: CsDestroyFn = std::mem::transmute(resolve("Destroy")?);
            (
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
            )
        };
        Ok(Self {
            path: script.to_owned(),
            modified,
            out_dir,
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

    pub fn create(&self, runtime: &Runtime, object: u64) -> i64 {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.create)(&host, object) }
    }

    pub fn awake(&self, runtime: &Runtime, id: i64, object: u64) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.awake)(id, &host, object) };
    }

    pub fn on_enable(&self, runtime: &Runtime, id: i64, object: u64) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.on_enable)(id, &host, object) };
    }

    pub fn on_disable(&self, runtime: &Runtime, id: i64, object: u64) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.on_disable)(id, &host, object) };
    }

    pub fn late_update(&self, runtime: &Runtime, id: i64, object: u64, dt: f32) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.late_update)(id, &host, object, dt) };
    }

    pub fn on_destroy(&self, runtime: &Runtime, id: i64, object: u64) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.on_destroy)(id, &host, object) };
    }

    pub fn start(&self, runtime: &Runtime, id: i64, object: u64) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.start)(id, &host, object) };
    }

    pub fn fixed_update(&self, runtime: &Runtime, id: i64, object: u64, dt: f32) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.fixed_update)(id, &host, object, dt) };
    }

    /// `kind`: 0 = Enter, 1 = Exit, 2 = Stay.
    pub fn trigger(&self, runtime: &Runtime, id: i64, object: u64, other: u64, kind: i32) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.trigger)(id, &host, object, other, kind) };
    }

    /// `kind`: 0 = Enter, 1 = Exit, 2 = Stay.
    pub fn collision(&self, runtime: &Runtime, id: i64, object: u64, other: u64, kind: i32) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.collision)(id, &host, object, other, kind) };
    }

    pub fn update(&self, runtime: &Runtime, id: i64, object: u64, dt: f32) {
        let data = HostData {
            runtime: runtime.clone(),
            out_str: RefCell::new(Vec::new()),
        };
        let host = make_host(&data);
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unsafe { (self.update)(id, &host, object, dt) };
    }

    pub fn destroy(&self, id: i64) {
        let _guard = call_lock()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (self.destroy)(id);
    }

    pub fn changed(&self) -> bool {
        mtime(&self.path) != self.modified
    }
}

impl Drop for CsPlugin {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.out_dir);
    }
}
