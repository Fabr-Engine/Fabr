//! Lua host: runs `.lua` behaviours against the shared op table with a Unity-shaped SDK.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use mlua::{Function, Lua, Table};

use crate::runtime::{Op, Runtime};
use crate::value::Value;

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
    object: u64,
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
            object: handle,
            path: path.to_owned(),
            modified,
            lua,
        })
    }

    /// Unity: `Awake`.
    pub fn awake(&self) -> Result<(), String> {
        call_hook(&self.lua, "Awake", ()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    pub fn start(&self) -> Result<(), String> {
        call_hook(&self.lua, "Start", ()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// Unity: `OnEnable`.
    pub fn on_enable(&self) -> Result<(), String> {
        call_hook(&self.lua, "OnEnable", ()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// Unity: `OnDisable` (stops running coroutines like Unity).
    pub fn on_disable(&self) -> Result<(), String> {
        self.stop_coroutines()?;
        call_hook(&self.lua, "OnDisable", ()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// Unity: `LateUpdate`.
    pub fn late_update(&self) -> Result<(), String> {
        call_hook(&self.lua, "LateUpdate", ()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// Unity: `OnDestroy` (stops running coroutines like Unity).
    pub fn on_destroy(&self) -> Result<(), String> {
        self.stop_coroutines()?;
        call_hook(&self.lua, "OnDestroy", ()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    fn stop_coroutines(&self) -> Result<(), String> {
        let stop: Function = self
            .lua
            .globals()
            .get("StopAllCoroutines")
            .map_err(lua_err)?;
        stop.call::<()>(())
            .map_err(|e| format!("{}: {e}", self.path.display()))
    }

    fn tick_coroutines(&self, runtime: &Runtime, mode: &str) -> Result<(), String> {
        let dt = runtime.with_state(|s| {
            if mode == "fixed" {
                s.fixed_delta_time
            } else {
                s.delta_time
            }
        });
        let tick: Function = self
            .lua
            .globals()
            .get("__fabr_tick_coroutines")
            .map_err(lua_err)?;
        tick.call::<()>((f64::from(dt), mode))
            .map_err(|e| format!("{}: {e}", self.path.display()))
    }

    fn notify_step(&self, mode: &str, id: u64) -> Result<(), String> {
        let hook: Function = self
            .lua
            .globals()
            .get("__fabr_step_begin")
            .map_err(lua_err)?;
        hook.call::<()>((mode, id as f64))
            .map_err(|e| format!("{}: {e}", self.path.display()))
    }

    fn alive(&self, runtime: &Runtime) -> bool {
        let handle = fabr_core::Handle::<fabr_world::WorldObject>::from_bits(self.object);
        runtime.with_state(|s| s.world.object(handle).is_some())
    }

    pub fn update(&self, runtime: &Runtime) -> Result<(), String> {
        let frame = runtime.with_state(|s| s.frame_count);
        self.notify_step("frame", frame)?;
        call_hook(&self.lua, "Update", ()).map_err(|e| format!("{}: {e}", self.path.display()))?;
        if !self.alive(runtime) {
            return self.stop_coroutines();
        }
        self.tick_coroutines(runtime, "frame")
    }

    pub fn fixed_update(&self, runtime: &Runtime) -> Result<(), String> {
        let (frame, fixed_step) = runtime.with_state(|s| {
            let fixed_step = if s.fixed_delta_time > 0.0 {
                (s.fixed_time / s.fixed_delta_time).round() as u64
            } else {
                0
            };
            (s.frame_count, fixed_step)
        });
        self.notify_step("frame", frame)?;
        self.notify_step("fixed", fixed_step)?;
        call_hook(&self.lua, "FixedUpdate", ())
            .map_err(|e| format!("{}: {e}", self.path.display()))?;
        if !self.alive(runtime) {
            return self.stop_coroutines();
        }
        self.tick_coroutines(runtime, "fixed")
    }

    /// Calls `hook(other)` where `other` is wrapped as a `GameObject` (trigger and collision
    /// callbacks).
    pub fn object_hook(&self, hook: &str, other: u64) -> Result<(), String> {
        let wrap: Function = self.lua.globals().get("__fabr_wrap").map_err(lua_err)?;
        let other_go: mlua::Value = wrap.call(other).map_err(lua_err)?;
        call_hook(&self.lua, hook, other_go).map_err(|e| format!("{}: {e}", self.path.display()))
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
                  (ox, oy, oz, dx, dy, dz, max, mask): (
                f64,
                f64,
                f64,
                f64,
                f64,
                f64,
                Option<f64>,
                Option<f64>,
            )|
                  -> mlua::Result<Option<u64>> {
                let mut args = vec![
                    Value::Vec3([ox as f32, oy as f32, oz as f32]),
                    Value::Vec3([dx as f32, dy as f32, dz as f32]),
                    Value::Num(max.unwrap_or(1000.0)),
                ];
                if let Some(mask) = mask {
                    args.push(Value::Num(mask));
                }
                match rt.execute(Op::Raycast, &args).map_err(rt_err)? {
                    Value::Handle(h) => Ok(Some(h)),
                    _ => Ok(None),
                }
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "raycast_all_count",
        lua.create_function(
            move |_,
                  (ox, oy, oz, dx, dy, dz, max, mask): (
                f64,
                f64,
                f64,
                f64,
                f64,
                f64,
                Option<f64>,
                Option<f64>,
            )|
                  -> mlua::Result<u32> {
                let mut args = vec![
                    Value::Vec3([ox as f32, oy as f32, oz as f32]),
                    Value::Vec3([dx as f32, dy as f32, dz as f32]),
                    Value::Num(max.unwrap_or(1000.0)),
                ];
                if let Some(mask) = mask {
                    args.push(Value::Num(mask));
                }
                match rt.execute(Op::RaycastAllCount, &args).map_err(rt_err)? {
                    Value::Num(n) => Ok(n as u32),
                    _ => Ok(0),
                }
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "raycast_all_get",
        lua.create_function(move |_, index: u32| -> mlua::Result<Option<u64>> {
            opt_handle(&rt, Op::RaycastAllGet, &[Value::Num(f64::from(index))])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "overlap_sphere_count",
        lua.create_function(
            move |_,
                  (x, y, z, radius, mask): (f64, f64, f64, f64, Option<f64>)|
                  -> mlua::Result<u32> {
                let mut args = vec![
                    Value::Vec3([x as f32, y as f32, z as f32]),
                    Value::Num(radius),
                ];
                if let Some(mask) = mask {
                    args.push(Value::Num(mask));
                }
                match rt.execute(Op::OverlapSphereCount, &args).map_err(rt_err)? {
                    Value::Num(n) => Ok(n as u32),
                    _ => Ok(0),
                }
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "overlap_sphere_get",
        lua.create_function(move |_, index: u32| -> mlua::Result<Option<u64>> {
            opt_handle(&rt, Op::OverlapSphereGet, &[Value::Num(f64::from(index))])
        })?,
    )?;
    for (name, op) in [
        ("query_hit_point", Op::GetQueryHitPoint),
        ("query_hit_normal", Op::GetQueryHitNormal),
    ] {
        let rt = runtime.clone();
        fabr.set(
            name,
            lua.create_function(move |_, index: u32| -> mlua::Result<(f64, f64, f64)> {
                match rt
                    .execute(op, &[Value::Num(f64::from(index))])
                    .map_err(rt_err)?
                {
                    Value::Vec3([x, y, z]) => Ok((f64::from(x), f64::from(y), f64::from(z))),
                    other => Err(rt_err(format!("{name}: unexpected {other:?}"))),
                }
            })?,
        )?;
    }
    let rt = runtime.clone();
    fabr.set(
        "query_hit_distance",
        lua.create_function(move |_, index: u32| -> mlua::Result<f64> {
            Ok(
                match rt
                    .execute(Op::GetQueryHitDistance, &[Value::Num(f64::from(index))])
                    .map_err(rt_err)?
                {
                    Value::Num(n) => n,
                    _ => 0.0,
                },
            )
        })?,
    )?;
    for (name, op) in [
        ("last_hit_point", Op::GetLastHitPoint),
        ("last_hit_normal", Op::GetLastHitNormal),
    ] {
        let rt = runtime.clone();
        fabr.set(
            name,
            lua.create_function(move |_, ()| -> mlua::Result<(f64, f64, f64)> {
                match rt.execute(op, &[]).map_err(rt_err)? {
                    Value::Vec3([x, y, z]) => Ok((f64::from(x), f64::from(y), f64::from(z))),
                    other => Err(rt_err(format!("{name}: unexpected {other:?}"))),
                }
            })?,
        )?;
    }
    let rt = runtime.clone();
    fabr.set(
        "last_hit_distance",
        lua.create_function(move |_, ()| -> mlua::Result<f64> {
            Ok(
                match rt.execute(Op::GetLastHitDistance, &[]).map_err(rt_err)? {
                    Value::Num(n) => n,
                    _ => 0.0,
                },
            )
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_lossy_scale",
        lua.create_function(move |_, h: u64| -> mlua::Result<(f64, f64, f64)> {
            vec3_ret(&rt, Op::GetLossyScale, h)
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "transform_direction",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<(f64, f64, f64)> {
                vec3_point(&rt, Op::TransformDirection, h, x, y, z)
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "inverse_transform_direction",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<(f64, f64, f64)> {
                vec3_point(&rt, Op::InverseTransformDirection, h, x, y, z)
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "is_child_of",
        lua.create_function(move |_, (h, p): (u64, u64)| -> mlua::Result<bool> {
            bool_ret(&rt, Op::IsChildOf, &[Value::Handle(h), Value::Handle(p)])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "detach_children",
        lua.create_function(move |_, h: u64| -> mlua::Result<()> {
            rt.execute(Op::DetachChildren, &[Value::Handle(h)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_gravity",
        lua.create_function(move |_, (x, y, z): (f64, f64, f64)| -> mlua::Result<()> {
            rt.execute(
                Op::SetGravity,
                &[Value::Vec3([x as f32, y as f32, z as f32])],
            )
            .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_gravity",
        lua.create_function(move |_, ()| -> mlua::Result<(f64, f64, f64)> {
            match rt.execute(Op::GetGravity, &[]).map_err(rt_err)? {
                Value::Vec3([x, y, z]) => Ok((f64::from(x), f64::from(y), f64::from(z))),
                other => Err(rt_err(format!("get_gravity: unexpected {other:?}"))),
            }
        })?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "load_scene",
        lua.create_function(
            move |_, (path, additive): (String, Option<bool>)| -> mlua::Result<bool> {
                bool_ret(
                    &rt,
                    Op::LoadScene,
                    &[Value::Str(path), Value::Bool(additive.unwrap_or(false))],
                )
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "dont_destroy_on_load",
        lua.create_function(move |_, h: u64| -> mlua::Result<()> {
            rt.execute(Op::DontDestroyOnLoad, &[Value::Handle(h)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_script",
        lua.create_function(move |_, (h, path): (u64, String)| -> mlua::Result<bool> {
            bool_ret(&rt, Op::SetScript, &[Value::Handle(h), Value::Str(path)])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_layer",
        lua.create_function(move |_, (h, layer): (u64, f64)| -> mlua::Result<()> {
            rt.execute(Op::SetLayer, &[Value::Handle(h), Value::Num(layer)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_layer",
        lua.create_function(move |_, h: u64| -> mlua::Result<f64> {
            Ok(
                match rt
                    .execute(Op::GetLayer, &[Value::Handle(h)])
                    .map_err(rt_err)?
                {
                    Value::Num(n) => n,
                    _ => 0.0,
                },
            )
        })?,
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
        "instantiate_prefab",
        lua.create_function(
            move |_, (path, position, rotation): (String, Option<Table>, Option<Table>)| {
                let vec_arg = |t: Option<Table>| -> mlua::Result<Value> {
                    let Some(t) = t else {
                        return Ok(Value::Nil);
                    };
                    let x: Option<f64> = t.get("x")?;
                    let y: Option<f64> = t.get("y")?;
                    let z: Option<f64> = t.get("z")?;
                    Ok(match (x, y, z) {
                        (Some(x), Some(y), Some(z)) => Value::Vec3([x as f32, y as f32, z as f32]),
                        _ => Value::Nil,
                    })
                };
                let position = vec_arg(position)?;
                let rotation = vec_arg(rotation)?;
                match rt
                    .execute(
                        Op::InstantiatePrefab,
                        &[Value::Str(path), position, rotation],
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

    let rt = runtime.clone();
    fabr.set(
        "create_gameobject",
        lua.create_function(
            move |_, (name, parent): (String, Option<u64>)| -> mlua::Result<u64> {
                let parent = match parent {
                    Some(p) => Value::Handle(p),
                    None => Value::Nil,
                };
                match rt
                    .execute(Op::CreateGameObject, &[Value::Str(name), parent])
                    .map_err(rt_err)?
                {
                    Value::Handle(h) => Ok(h),
                    other => Err(rt_err(format!("create_gameobject: unexpected {other:?}"))),
                }
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "create_primitive",
        lua.create_function(
            move |_, (kind, parent): (String, Option<u64>)| -> mlua::Result<u64> {
                let parent = match parent {
                    Some(p) => Value::Handle(p),
                    None => Value::Nil,
                };
                match rt
                    .execute(Op::CreatePrimitive, &[Value::Str(kind), parent])
                    .map_err(rt_err)?
                {
                    Value::Handle(h) => Ok(h),
                    other => Err(rt_err(format!("create_primitive: unexpected {other:?}"))),
                }
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_active",
        lua.create_function(move |_, (h, active): (u64, bool)| -> mlua::Result<()> {
            rt.execute(Op::SetActive, &[Value::Handle(h), Value::Bool(active)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_active_self",
        lua.create_function(move |_, h: u64| -> mlua::Result<bool> {
            bool_ret(&rt, Op::GetActiveSelf, &[Value::Handle(h)])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_active_in_hierarchy",
        lua.create_function(move |_, h: u64| -> mlua::Result<bool> {
            bool_ret(&rt, Op::GetActiveInHierarchy, &[Value::Handle(h)])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_parent",
        lua.create_function(
            move |_, (h, parent, stays): (u64, Option<u64>, Option<bool>)| -> mlua::Result<()> {
                let parent = match parent {
                    Some(p) => Value::Handle(p),
                    None => Value::Nil,
                };
                rt.execute(
                    Op::SetParent,
                    &[Value::Handle(h), parent, Value::Bool(stays.unwrap_or(true))],
                )
                .map_err(rt_err)?;
                Ok(())
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_parent",
        lua.create_function(move |_, h: u64| -> mlua::Result<Option<u64>> {
            opt_handle(&rt, Op::GetParent, &[Value::Handle(h)])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_child_count",
        lua.create_function(move |_, h: u64| -> mlua::Result<u32> {
            match rt
                .execute(Op::GetChildCount, &[Value::Handle(h)])
                .map_err(rt_err)?
            {
                Value::Num(n) => Ok(n as u32),
                other => Err(rt_err(format!("get_child_count: unexpected {other:?}"))),
            }
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_child",
        lua.create_function(move |_, (h, i): (u64, u32)| -> mlua::Result<Option<u64>> {
            opt_handle(
                &rt,
                Op::GetChild,
                &[Value::Handle(h), Value::Num(f64::from(i))],
            )
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "find_child",
        lua.create_function(
            move |_, (h, name): (u64, String)| -> mlua::Result<Option<u64>> {
                opt_handle(&rt, Op::FindChild, &[Value::Handle(h), Value::Str(name)])
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_root",
        lua.create_function(move |_, h: u64| -> mlua::Result<u64> {
            match rt
                .execute(Op::GetRoot, &[Value::Handle(h)])
                .map_err(rt_err)?
            {
                Value::Handle(r) => Ok(r),
                other => Err(rt_err(format!("get_root: unexpected {other:?}"))),
            }
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_local_position",
        lua.create_function(move |_, h: u64| -> mlua::Result<(f64, f64, f64)> {
            vec3_ret(&rt, Op::GetLocalPosition, h)
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_local_position",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                vec3_call(&rt, Op::SetLocalPosition, h, x, y, z)
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_local_rotation",
        lua.create_function(move |_, h: u64| -> mlua::Result<(f64, f64, f64)> {
            vec3_ret(&rt, Op::GetLocalRotationEuler, h)
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_local_rotation",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                vec3_call(&rt, Op::SetLocalRotationEuler, h, x, y, z)
            },
        )?,
    )?;
    for (name, op) in [
        ("get_forward", Op::GetForward),
        ("get_right", Op::GetRight),
        ("get_up", Op::GetUp),
    ] {
        let rt = runtime.clone();
        fabr.set(
            name,
            lua.create_function(move |_, h: u64| -> mlua::Result<(f64, f64, f64)> {
                vec3_ret(&rt, op, h)
            })?,
        )?;
    }
    let rt = runtime.clone();
    fabr.set(
        "transform_point",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<(f64, f64, f64)> {
                vec3_point(&rt, Op::TransformPoint, h, x, y, z)
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "inverse_transform_point",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<(f64, f64, f64)> {
                vec3_point(&rt, Op::InverseTransformPoint, h, x, y, z)
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "add_component",
        lua.create_function(move |_, (h, kind): (u64, String)| -> mlua::Result<bool> {
            bool_ret(&rt, Op::AddComponent, &[Value::Handle(h), Value::Str(kind)])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "remove_component",
        lua.create_function(move |_, (h, kind): (u64, String)| -> mlua::Result<bool> {
            bool_ret(
                &rt,
                Op::RemoveComponent,
                &[Value::Handle(h), Value::Str(kind)],
            )
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "has_component",
        lua.create_function(move |_, (h, kind): (u64, String)| -> mlua::Result<bool> {
            bool_ret(&rt, Op::HasComponent, &[Value::Handle(h), Value::Str(kind)])
        })?,
    )?;

    for (name, op) in [
        ("fixed_delta_time", Op::GetFixedDeltaTime),
        ("fixed_time", Op::GetFixedTime),
        ("unscaled_delta_time", Op::GetUnscaledDeltaTime),
        ("unscaled_time", Op::GetUnscaledTime),
        ("time_scale", Op::GetTimeScale),
        ("frame_count", Op::GetFrameCount),
        ("realtime_since_startup", Op::GetRealtimeSinceStartup),
    ] {
        let rt = runtime.clone();
        fabr.set(
            name,
            lua.create_function(move |_, ()| -> mlua::Result<f64> {
                Ok(match rt.execute(op, &[]).map_err(rt_err)? {
                    Value::Num(n) => n,
                    _ => 0.0,
                })
            })?,
        )?;
    }
    let rt = runtime.clone();
    fabr.set(
        "set_time_scale",
        lua.create_function(move |_, scale: f64| -> mlua::Result<()> {
            rt.execute(Op::SetTimeScale, &[Value::Num(scale)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    for (name, op) in [
        ("get_key", Op::GetKey),
        ("get_key_down", Op::GetKeyDown),
        ("get_key_up", Op::GetKeyUp),
    ] {
        let rt = runtime.clone();
        fabr.set(
            name,
            lua.create_function(move |_, key: u32| -> mlua::Result<bool> {
                bool_ret(&rt, op, &[Value::Num(f64::from(key))])
            })?,
        )?;
    }
    let rt = runtime.clone();
    fabr.set(
        "get_axis",
        lua.create_function(move |_, name: String| -> mlua::Result<f64> {
            Ok(
                match rt
                    .execute(Op::GetAxis, &[Value::Str(name)])
                    .map_err(rt_err)?
                {
                    Value::Num(n) => n,
                    _ => 0.0,
                },
            )
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_axis_raw",
        lua.create_function(move |_, name: String| -> mlua::Result<f64> {
            Ok(
                match rt
                    .execute(Op::GetAxisRaw, &[Value::Str(name)])
                    .map_err(rt_err)?
                {
                    Value::Num(n) => n,
                    _ => 0.0,
                },
            )
        })?,
    )?;
    for (name, op) in [
        ("mouse_button", Op::GetMouseButton),
        ("mouse_button_down", Op::GetMouseButtonDown),
        ("mouse_button_up", Op::GetMouseButtonUp),
    ] {
        let rt = runtime.clone();
        fabr.set(
            name,
            lua.create_function(move |_, button: u32| -> mlua::Result<bool> {
                bool_ret(&rt, op, &[Value::Num(f64::from(button))])
            })?,
        )?;
    }
    let rt = runtime.clone();
    fabr.set(
        "mouse_position",
        lua.create_function(move |_, ()| -> mlua::Result<(f64, f64)> {
            match rt.execute(Op::GetMousePosition, &[]).map_err(rt_err)? {
                Value::Vec3([x, y, _]) => Ok((f64::from(x), f64::from(y))),
                other => Err(rt_err(format!("mouse_position: unexpected {other:?}"))),
            }
        })?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "any_key",
        lua.create_function(move |_, ()| -> mlua::Result<bool> { bool_ret(&rt, Op::AnyKey, &[]) })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "any_key_down",
        lua.create_function(move |_, ()| -> mlua::Result<bool> {
            bool_ret(&rt, Op::AnyKeyDown, &[])
        })?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "set_mesh",
        lua.create_function(move |_, (h, spec): (u64, String)| -> mlua::Result<()> {
            rt.execute(Op::SetMesh, &[Value::Handle(h), Value::Str(spec)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_mesh",
        lua.create_function(move |_, h: u64| -> mlua::Result<String> {
            str_ret(&rt, Op::GetMesh, &[Value::Handle(h)])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_material_color",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                rt.execute(
                    Op::SetMaterialColor,
                    &[
                        Value::Handle(h),
                        Value::Vec3([x as f32, y as f32, z as f32]),
                    ],
                )
                .map_err(rt_err)?;
                Ok(())
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_material_color",
        lua.create_function(move |_, h: u64| -> mlua::Result<(f64, f64, f64)> {
            vec3_ret(&rt, Op::GetMaterialColor, h)
        })?,
    )?;
    for (name, op) in [
        ("set_material_metallic", Op::SetMaterialMetallic),
        ("set_material_roughness", Op::SetMaterialRoughness),
    ] {
        let rt = runtime.clone();
        fabr.set(
            name,
            lua.create_function(move |_, (h, v): (u64, f64)| -> mlua::Result<()> {
                rt.execute(op, &[Value::Handle(h), Value::Num(v)])
                    .map_err(rt_err)?;
                Ok(())
            })?,
        )?;
    }
    for (name, op) in [
        ("get_material_metallic", Op::GetMaterialMetallic),
        ("get_material_roughness", Op::GetMaterialRoughness),
    ] {
        let rt = runtime.clone();
        fabr.set(
            name,
            lua.create_function(move |_, h: u64| -> mlua::Result<f64> {
                Ok(match rt.execute(op, &[Value::Handle(h)]).map_err(rt_err)? {
                    Value::Num(n) => n,
                    _ => 0.0,
                })
            })?,
        )?;
    }
    let rt = runtime.clone();
    fabr.set(
        "set_material_texture",
        lua.create_function(
            move |_, (h, path): (u64, Option<String>)| -> mlua::Result<()> {
                let value = match path {
                    Some(p) => Value::Str(p),
                    None => Value::Nil,
                };
                rt.execute(Op::SetMaterialTexture, &[Value::Handle(h), value])
                    .map_err(rt_err)?;
                Ok(())
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_material_texture",
        lua.create_function(move |_, h: u64| -> mlua::Result<String> {
            str_ret(&rt, Op::GetMaterialTexture, &[Value::Handle(h)])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_material_shader",
        lua.create_function(move |_, (h, name): (u64, String)| -> mlua::Result<()> {
            rt.execute(Op::SetMaterialShader, &[Value::Handle(h), Value::Str(name)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_material_shader",
        lua.create_function(move |_, h: u64| -> mlua::Result<String> {
            str_ret(&rt, Op::GetMaterialShader, &[Value::Handle(h)])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_sprite_texture",
        lua.create_function(
            move |_, (h, path): (u64, Option<String>)| -> mlua::Result<()> {
                let value = match path {
                    Some(p) => Value::Str(p),
                    None => Value::Nil,
                };
                rt.execute(Op::SetSpriteTexture, &[Value::Handle(h), value])
                    .map_err(rt_err)?;
                Ok(())
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_sprite_color",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                rt.execute(
                    Op::SetSpriteColor,
                    &[
                        Value::Handle(h),
                        Value::Vec3([x as f32, y as f32, z as f32]),
                    ],
                )
                .map_err(rt_err)?;
                Ok(())
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_sprite_size",
        lua.create_function(move |_, (h, w, hh): (u64, f64, f64)| -> mlua::Result<()> {
            rt.execute(
                Op::SetSpriteSize,
                &[Value::Handle(h), Value::Num(w), Value::Num(hh)],
            )
            .map_err(rt_err)?;
            Ok(())
        })?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "set_maximum_delta_time",
        lua.create_function(move |_, v: f64| -> mlua::Result<()> {
            rt.execute(Op::SetMaximumDeltaTime, &[Value::Num(v)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_maximum_delta_time",
        lua.create_function(move |_, ()| -> mlua::Result<f64> {
            Ok(
                match rt.execute(Op::GetMaximumDeltaTime, &[]).map_err(rt_err)? {
                    Value::Num(n) => n,
                    _ => 0.0,
                },
            )
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_velocity",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                rt.execute(
                    Op::SetVelocity,
                    &[
                        Value::Handle(h),
                        Value::Vec3([x as f32, y as f32, z as f32]),
                    ],
                )
                .map_err(rt_err)?;
                Ok(())
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_velocity",
        lua.create_function(move |_, h: u64| -> mlua::Result<(f64, f64, f64)> {
            vec3_ret(&rt, Op::GetVelocity, h)
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "add_force",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                rt.execute(
                    Op::AddForce,
                    &[
                        Value::Handle(h),
                        Value::Vec3([x as f32, y as f32, z as f32]),
                    ],
                )
                .map_err(rt_err)?;
                Ok(())
            },
        )?,
    )?;

    let rt = runtime.clone();
    fabr.set(
        "find_camera",
        lua.create_function(move |_, ()| -> mlua::Result<Option<u64>> {
            opt_handle(&rt, Op::FindCamera, &[])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_camera_fov",
        lua.create_function(move |_, (h, v): (u64, f64)| -> mlua::Result<()> {
            rt.execute(Op::SetCameraFieldOfView, &[Value::Handle(h), Value::Num(v)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_camera_fov",
        lua.create_function(move |_, h: u64| -> mlua::Result<f64> {
            Ok(
                match rt
                    .execute(Op::GetCameraFieldOfView, &[Value::Handle(h)])
                    .map_err(rt_err)?
                {
                    Value::Num(n) => n,
                    _ => 0.0,
                },
            )
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_camera_orthographic",
        lua.create_function(move |_, (h, v): (u64, bool)| -> mlua::Result<()> {
            rt.execute(
                Op::SetCameraOrthographic,
                &[Value::Handle(h), Value::Bool(v)],
            )
            .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_camera_orthographic",
        lua.create_function(move |_, h: u64| -> mlua::Result<bool> {
            bool_ret(&rt, Op::GetCameraOrthographic, &[Value::Handle(h)])
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_light_color",
        lua.create_function(
            move |_, (h, x, y, z): (u64, f64, f64, f64)| -> mlua::Result<()> {
                rt.execute(
                    Op::SetLightColor,
                    &[
                        Value::Handle(h),
                        Value::Vec3([x as f32, y as f32, z as f32]),
                    ],
                )
                .map_err(rt_err)?;
                Ok(())
            },
        )?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_light_color",
        lua.create_function(move |_, h: u64| -> mlua::Result<(f64, f64, f64)> {
            vec3_ret(&rt, Op::GetLightColor, h)
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "set_light_intensity",
        lua.create_function(move |_, (h, v): (u64, f64)| -> mlua::Result<()> {
            rt.execute(Op::SetLightIntensity, &[Value::Handle(h), Value::Num(v)])
                .map_err(rt_err)?;
            Ok(())
        })?,
    )?;
    let rt = runtime.clone();
    fabr.set(
        "get_light_intensity",
        lua.create_function(move |_, h: u64| -> mlua::Result<f64> {
            Ok(
                match rt
                    .execute(Op::GetLightIntensity, &[Value::Handle(h)])
                    .map_err(rt_err)?
                {
                    Value::Num(n) => n,
                    _ => 0.0,
                },
            )
        })?,
    )?;

    lua.globals().set("_fabr", fabr)?;
    lua.load(include_str!("lua_sdk.lua"))
        .set_name("fabr_sdk")
        .exec()?;
    Ok(lua)
}

fn str_ret(runtime: &Runtime, op: Op, args: &[Value]) -> mlua::Result<String> {
    match runtime.execute(op, args).map_err(rt_err)? {
        Value::Str(s) => Ok(s),
        other => Err(rt_err(format!("expected string, got {other:?}"))),
    }
}

fn bool_ret(runtime: &Runtime, op: Op, args: &[Value]) -> mlua::Result<bool> {
    match runtime.execute(op, args).map_err(rt_err)? {
        Value::Bool(b) => Ok(b),
        other => Err(rt_err(format!("expected bool, got {other:?}"))),
    }
}

fn opt_handle(runtime: &Runtime, op: Op, args: &[Value]) -> mlua::Result<Option<u64>> {
    match runtime.execute(op, args).map_err(rt_err)? {
        Value::Handle(h) => Ok(Some(h)),
        Value::Nil => Ok(None),
        other => Err(rt_err(format!("expected handle, got {other:?}"))),
    }
}

fn vec3_point(
    runtime: &Runtime,
    op: Op,
    handle: u64,
    x: f64,
    y: f64,
    z: f64,
) -> mlua::Result<(f64, f64, f64)> {
    match runtime
        .execute(
            op,
            &[
                Value::Handle(handle),
                Value::Vec3([x as f32, y as f32, z as f32]),
            ],
        )
        .map_err(rt_err)?
    {
        Value::Vec3([x, y, z]) => Ok((f64::from(x), f64::from(y), f64::from(z))),
        other => Err(rt_err(format!("expected Vec3, got {other:?}"))),
    }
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
