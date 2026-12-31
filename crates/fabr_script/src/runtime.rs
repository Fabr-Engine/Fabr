//! Shared script runtime: the op table every language host executes against.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use fabr_audio::Mixer;
use fabr_core::Handle;
use fabr_math::{EulerRot, Quat, Vec3};
use fabr_scene::{AudioSource, Transform};
use fabr_world::{World, WorldObject};

use crate::value::Value;

/// Ops shared by Lua, C# and Rust plugins. The discriminants are the C ABI op codes.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Log = 1,
    FindObject = 2,
    GetName = 3,
    SetName = 4,
    GetPosition = 5,
    SetPosition = 6,
    GetRotationEuler = 7,
    SetRotationEuler = 8,
    GetScale = 9,
    SetScale = 10,
    Translate = 11,
    Rotate = 12,
    Destroy = 13,
    DeltaTime = 14,
    Time = 15,
    Raycast = 16,
    AudioPlay = 17,
    AudioStop = 18,
    Instantiate = 19,
}

impl Op {
    pub fn from_code(code: u32) -> Option<Self> {
        Some(match code {
            1 => Op::Log,
            2 => Op::FindObject,
            3 => Op::GetName,
            4 => Op::SetName,
            5 => Op::GetPosition,
            6 => Op::SetPosition,
            7 => Op::GetRotationEuler,
            8 => Op::SetRotationEuler,
            9 => Op::GetScale,
            10 => Op::SetScale,
            11 => Op::Translate,
            12 => Op::Rotate,
            13 => Op::Destroy,
            14 => Op::DeltaTime,
            15 => Op::Time,
            16 => Op::Raycast,
            17 => Op::AudioPlay,
            18 => Op::AudioStop,
            19 => Op::Instantiate,
            _ => return None,
        })
    }
}

pub struct RuntimeState {
    pub world: World,
    pub time: f32,
    pub delta_time: f32,
    pub logs: Vec<String>,
    pub audio: Arc<Mutex<Mixer>>,
}

impl RuntimeState {
    fn object(&self, handle: u64) -> Result<Handle<WorldObject>, String> {
        let handle = Handle::<WorldObject>::from_bits(handle);
        if self.world.object(handle).is_some() {
            Ok(handle)
        } else {
            Err(format!("invalid object handle {handle:?}"))
        }
    }

    fn transform_mut(&mut self, handle: u64) -> Result<&mut Transform, String> {
        let handle = self.object(handle)?;
        self.world
            .get_mut::<Transform>(handle)
            .ok_or_else(|| "object has no transform".to_owned())
    }

