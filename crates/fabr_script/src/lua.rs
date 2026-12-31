//! Lua host: runs `.lua` behaviours against the shared op table with a Unity-shaped SDK.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use mlua::{Function, Lua, Table};

use crate::runtime::{Op, Runtime};
use crate::value::Value;

/// Ensures a bare number is a float where Lua hands us an integer.
fn f64_arg(v: f32) -> f64 {
    f64::from(v)
}

fn lua_err(err: mlua::Error) -> String {
    err.to_string()
}

fn rt_err(err: String) -> mlua::Error {
    mlua::Error::RuntimeError(err)
}

fn mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub struct LuaBehaviour {
    path: PathBuf,
    modified: Option<SystemTime>,
    lua: Lua,
}

impl LuaBehaviour {
    pub fn load(runtime: &Runtime, handle: u64, path: &Path) -> Result<Self, String> {
        let modified = mtime(path);
        let lua = build_lua(runtime).map_err(lua_err)?;
        let bind: Function = lua.globals().get("__fabr_bind").map_err(lua_err)?;
        bind.call::<()>(handle).map_err(lua_err)?;
        let source =
            fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        lua.load(&source)
            .set_name(path.display().to_string())
            .exec()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self {
            path: path.to_owned(),
            modified,
            lua,
        })
    }

    pub fn start(&self) -> Result<(), String> {
        call_hook(&self.lua, "Start", ()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    pub fn update(&self, runtime: &Runtime) -> Result<(), String> {
        self.sync_time(runtime)?;
        call_hook(&self.lua, "Update", ()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    pub fn fixed_update(&self, runtime: &Runtime) -> Result<(), String> {
        self.sync_time(runtime)?;
        call_hook(&self.lua, "FixedUpdate", ()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    pub fn trigger(&self, other: u64, entered: bool) -> Result<(), String> {
        let wrap: Function = self.lua.globals().get("__fabr_wrap").map_err(lua_err)?;
        let other_go: mlua::Value = wrap.call(other).map_err(lua_err)?;
        let hook = if entered {
            "OnTriggerEnter"
        } else {
            "OnTriggerExit"
        };
        call_hook(&self.lua, hook, other_go).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    fn sync_time(&self, runtime: &Runtime) -> Result<(), String> {
        let (time, delta) = runtime.with_state(|s| (s.time, s.delta_time));
        let globals = self.lua.globals();
        let time_table: Table = globals.get("Time").map_err(lua_err)?;
        time_table
            .set("deltaTime", f64_arg(delta))
            .map_err(lua_err)?;
        time_table.set("time", f64_arg(time)).map_err(lua_err)?;
        Ok(())
    }

    pub fn changed(&self) -> bool {
        mtime(&self.path) != self.modified
    }

    pub fn reload(&mut self, runtime: &Runtime, handle: u64) -> Result<(), String> {
        let next = Self::load(runtime, handle, &self.path)?;
        *self = next;
        self.start()
    }
}

fn call_hook<A: mlua::IntoLuaMulti>(lua: &Lua, name: &str, args: A) -> mlua::Result<()> {
    let func: Option<Function> = lua.globals().get(name)?;
    if let Some(func) = func {
        func.call::<()>(args)?;
    }
    Ok(())
}

fn build_lua(runtime: &Runtime) -> mlua::Result<Lua> {
    let lua = Lua::new();
    let fabr = lua.create_table()?;

    let rt = runtime.clone();
    fabr.set(
        "log",
        lua.create_function(move |_, msg: String| {
            rt.execute(Op::Log, &[Value::Str(msg)]).map_err(rt_err)?;
            Ok(())
        })?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "find",
        lua.create_function(move |_, name: String| -> mlua::Result<Option<u64>> {
            match rt
                .execute(Op::FindObject, &[Value::Str(name)])
                .map_err(rt_err)?
            {
                Value::Handle(h) => Ok(Some(h)),
                _ => Ok(None),
            }
        })?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "get_name",
        lua.create_function(move |_, h: u64| -> mlua::Result<String> {
            match rt
                .execute(Op::GetName, &[Value::Handle(h)])
                .map_err(rt_err)?
            {
                Value::Str(s) => Ok(s),
                other => Err(rt_err(format!("get_name: unexpected {other:?}"))),
            }
        })?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "set_name",
        lua.create_function(move |_, (h, name): (u64, String)| -> mlua::Result<()> {
            rt.execute(Op::SetName, &[Value::Handle(h), Value::Str(name)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "get_position",
        lua.create_function(move |_, h: u64| -> mlua::Result<(f64, f64, f64)> {
            vec3_ret(&rt, Op::GetPosition, h)
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_position",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                vec3_call(&rt, Op::SetPosition, h, x, y, z)
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_rotation",
        lua.create_function(move |_, h: u64| -> mlua::Result<(f64, f64, f64)> {
            vec3_ret(&rt, Op::GetRotationEuler, h)
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_rotation",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                vec3_call(&rt, Op::SetRotationEuler, h, x, y, z)
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_scale",
        lua.create_function(move |_, h: u64| -> mlua::Result<(f64, f64, f64)> {
            vec3_ret(&rt, Op::GetScale, h)
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_scale",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                vec3_call(&rt, Op::SetScale, h, x, y, z)
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "translate",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                vec3_call(&rt, Op::Translate, h, x, y, z)
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "rotate",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                vec3_call(&rt, Op::Rotate, h, x, y, z)
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "destroy",
        lua.create_function(move |_, h: u64| -> mlua::Result<()> {
            rt.execute(Op::Destroy, &[Value::Handle(h)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "delta_time",
        lua.create_function(move |_, ()| -> mlua::Result<f64> {
            Ok(match rt.execute(Op::DeltaTime, &[]).map_err(rt_err)? {
                Value::Num(n) => n,
                _ => 0.0,
            })
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "time",
        lua.create_function(move |_, ()| -> mlua::Result<f64> {
            Ok(match rt.execute(Op::Time, &[]).map_err(rt_err)? {
                Value::Num(n) => n,
                _ => 0.0,
            })
        })?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "raycast",
        lua.create_function(
            move |_,
                  (ox, oy, oz, dx, dy, dz, max): (f64, f64, f64, f64, f64, f64, f64)|
                  -> mlua::Result<Option<u64>> {
                match rt
                    .execute(
                        Op::Raycast,
                        &[
                            Value::Vec3([ox as f32, oy as f32, oz as f32]),
                            Value::Vec3([dx as f32, dy as f32, dz as f32]),
                            Value::Num(max),
                        ],
                    )
                    .map_err(rt_err)?
                {
                    Value::Handle(h) => Ok(Some(h)),
                    _ => Ok(None),
                }
            },
        )?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "audio_play",
        lua.create_function(move |_, h: u64| -> mlua::Result<()> {
            rt.execute(Op::AudioPlay, &[Value::Handle(h)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "audio_stop",
        lua.create_function(move |_, h: u64| -> mlua::Result<()> {
            rt.execute(Op::AudioStop, &[Value::Handle(h)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "instantiate",
        lua.create_function(move |_, h: u64| -> mlua::Result<Option<u64>> {
            match rt
                .execute(Op::Instantiate, &[Value::Handle(h)])
                .map_err(rt_err)?
            {
                Value::Handle(bits) => Ok(Some(bits)),
                _ => Ok(None),
            }
        })?,
    )?;

    lua.globals().set("_fabr", fabr)?;
    lua.load(include_str!("lua_sdk.lua"))
        .set_name("fabr_sdk")
        .exec()?;
    Ok(lua)
}

fn vec3_ret(runtime: &Runtime, op: Op, handle: u64) -> mlua::Result<(f64, f64, f64)> {
    match runtime
        .execute(op, &[Value::Handle(handle)])
        .map_err(rt_err)?
    {
        Value::Vec3([x, y, z]) => Ok((f64::from(x), f64::from(y), f64::from(z))),
        other => Err(rt_err(format!("expected Vec3, got {other:?}"))),
    }
}

fn vec3_call(runtime: &Runtime, op: Op, handle: u64, x: f64, y: f64, z: f64) -> mlua::Result<()> {
    runtime
        .execute(
            op,
            &[
                Value::Handle(handle),
                Value::Vec3([x as f32, y as f32, z as f32]),
            ],
        )
        .map_err(rt_err)?;
    Ok(())
}
