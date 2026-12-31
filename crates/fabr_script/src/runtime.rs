//! Shared script runtime: the op table every language host executes against.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use fabr_audio::Mixer;
use fabr_core::Handle;
use fabr_math::{EulerRot, Quat, Vec3};
use fabr_scene::{
    AudioListener, AudioSource, BoxCollider, Camera, Light, MeshKind, MeshRenderer, MeshSource,
    Rigidbody, SphereCollider, SpriteRenderer, Transform,
};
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
    CreateGameObject = 20,
    CreatePrimitive = 21,
    SetActive = 22,
    GetActiveSelf = 23,
    GetActiveInHierarchy = 24,
    SetParent = 25,
    GetParent = 26,
    GetChildCount = 27,
    GetChild = 28,
    FindChild = 29,
    GetRoot = 30,
    GetLocalPosition = 31,
    SetLocalPosition = 32,
    GetLocalRotationEuler = 33,
    SetLocalRotationEuler = 34,
    GetForward = 35,
    GetRight = 36,
    GetUp = 37,
    TransformPoint = 38,
    InverseTransformPoint = 39,
    AddComponent = 40,
    RemoveComponent = 41,
    HasComponent = 42,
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
            20 => Op::CreateGameObject,
            21 => Op::CreatePrimitive,
            22 => Op::SetActive,
            23 => Op::GetActiveSelf,
            24 => Op::GetActiveInHierarchy,
            25 => Op::SetParent,
            26 => Op::GetParent,
            27 => Op::GetChildCount,
            28 => Op::GetChild,
            29 => Op::FindChild,
            30 => Op::GetRoot,
            31 => Op::GetLocalPosition,
            32 => Op::SetLocalPosition,
            33 => Op::GetLocalRotationEuler,
            34 => Op::SetLocalRotationEuler,
            35 => Op::GetForward,
            36 => Op::GetRight,
            37 => Op::GetUp,
            38 => Op::TransformPoint,
            39 => Op::InverseTransformPoint,
            40 => Op::AddComponent,
            41 => Op::RemoveComponent,
            42 => Op::HasComponent,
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
    pub destroyed: Vec<u64>,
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
                    .find(|(_, o)| o.name == name && self.world.hierarchy_active(o))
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
                let h = self.object(handle)?;
                let pos = self
                    .world
                    .world_position(h)
                    .ok_or_else(|| "object has no transform".to_owned())?;
                Ok(Value::Vec3(pos.to_array()))
            }
            Op::SetPosition => {
                let handle = self.arg_handle(args, 0)?;
                let v = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                if self.world.set_world_position(h, v) {
                    Ok(Value::Nil)
                } else {
                    Err("object has no transform".to_owned())
                }
            }
            Op::GetLocalPosition => {
                let handle = self.arg_handle(args, 0)?;
                let t = self.transform_mut(handle)?;
                Ok(Value::Vec3(t.position.to_array()))
            }
            Op::SetLocalPosition => {
                let handle = self.arg_handle(args, 0)?;
                let v = self.arg_vec3(args, 1)?;
                self.transform_mut(handle)?.position = v;
                Ok(Value::Nil)
            }
            Op::GetRotationEuler => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let rot = self
                    .world
                    .world_rotation(h)
                    .ok_or_else(|| "object has no transform".to_owned())?;
                let t = Transform {
                    rotation: rot,
                    ..Transform::default()
                };
                Ok(Value::Vec3(t.euler_degrees().to_array()))
            }
            Op::SetRotationEuler => {
                let handle = self.arg_handle(args, 0)?;
                let v = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                let mut t = Transform::default();
                t.set_euler_degrees(v);
                if self.world.set_world_rotation(h, t.rotation) {
                    Ok(Value::Nil)
                } else {
                    Err("object has no transform".to_owned())
                }
            }
            Op::GetLocalRotationEuler => {
                let handle = self.arg_handle(args, 0)?;
                let t = self.transform_mut(handle)?;
                Ok(Value::Vec3(t.euler_degrees().to_array()))
            }
            Op::SetLocalRotationEuler => {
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
                let h = self.object(handle)?;
                let rot = self
                    .world
                    .world_rotation(h)
                    .ok_or_else(|| "object has no transform".to_owned())?;
                let world = self
                    .world
                    .world_position(h)
                    .ok_or_else(|| "object has no transform".to_owned())?;
                self.world.set_world_position(h, world + rot * delta);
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
                for dead in self.world.subtree(h) {
                    self.destroyed.push(dead.bits());
                }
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
            Op::CreateGameObject => {
                let name = args.first().and_then(Value::as_str).unwrap_or("GameObject");
                let parent = self.opt_parent(args, 1)?;
                let handle = self.world.create_object(name, parent);
                Ok(Value::Handle(handle.bits()))
            }
            Op::CreatePrimitive => {
                let kind = args.first().and_then(Value::as_str).unwrap_or("Cube");
                let mesh_kind = match kind {
                    "Cube" => MeshKind::Cube,
                    "Sphere" => MeshKind::Sphere,
                    "Plane" => MeshKind::Plane,
                    other => return Err(format!("CreatePrimitive: unknown primitive {other}")),
                };
                let parent = self.opt_parent(args, 1)?;
                let handle = self.world.create_object(kind, parent);
                self.world.add_component(
                    handle,
                    MeshRenderer {
                        mesh: MeshSource::Primitive(mesh_kind),
                        material: Default::default(),
                    },
                );
                match mesh_kind {
                    MeshKind::Cube => {
                        self.world.add_component(handle, BoxCollider::default());
                    }
                    MeshKind::Sphere => {
                        self.world.add_component(handle, SphereCollider::default());
                    }
                    MeshKind::Plane => {}
                }
                Ok(Value::Handle(handle.bits()))
            }
            Op::SetActive => {
                let handle = self.arg_handle(args, 0)?;
                let active = self.arg_bool(args, 1, true)?;
                let h = self.object(handle)?;
                if let Some(obj) = self.world.object_mut(h) {
                    obj.active = active;
                }
                // keep the transform revision in step: activation changes visibility
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::GetActiveSelf => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let active = self.world.object(h).map(|o| o.active).unwrap_or(false);
                Ok(Value::Bool(active))
            }
            Op::GetActiveInHierarchy => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let active = self
                    .world
                    .object(h)
                    .is_some_and(|o| self.world.hierarchy_active(o));
                Ok(Value::Bool(active))
            }
            Op::SetParent => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let parent = match args.get(1) {
                    Some(Value::Nil) | None => None,
                    Some(other) => Some(
                        self.object(
                            other
                                .as_handle()
                                .ok_or_else(|| "SetParent: expected parent handle".to_owned())?,
                        )?,
                    ),
                };
                let stays = self.arg_bool(args, 2, true)?;
                if !self.world.set_parent(h, parent, stays) {
                    return Err("SetParent: invalid parent".to_owned());
                }
                Ok(Value::Nil)
            }
            Op::GetParent => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let parent = self.world.object(h).and_then(|o| o.parent);
                Ok(parent
                    .map(|p| Value::Handle(p.bits()))
                    .unwrap_or(Value::Nil))
            }
            Op::GetChildCount => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                Ok(Value::Num(self.world.child_count(h) as f64))
            }
            Op::GetChild => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let index = args.get(1).and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as usize;
                Ok(self
                    .world
                    .child_at(h, index)
                    .map(|c| Value::Handle(c.bits()))
                    .unwrap_or(Value::Nil))
            }
            Op::FindChild => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let name = args
                    .get(1)
                    .and_then(Value::as_str)
                    .ok_or_else(|| "FindChild: expected name".to_owned())?;
                Ok(self
                    .world
                    .find_child(h, name)
                    .map(|c| Value::Handle(c.bits()))
                    .unwrap_or(Value::Nil))
            }
            Op::GetRoot => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                Ok(Value::Handle(self.world.root(h).bits()))
            }
            Op::GetForward => self.direction_op(args, Vec3::Z),
            Op::GetRight => self.direction_op(args, Vec3::X),
            Op::GetUp => self.direction_op(args, Vec3::Y),
            Op::TransformPoint => {
                let handle = self.arg_handle(args, 0)?;
                let point = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                let m = self.world.world_matrix(h);
                Ok(Value::Vec3(m.transform_point3(point).to_array()))
            }
            Op::InverseTransformPoint => {
                let handle = self.arg_handle(args, 0)?;
                let point = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                let m = self.world.world_matrix(h).inverse();
                Ok(Value::Vec3(m.transform_point3(point).to_array()))
            }
            Op::AddComponent => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let kind = self.arg_str(args, 1)?;
                let added = self.add_component(h, &kind)?;
                Ok(Value::Bool(added))
            }
            Op::RemoveComponent => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let kind = self.arg_str(args, 1)?;
                let removed = self.remove_component(h, &kind)?;
                Ok(Value::Bool(removed))
            }
            Op::HasComponent => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let kind = self.arg_str(args, 1)?;
                Ok(Value::Bool(self.has_component(h, &kind)?))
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

    fn direction_op(&self, args: &[Value], local: Vec3) -> Result<Value, String> {
        let handle = self.arg_handle(args, 0)?;
        let h = self.object(handle)?;
        let rot = self
            .world
            .world_rotation(h)
            .ok_or_else(|| "object has no transform".to_owned())?;
        Ok(Value::Vec3((rot * local).to_array()))
    }

    fn opt_parent(
        &self,
        args: &[Value],
        index: usize,
    ) -> Result<Option<Handle<WorldObject>>, String> {
        match args.get(index) {
            Some(Value::Nil) | None => Ok(None),
            Some(other) => {
                let handle = other
                    .as_handle()
                    .ok_or_else(|| "expected parent handle".to_owned())?;
                Ok(Some(self.object(handle)?))
            }
        }
    }

    fn arg_bool(&self, args: &[Value], index: usize, default: bool) -> Result<bool, String> {
        match args.get(index) {
            None | Some(Value::Nil) => Ok(default),
            Some(Value::Bool(b)) => Ok(*b),
            Some(other) => other
                .as_f64()
                .map(|n| n != 0.0)
                .ok_or_else(|| "expected bool".to_owned()),
        }
    }

    fn arg_str(&self, args: &[Value], index: usize) -> Result<String, String> {
        args.get(index)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| "expected string".to_owned())
    }

    fn add_component(&mut self, handle: Handle<WorldObject>, kind: &str) -> Result<bool, String> {
        Ok(match kind {
            "MeshRenderer" => self.world.add_component(handle, MeshRenderer::default()),
            "Camera" => self.world.add_component(handle, Camera::default()),
            "Light" => self.world.add_component(handle, Light::default()),
            "Rigidbody" => self.world.add_component(handle, Rigidbody::default()),
            "BoxCollider" => self.world.add_component(handle, BoxCollider::default()),
            "SphereCollider" => self.world.add_component(handle, SphereCollider::default()),
            "AudioSource" => self.world.add_component(handle, AudioSource::default()),
            "AudioListener" => self.world.add_component(handle, AudioListener),
            "SpriteRenderer" => self.world.add_component(handle, SpriteRenderer::default()),
            "Transform" | "Script" => false,
            other => return Err(format!("unknown component {other}")),
        })
    }

    fn remove_component(
        &mut self,
        handle: Handle<WorldObject>,
        kind: &str,
    ) -> Result<bool, String> {
        Ok(match kind {
            "MeshRenderer" => self
                .world
                .remove_component::<MeshRenderer>(handle)
                .is_some(),
            "Camera" => self.world.remove_component::<Camera>(handle).is_some(),
            "Light" => self.world.remove_component::<Light>(handle).is_some(),
            "Rigidbody" => self.world.remove_component::<Rigidbody>(handle).is_some(),
            "BoxCollider" => self.world.remove_component::<BoxCollider>(handle).is_some(),
            "SphereCollider" => self
                .world
                .remove_component::<SphereCollider>(handle)
                .is_some(),
            "AudioSource" => self.world.remove_component::<AudioSource>(handle).is_some(),
            "AudioListener" => self
                .world
                .remove_component::<AudioListener>(handle)
                .is_some(),
            "SpriteRenderer" => self
                .world
                .remove_component::<SpriteRenderer>(handle)
                .is_some(),
            "Transform" => false,
            other => return Err(format!("unknown component {other}")),
        })
    }

    fn has_component(&self, handle: Handle<WorldObject>, kind: &str) -> Result<bool, String> {
        Ok(match kind {
            "Transform" => self.world.has::<Transform>(handle),
            "MeshRenderer" => self.world.has::<MeshRenderer>(handle),
            "Camera" => self.world.has::<Camera>(handle),
            "Light" => self.world.has::<Light>(handle),
            "Rigidbody" => self.world.has::<Rigidbody>(handle),
            "BoxCollider" => self.world.has::<BoxCollider>(handle),
            "SphereCollider" => self.world.has::<SphereCollider>(handle),
            "AudioSource" => self.world.has::<AudioSource>(handle),
            "AudioListener" => self.world.has::<AudioListener>(handle),
            "SpriteRenderer" => self.world.has::<SpriteRenderer>(handle),
            "Script" => false,
            other => return Err(format!("unknown component {other}")),
        })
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
                destroyed: Vec::new(),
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

    /// Handles destroyed since the last call (the object and its descendants).
    pub fn take_destroyed(&self) -> Vec<u64> {
        std::mem::take(&mut self.state.borrow_mut().destroyed)
    }

    pub fn take_logs(&self) -> Vec<String> {
        std::mem::take(&mut self.state.borrow_mut().logs)
    }
}