    pub fn execute(&mut self, op: Op, args: &[Value]) -> Result<Value, String> {
        match op {
            Op::Log => {
                let text = args
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                self.logs.push(text);
                Ok(Value::Nil)
            }
            Op::FindObject => {
                let name = args
                    .first()
                    .and_then(Value::as_str)
                    .ok_or_else(|| "FindObject: expected name".to_owned())?;
                let found = self
                    .world
                    .objects()
                    .find(|(_, o)| o.name == name)
                    .map(|(h, _)| Value::Handle(h.bits()))
                    .unwrap_or(Value::Nil);
                Ok(found)
            }
            Op::GetName => {
                let handle = self.arg_handle(args, 0)?;
                let object = self.world.object(self.object(handle)?).expect("checked");
                Ok(Value::Str(object.name.clone()))
            }
            Op::SetName => {
                let handle = self.arg_handle(args, 0)?;
                let name = args
                    .get(1)
                    .and_then(Value::as_str)
                    .ok_or_else(|| "SetName: expected string".to_owned())?
                    .to_owned();
                let h = self.object(handle)?;
                if let Some(object) = self.world.object_mut(h) {
                    object.name = name;
                }
                Ok(Value::Nil)
            }
            Op::GetPosition => {
                let handle = self.arg_handle(args, 0)?;
                let t = self.transform_mut(handle)?;
                Ok(Value::Vec3(t.position.to_array()))
            }
            Op::SetPosition => {
                let handle = self.arg_handle(args, 0)?;
                let v = self.arg_vec3(args, 1)?;
                self.transform_mut(handle)?.position = v;
                Ok(Value::Nil)
            }
            Op::GetRotationEuler => {
                let handle = self.arg_handle(args, 0)?;
                let t = self.transform_mut(handle)?;
                Ok(Value::Vec3(t.euler_degrees().to_array()))
            }
            Op::SetRotationEuler => {
                let handle = self.arg_handle(args, 0)?;
                let v = self.arg_vec3(args, 1)?;
                self.transform_mut(handle)?.set_euler_degrees(v);
                Ok(Value::Nil)
            }
            Op::GetScale => {
                let handle = self.arg_handle(args, 0)?;
                let t = self.transform_mut(handle)?;
                Ok(Value::Vec3(t.scale.to_array()))
            }
            Op::SetScale => {
                let handle = self.arg_handle(args, 0)?;
                let v = self.arg_vec3(args, 1)?;
                self.transform_mut(handle)?.scale = v;
                Ok(Value::Nil)
            }
            Op::Translate => {
                let handle = self.arg_handle(args, 0)?;
                let delta = self.arg_vec3(args, 1)?;
                self.transform_mut(handle)?.position += delta;
                Ok(Value::Nil)
            }
            Op::Rotate => {
                let handle = self.arg_handle(args, 0)?;
                let euler = self.arg_vec3(args, 1)?;
                let t = self.transform_mut(handle)?;
                let delta = Quat::from_euler(
                    EulerRot::YXZ,
                    euler.y.to_radians(),
                    euler.x.to_radians(),
                    euler.z.to_radians(),
                );
                t.rotation *= delta;
                Ok(Value::Nil)
            }
            Op::Destroy => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                self.world.destroy(h);
                Ok(Value::Nil)
            }
            Op::DeltaTime => Ok(Value::Num(f64::from(self.delta_time))),
            Op::Time => Ok(Value::Num(f64::from(self.time))),
            Op::Raycast => {
                let origin = args
                    .first()
                    .and_then(Value::as_vec3)
                    .ok_or_else(|| "Raycast: expected origin".to_owned())?;
                let direction = args
                    .get(1)
                    .and_then(Value::as_vec3)
                    .ok_or_else(|| "Raycast: expected direction".to_owned())?;
                let max_distance = args.get(2).and_then(Value::as_f64).unwrap_or(1000.0) as f32;
                Ok(
                    match fabr_physics::PhysicsWorld::raycast(
                        &self.world,
                        Vec3::from_array(origin),
                        Vec3::from_array(direction),
                        max_distance,
                    ) {
                        Some(hit) => Value::Handle(hit.object.bits()),
                        None => Value::Nil,
                    },
                )
            }
            Op::AudioPlay => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let source = self
                    .world
                    .get::<AudioSource>(h)
                    .cloned()
                    .ok_or_else(|| "AudioSource: object has no AudioSource".to_owned())?;
                let clip_path = source
                    .clip
                    .clone()
                    .filter(|p| !p.is_empty())
                    .ok_or_else(|| "AudioSource: no clip assigned".to_owned())?;
                let clip = fabr_audio::load_wav(Path::new(&clip_path))?;
                let mut mixer = self
                    .audio
                    .lock()
                    .map_err(|_| "audio mixer lock poisoned".to_owned())?;
                mixer.play(Some(handle), Arc::new(clip), source.volume, source.looping);
                Ok(Value::Nil)
            }
            Op::Instantiate => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let clone = self
                    .world
                    .instantiate(h)
                    .ok_or_else(|| "Instantiate failed".to_owned())?;
                Ok(Value::Handle(clone.bits()))
            }
            Op::AudioStop => {
                let handle = self.arg_handle(args, 0)?;
                let _ = self.object(handle)?;
                let mut mixer = self
                    .audio
                    .lock()
                    .map_err(|_| "audio mixer lock poisoned".to_owned())?;
                mixer.stop_owner(handle);
                Ok(Value::Nil)
            }
        }
    }

    fn arg_handle(&self, args: &[Value], index: usize) -> Result<u64, String> {
        args.get(index)
            .and_then(Value::as_handle)
            .ok_or_else(|| "expected object handle".to_owned())
    }

    fn arg_vec3(&self, args: &[Value], index: usize) -> Result<Vec3, String> {
        args.get(index)
            .and_then(Value::as_vec3)
            .map(Vec3::from_array)
            .ok_or_else(|| "expected Vec3".to_owned())
    }
}

/// Cloneable handle to the shared runtime state used by every language host.
#[derive(Clone)]
pub struct Runtime {
    state: Rc<RefCell<RuntimeState>>,
}

impl Runtime {
    pub fn new(world: World) -> Self {
        Self {
            state: Rc::new(RefCell::new(RuntimeState {
                world,
                time: 0.0,
                delta_time: 0.0,
                logs: Vec::new(),
                audio: Arc::new(Mutex::new(Mixer::default())),
            })),
        }
    }

    pub fn execute(&self, op: Op, args: &[Value]) -> Result<Value, String> {
        self.state.borrow_mut().execute(op, args)
    }

    pub fn with_state<R>(&self, f: impl FnOnce(&mut RuntimeState) -> R) -> R {
        f(&mut self.state.borrow_mut())
    }

    pub fn step(&self, dt: f32) {
        let mut state = self.state.borrow_mut();
        state.delta_time = dt;
        state.time += dt;
    }

    pub fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Option<Handle<WorldObject>> {
        match self.execute(
            Op::Raycast,
            &[
                Value::Vec3(origin.to_array()),
                Value::Vec3(direction.to_array()),
                Value::Num(f64::from(max_distance)),
            ],
        ) {
            Ok(Value::Handle(bits)) => Some(Handle::from_bits(bits)),
            _ => None,
        }
    }

    pub fn audio(&self) -> Arc<Mutex<Mixer>> {
        self.state.borrow().audio.clone()
    }

    /// Offline render of the current mixer state (for tests and capture).
    pub fn render_audio(&self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; frames * 2];
        if let Ok(mut mixer) = self.state.borrow().audio.lock() {
            mixer.mix_into(&mut out, 2);
        }
        out
    }

    pub fn logs(&self) -> Vec<String> {
        self.state.borrow().logs.clone()
    }

    pub fn take_logs(&self) -> Vec<String> {
        std::mem::take(&mut self.state.borrow_mut().logs)
    }
}
