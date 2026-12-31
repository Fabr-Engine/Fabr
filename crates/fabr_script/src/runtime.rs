//! Shared script runtime: the op table every language host executes against.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use fabr_audio::Mixer;
use fabr_core::Handle;
use fabr_math::{EulerRot, Quat, Vec3};
use fabr_scene::{
    AudioListener, AudioSource, BoxCollider, Camera, Light, MeshKind, MeshRenderer, MeshSource,
    Rigidbody, ScriptComponent, ShaderKind, SphereCollider, SpriteRenderer, Transform,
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
    GetFixedDeltaTime = 43,
    GetFixedTime = 44,
    GetUnscaledDeltaTime = 45,
    GetUnscaledTime = 46,
    SetTimeScale = 47,
    GetTimeScale = 48,
    GetFrameCount = 49,
    GetRealtimeSinceStartup = 50,
    GetKey = 51,
    GetKeyDown = 52,
    GetKeyUp = 53,
    GetAxis = 54,
    GetAxisRaw = 55,
    AnyKey = 56,
    AnyKeyDown = 57,
    InstantiatePrefab = 58,
    SetMesh = 59,
    GetMesh = 60,
    SetMaterialColor = 61,
    GetMaterialColor = 62,
    SetMaterialMetallic = 63,
    SetMaterialRoughness = 64,
    SetMaterialTexture = 65,
    GetMaterialTexture = 66,
    SetMaterialShader = 67,
    GetMaterialShader = 68,
    SetSpriteTexture = 69,
    SetSpriteColor = 70,
    SetSpriteSize = 71,
    GetMaterialMetallic = 72,
    GetMaterialRoughness = 73,
    SetMaximumDeltaTime = 74,
    GetMaximumDeltaTime = 75,
    SetVelocity = 76,
    GetVelocity = 77,
    AddForce = 78,
    FindCamera = 79,
    SetCameraFieldOfView = 80,
    GetCameraFieldOfView = 81,
    SetCameraOrthographic = 82,
    GetCameraOrthographic = 83,
    SetLightColor = 84,
    GetLightColor = 85,
    SetLightIntensity = 86,
    GetLightIntensity = 87,
    GetMouseButton = 88,
    GetMouseButtonDown = 89,
    GetMouseButtonUp = 90,
    GetMousePosition = 91,
    GetLastHitPoint = 92,
    GetLastHitNormal = 93,
    GetLastHitDistance = 94,
    RaycastAllCount = 95,
    RaycastAllGet = 96,
    OverlapSphereCount = 97,
    OverlapSphereGet = 98,
    SetLayer = 99,
    GetLayer = 100,
    GetQueryHitPoint = 101,
    GetQueryHitNormal = 102,
    GetQueryHitDistance = 103,
    SetScript = 104,
    LoadScene = 105,
    DontDestroyOnLoad = 106,
    GetLossyScale = 107,
    TransformDirection = 108,
    InverseTransformDirection = 109,
    IsChildOf = 110,
    DetachChildren = 111,
    SetGravity = 112,
    GetGravity = 113,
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
            43 => Op::GetFixedDeltaTime,
            44 => Op::GetFixedTime,
            45 => Op::GetUnscaledDeltaTime,
            46 => Op::GetUnscaledTime,
            47 => Op::SetTimeScale,
            48 => Op::GetTimeScale,
            49 => Op::GetFrameCount,
            50 => Op::GetRealtimeSinceStartup,
            51 => Op::GetKey,
            52 => Op::GetKeyDown,
            53 => Op::GetKeyUp,
            54 => Op::GetAxis,
            55 => Op::GetAxisRaw,
            56 => Op::AnyKey,
            57 => Op::AnyKeyDown,
            58 => Op::InstantiatePrefab,
            59 => Op::SetMesh,
            60 => Op::GetMesh,
            61 => Op::SetMaterialColor,
            62 => Op::GetMaterialColor,
            63 => Op::SetMaterialMetallic,
            64 => Op::SetMaterialRoughness,
            65 => Op::SetMaterialTexture,
            66 => Op::GetMaterialTexture,
            67 => Op::SetMaterialShader,
            68 => Op::GetMaterialShader,
            69 => Op::SetSpriteTexture,
            70 => Op::SetSpriteColor,
            71 => Op::SetSpriteSize,
            72 => Op::GetMaterialMetallic,
            73 => Op::GetMaterialRoughness,
            74 => Op::SetMaximumDeltaTime,
            75 => Op::GetMaximumDeltaTime,
            76 => Op::SetVelocity,
            77 => Op::GetVelocity,
            78 => Op::AddForce,
            79 => Op::FindCamera,
            80 => Op::SetCameraFieldOfView,
            81 => Op::GetCameraFieldOfView,
            82 => Op::SetCameraOrthographic,
            83 => Op::GetCameraOrthographic,
            84 => Op::SetLightColor,
            85 => Op::GetLightColor,
            86 => Op::SetLightIntensity,
            87 => Op::GetLightIntensity,
            88 => Op::GetMouseButton,
            89 => Op::GetMouseButtonDown,
            90 => Op::GetMouseButtonUp,
            91 => Op::GetMousePosition,
            92 => Op::GetLastHitPoint,
            93 => Op::GetLastHitNormal,
            94 => Op::GetLastHitDistance,
            95 => Op::RaycastAllCount,
            96 => Op::RaycastAllGet,
            97 => Op::OverlapSphereCount,
            98 => Op::OverlapSphereGet,
            99 => Op::SetLayer,
            100 => Op::GetLayer,
            101 => Op::GetQueryHitPoint,
            102 => Op::GetQueryHitNormal,
            103 => Op::GetQueryHitDistance,
            104 => Op::SetScript,
            105 => Op::LoadScene,
            106 => Op::DontDestroyOnLoad,
            107 => Op::GetLossyScale,
            108 => Op::TransformDirection,
            109 => Op::InverseTransformDirection,
            110 => Op::IsChildOf,
            111 => Op::DetachChildren,
            112 => Op::SetGravity,
            113 => Op::GetGravity,
            _ => return None,
        })
    }
}

/// Keyboard state sampled by the runtime, in Unity `KeyCode` numbering.
#[derive(Clone, Debug, Default)]
pub struct InputState {
    held: HashSet<u32>,
    down: HashSet<u32>,
    up: HashSet<u32>,
    mouse_buttons: [bool; 3],
    mouse_down: [bool; 3],
    mouse_up: [bool; 3],
    mouse_pos: [f32; 2],
    mouse_delta: [f32; 2],
    mouse_known: bool,
    axis_smooth: [f32; 2],
}

impl InputState {
    /// Marks a key as pressed this frame (ignored if already held).
    pub fn press(&mut self, key: u32) {
        if self.held.insert(key) {
            self.down.insert(key);
        }
    }

    /// Marks a key as released this frame (ignored if not held).
    pub fn release(&mut self, key: u32) {
        if self.held.remove(&key) {
            self.up.insert(key);
        }
    }

    /// Clears the one-frame `down` / `up` sets and mouse deltas after the scripts ran.
    pub fn end_frame(&mut self) {
        self.down.clear();
        self.up.clear();
        self.mouse_down = [false; 3];
        self.mouse_up = [false; 3];
        self.mouse_delta = [0.0; 2];
    }

    pub fn mouse_press(&mut self, button: usize) {
        if button < 3 && !self.mouse_buttons[button] {
            self.mouse_buttons[button] = true;
            self.mouse_down[button] = true;
        }
    }

    pub fn mouse_release(&mut self, button: usize) {
        if button < 3 && self.mouse_buttons[button] {
            self.mouse_buttons[button] = false;
            self.mouse_up[button] = true;
        }
    }

    pub fn set_mouse_position(&mut self, x: f32, y: f32) {
        if self.mouse_known {
            self.mouse_delta[0] += x - self.mouse_pos[0];
            self.mouse_delta[1] += y - self.mouse_pos[1];
        }
        self.mouse_pos = [x, y];
        self.mouse_known = true;
    }

    pub fn mouse_button(&self, button: usize) -> bool {
        button < 3 && self.mouse_buttons[button]
    }

    pub fn mouse_button_down(&self, button: usize) -> bool {
        button < 3 && self.mouse_down[button]
    }

    pub fn mouse_button_up(&self, button: usize) -> bool {
        button < 3 && self.mouse_up[button]
    }

    pub fn mouse_position(&self) -> [f32; 2] {
        self.mouse_pos
    }

    /// Smooths the built-in key axes toward their raw value (`dt` seconds, rate 10/s).
    pub fn smooth_axes(&mut self, dt: f32) {
        let raw = [
            self.raw_axis("Horizontal").unwrap_or(0.0),
            self.raw_axis("Vertical").unwrap_or(0.0),
        ];
        for (smooth, target) in self.axis_smooth.iter_mut().zip(raw) {
            let step = dt * 10.0;
            let delta = target - *smooth;
            if delta.abs() <= step {
                *smooth = target;
            } else {
                *smooth += delta.signum() * step;
            }
        }
    }

    fn raw_axis(&self, name: &str) -> Option<f32> {
        let key = |k: u32| f32::from(self.key(k));
        match name {
            "Horizontal" => Some(key(100) + key(275) - key(97) - key(276)),
            "Vertical" => Some(key(119) + key(273) - key(115) - key(274)),
            "Mouse X" => Some(self.mouse_delta[0]),
            "Mouse Y" => Some(self.mouse_delta[1]),
            _ => None,
        }
    }

    /// Unity `Input.GetAxis`: smoothed for the key axes, raw for mouse deltas.
    pub fn axis(&self, name: &str) -> Option<f32> {
        match name {
            "Horizontal" => Some(self.axis_smooth[0]),
            "Vertical" => Some(self.axis_smooth[1]),
            _ => self.raw_axis(name),
        }
    }

    /// Unity `Input.GetAxisRaw`: unsmoothed.
    pub fn axis_raw(&self, name: &str) -> Option<f32> {
        self.raw_axis(name)
    }

    pub fn key(&self, key: u32) -> bool {
        self.held.contains(&key)
    }

    pub fn key_down(&self, key: u32) -> bool {
        self.down.contains(&key)
    }

    pub fn key_up(&self, key: u32) -> bool {
        self.up.contains(&key)
    }

    pub fn any_key(&self) -> bool {
        !self.held.is_empty()
    }

    pub fn any_key_down(&self) -> bool {
        !self.down.is_empty()
    }

    pub fn clear(&mut self) {
        self.held.clear();
        self.down.clear();
        self.up.clear();
        self.mouse_buttons = [false; 3];
        self.mouse_down = [false; 3];
        self.mouse_up = [false; 3];
        self.mouse_delta = [0.0; 2];
        self.axis_smooth = [0.0; 2];
    }
}

pub struct RuntimeState {
    pub world: World,
    pub time: f32,
    pub delta_time: f32,
    pub unscaled_time: f32,
    pub unscaled_delta_time: f32,
    pub time_scale: f32,
    pub fixed_delta_time: f32,
    pub fixed_time: f32,
    pub maximum_delta_time: f32,
    pub frame_count: u64,
    pub started: Instant,
    pub input: InputState,
    pub gravity: Vec3,
    pub last_hit: Option<fabr_physics::RaycastHit>,
    pub query_hits: Vec<fabr_physics::RaycastHit>,
    pub overlap_hits: Vec<Handle<WorldObject>>,
    pub logs: Vec<String>,
    pub audio: Arc<Mutex<Mixer>>,
    pub destroyed: Vec<u64>,
    camera_cache: (u64, Option<Handle<WorldObject>>),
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
                let mask = self.arg_mask(args, 3);
                let hit = fabr_physics::PhysicsWorld::raycast_all(
                    &self.world,
                    Vec3::from_array(origin),
                    Vec3::from_array(direction),
                    max_distance,
                    mask,
                )
                .into_iter()
                .next();
                self.last_hit = hit;
                Ok(match hit {
                    Some(hit) => Value::Handle(hit.object.bits()),
                    None => Value::Nil,
                })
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
            Op::GetFixedDeltaTime => Ok(Value::Num(f64::from(self.fixed_delta_time))),
            Op::GetFixedTime => Ok(Value::Num(f64::from(self.fixed_time))),
            Op::GetUnscaledDeltaTime => Ok(Value::Num(f64::from(self.unscaled_delta_time))),
            Op::GetUnscaledTime => Ok(Value::Num(f64::from(self.unscaled_time))),
            Op::SetTimeScale => {
                let scale = args.first().and_then(Value::as_f64).unwrap_or(1.0) as f32;
                if !scale.is_finite() || scale < 0.0 {
                    return Err("SetTimeScale: expected a non-negative number".to_owned());
                }
                self.time_scale = scale;
                Ok(Value::Nil)
            }
            Op::GetTimeScale => Ok(Value::Num(f64::from(self.time_scale))),
            Op::GetFrameCount => Ok(Value::Num(self.frame_count as f64)),
            Op::GetRealtimeSinceStartup => Ok(Value::Num(self.started.elapsed().as_secs_f64())),
            Op::GetKey => {
                let key = self.arg_key(args, 0)?;
                Ok(Value::Bool(self.input.key(key)))
            }
            Op::GetKeyDown => {
                let key = self.arg_key(args, 0)?;
                Ok(Value::Bool(self.input.key_down(key)))
            }
            Op::GetKeyUp => {
                let key = self.arg_key(args, 0)?;
                Ok(Value::Bool(self.input.key_up(key)))
            }
            Op::GetAxis => {
                let name = self.arg_str(args, 0)?;
                let value = self
                    .input
                    .axis(&name)
                    .ok_or_else(|| format!("GetAxis: unknown axis {name}"))?;
                Ok(Value::Num(f64::from(value)))
            }
            Op::GetAxisRaw => {
                let name = self.arg_str(args, 0)?;
                let value = self
                    .input
                    .axis_raw(&name)
                    .ok_or_else(|| format!("GetAxisRaw: unknown axis {name}"))?;
                Ok(Value::Num(f64::from(value)))
            }
            Op::GetLossyScale => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let scale = self
                    .world
                    .world_scale(h)
                    .ok_or_else(|| "GetLossyScale: object has no transform".to_owned())?;
                Ok(Value::Vec3(scale.to_array()))
            }
            Op::TransformDirection => {
                let handle = self.arg_handle(args, 0)?;
                let v = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                let rot = self
                    .world
                    .world_rotation(h)
                    .ok_or_else(|| "TransformDirection: object has no transform".to_owned())?;
                Ok(Value::Vec3((rot * v).to_array()))
            }
            Op::InverseTransformDirection => {
                let handle = self.arg_handle(args, 0)?;
                let v = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                let rot = self.world.world_rotation(h).ok_or_else(|| {
                    "InverseTransformDirection: object has no transform".to_owned()
                })?;
                Ok(Value::Vec3((rot.inverse() * v).to_array()))
            }
            Op::IsChildOf => {
                let handle = self.arg_handle(args, 0)?;
                let parent = self.arg_handle(args, 1)?;
                let h = self.object(handle)?;
                let p = self.object(parent)?;
                Ok(Value::Bool(h == p || self.world.is_descendant_of(h, p)))
            }
            Op::DetachChildren => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let children = self.world.children(h).to_vec();
                for child in children {
                    self.world.set_parent(child, None, true);
                }
                Ok(Value::Nil)
            }
            Op::SetGravity => {
                let v = self.arg_vec3(args, 0)?;
                self.gravity = v;
                Ok(Value::Nil)
            }
            Op::GetGravity => Ok(Value::Vec3(self.gravity.to_array())),
            Op::LoadScene => {
                let path = self.arg_str(args, 0)?;
                let additive = self.arg_bool(args, 1, false)?;
                let scene = fabr_scene::Scene::load(Path::new(&path))?;
                if !additive {
                    let roots: Vec<Handle<WorldObject>> = self
                        .world
                        .objects()
                        .filter(|(_, o)| o.parent.is_none() && !o.dont_destroy)
                        .map(|(h, _)| h)
                        .collect();
                    let mut removed = Vec::new();
                    for root in roots {
                        for h in self.world.subtree(root) {
                            self.destroyed.push(h.bits());
                            removed.push(h);
                        }
                    }
                    for h in removed {
                        self.world.destroy(h);
                    }
                }
                self.world.append_scene(&scene);
                Ok(Value::Bool(true))
            }
            Op::DontDestroyOnLoad => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                self.world.set_dont_destroy(h, true);
                Ok(Value::Nil)
            }
            Op::SetScript => {
                let handle = self.arg_handle(args, 0)?;
                let path = self.arg_str(args, 1)?;
                let h = self.object(handle)?;
                if let Some(script) = self.world.get_mut::<ScriptComponent>(h) {
                    script.script = path;
                    self.world.note_hierarchy_change();
                } else if self
                    .world
                    .add_component(h, ScriptComponent { script: path })
                {
                    self.world.note_hierarchy_change();
                } else {
                    return Err("SetScript: could not attach script".to_owned());
                }
                Ok(Value::Bool(true))
            }
            Op::GetQueryHitPoint => {
                let index = args.first().and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as usize;
                let hit = self
                    .query_hits
                    .get(index)
                    .ok_or_else(|| format!("GetQueryHitPoint: no hit at {index}"))?;
                Ok(Value::Vec3(hit.point.to_array()))
            }
            Op::GetQueryHitNormal => {
                let index = args.first().and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as usize;
                let hit = self
                    .query_hits
                    .get(index)
                    .ok_or_else(|| format!("GetQueryHitNormal: no hit at {index}"))?;
                Ok(Value::Vec3(hit.normal.to_array()))
            }
            Op::GetQueryHitDistance => {
                let index = args.first().and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as usize;
                let hit = self
                    .query_hits
                    .get(index)
                    .ok_or_else(|| format!("GetQueryHitDistance: no hit at {index}"))?;
                Ok(Value::Num(f64::from(hit.distance)))
            }
            Op::GetLastHitPoint => {
                let hit = self
                    .last_hit
                    .ok_or_else(|| "GetLastHitPoint: no raycast hit".to_owned())?;
                Ok(Value::Vec3(hit.point.to_array()))
            }
            Op::GetLastHitNormal => {
                let hit = self
                    .last_hit
                    .ok_or_else(|| "GetLastHitNormal: no raycast hit".to_owned())?;
                Ok(Value::Vec3(hit.normal.to_array()))
            }
            Op::GetLastHitDistance => {
                let hit = self
                    .last_hit
                    .ok_or_else(|| "GetLastHitDistance: no raycast hit".to_owned())?;
                Ok(Value::Num(f64::from(hit.distance)))
            }
            Op::RaycastAllCount => {
                let origin = args
                    .first()
                    .and_then(Value::as_vec3)
                    .ok_or_else(|| "RaycastAll: expected origin".to_owned())?;
                let direction = args
                    .get(1)
                    .and_then(Value::as_vec3)
                    .ok_or_else(|| "RaycastAll: expected direction".to_owned())?;
                let max_distance = args.get(2).and_then(Value::as_f64).unwrap_or(1000.0) as f32;
                let mask = self.arg_mask(args, 3);
                self.query_hits = fabr_physics::PhysicsWorld::raycast_all(
                    &self.world,
                    Vec3::from_array(origin),
                    Vec3::from_array(direction),
                    max_distance,
                    mask,
                );
                Ok(Value::Num(self.query_hits.len() as f64))
            }
            Op::RaycastAllGet => {
                let index = args.first().and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as usize;
                Ok(self
                    .query_hits
                    .get(index)
                    .map(|h| Value::Handle(h.object.bits()))
                    .unwrap_or(Value::Nil))
            }
            Op::OverlapSphereCount => {
                let center = args
                    .first()
                    .and_then(Value::as_vec3)
                    .ok_or_else(|| "OverlapSphere: expected center".to_owned())?;
                let radius = args.get(1).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let mask = self.arg_mask(args, 2);
                self.overlap_hits = fabr_physics::PhysicsWorld::overlap_sphere(
                    &self.world,
                    Vec3::from_array(center),
                    radius,
                    mask,
                );
                Ok(Value::Num(self.overlap_hits.len() as f64))
            }
            Op::OverlapSphereGet => {
                let index = args.first().and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as usize;
                Ok(self
                    .overlap_hits
                    .get(index)
                    .map(|h| Value::Handle(h.bits()))
                    .unwrap_or(Value::Nil))
            }
            Op::SetLayer => {
                let handle = self.arg_handle(args, 0)?;
                let layer = args.get(1).and_then(Value::as_f64).unwrap_or(0.0);
                if !(0.0..=31.0).contains(&layer) {
                    return Err("SetLayer: expected a layer 0..31".to_owned());
                }
                let h = self.object(handle)?;
                self.world.set_layer(h, layer as u32);
                Ok(Value::Nil)
            }
            Op::GetLayer => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                Ok(Value::Num(f64::from(self.world.layer(h).unwrap_or(0))))
            }
            Op::GetMouseButton => {
                let button = self.arg_button(args, 0)?;
                Ok(Value::Bool(self.input.mouse_button(button)))
            }
            Op::GetMouseButtonDown => {
                let button = self.arg_button(args, 0)?;
                Ok(Value::Bool(self.input.mouse_button_down(button)))
            }
            Op::GetMouseButtonUp => {
                let button = self.arg_button(args, 0)?;
                Ok(Value::Bool(self.input.mouse_button_up(button)))
            }
            Op::GetMousePosition => {
                let pos = self.input.mouse_position();
                Ok(Value::Vec3([pos[0], pos[1], 0.0]))
            }
            Op::AnyKey => Ok(Value::Bool(self.input.any_key())),
            Op::AnyKeyDown => Ok(Value::Bool(self.input.any_key_down())),
            Op::InstantiatePrefab => {
                let path = self.arg_str(args, 0)?;
                let position = match args.get(1) {
                    Some(Value::Vec3(v)) => Some(Vec3::from_array(*v)),
                    _ => None,
                };
                let rotation = match args.get(2) {
                    Some(Value::Vec3(v)) => {
                        let mut t = Transform::default();
                        t.set_euler_degrees(Vec3::from_array(*v));
                        Some(t.rotation)
                    }
                    _ => None,
                };
                let prefab = fabr_scene::Prefab::load(Path::new(&path))?;
                Ok(self
                    .world
                    .instantiate_prefab(&prefab, position, rotation, None)
                    .map(|h| Value::Handle(h.bits()))
                    .unwrap_or(Value::Nil))
            }
            Op::SetMesh => {
                let handle = self.arg_handle(args, 0)?;
                let spec = self.arg_str(args, 1)?;
                let mesh = match spec.as_str() {
                    "Cube" => MeshSource::Primitive(MeshKind::Cube),
                    "Sphere" => MeshSource::Primitive(MeshKind::Sphere),
                    "Plane" => MeshSource::Primitive(MeshKind::Plane),
                    path if !path.trim().is_empty() => MeshSource::Asset(path.to_owned()),
                    _ => return Err("SetMesh: empty mesh".to_owned()),
                };
                let h = self.object(handle)?;
                let Some(renderer) = self.world.get_mut::<MeshRenderer>(h) else {
                    return Err("SetMesh: object has no MeshRenderer".to_owned());
                };
                renderer.mesh = mesh;
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::GetMesh => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let renderer = self
                    .world
                    .get::<MeshRenderer>(h)
                    .ok_or_else(|| "GetMesh: object has no MeshRenderer".to_owned())?;
                Ok(Value::Str(renderer.mesh.label()))
            }
            Op::SetMaterialColor => {
                let handle = self.arg_handle(args, 0)?;
                let rgb = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                let Some(renderer) = self.world.get_mut::<MeshRenderer>(h) else {
                    return Err("SetMaterialColor: object has no MeshRenderer".to_owned());
                };
                renderer.material.base_color =
                    [rgb.x.max(0.0), rgb.y.max(0.0), rgb.z.max(0.0), 1.0];
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::GetMaterialColor => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let renderer = self
                    .world
                    .get::<MeshRenderer>(h)
                    .ok_or_else(|| "GetMaterialColor: object has no MeshRenderer".to_owned())?;
                let c = renderer.material.base_color;
                Ok(Value::Vec3([c[0], c[1], c[2]]))
            }
            Op::SetMaterialMetallic => {
                let handle = self.arg_handle(args, 0)?;
                let value = args.get(1).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let h = self.object(handle)?;
                let Some(renderer) = self.world.get_mut::<MeshRenderer>(h) else {
                    return Err("SetMaterialMetallic: object has no MeshRenderer".to_owned());
                };
                renderer.material.metallic = value.clamp(0.0, 1.0);
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::SetMaterialRoughness => {
                let handle = self.arg_handle(args, 0)?;
                let value = args.get(1).and_then(Value::as_f64).unwrap_or(0.5) as f32;
                let h = self.object(handle)?;
                let Some(renderer) = self.world.get_mut::<MeshRenderer>(h) else {
                    return Err("SetMaterialRoughness: object has no MeshRenderer".to_owned());
                };
                renderer.material.roughness = value.clamp(0.0, 1.0);
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::SetMaterialTexture => {
                let handle = self.arg_handle(args, 0)?;
                let path = match args.get(1) {
                    Some(Value::Nil) | None => None,
                    Some(Value::Str(s)) if s.trim().is_empty() => None,
                    Some(Value::Str(s)) => Some(s.clone()),
                    Some(_) => {
                        return Err("SetMaterialTexture: expected a path string or nil".to_owned());
                    }
                };
                let h = self.object(handle)?;
                let Some(renderer) = self.world.get_mut::<MeshRenderer>(h) else {
                    return Err("SetMaterialTexture: object has no MeshRenderer".to_owned());
                };
                renderer.material.texture = path;
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::GetMaterialTexture => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let renderer = self
                    .world
                    .get::<MeshRenderer>(h)
                    .ok_or_else(|| "GetMaterialTexture: object has no MeshRenderer".to_owned())?;
                Ok(Value::Str(
                    renderer.material.texture.clone().unwrap_or_default(),
                ))
            }
            Op::SetMaterialShader => {
                let handle = self.arg_handle(args, 0)?;
                let name = self.arg_str(args, 1)?;
                let shader = match name.as_str() {
                    "Pbr" => ShaderKind::Pbr,
                    "Unlit" => ShaderKind::Unlit,
                    "Sprite" => ShaderKind::Sprite,
                    other => return Err(format!("SetMaterialShader: unknown shader {other}")),
                };
                let h = self.object(handle)?;
                let Some(renderer) = self.world.get_mut::<MeshRenderer>(h) else {
                    return Err("SetMaterialShader: object has no MeshRenderer".to_owned());
                };
                renderer.material.shader = shader;
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::GetMaterialShader => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let renderer = self
                    .world
                    .get::<MeshRenderer>(h)
                    .ok_or_else(|| "GetMaterialShader: object has no MeshRenderer".to_owned())?;
                let name = match renderer.material.shader {
                    ShaderKind::Pbr => "Pbr",
                    ShaderKind::Unlit => "Unlit",
                    ShaderKind::Sprite => "Sprite",
                };
                Ok(Value::Str(name.to_owned()))
            }
            Op::SetMaximumDeltaTime => {
                let value = args.first().and_then(Value::as_f64).unwrap_or(0.3333) as f32;
                if !value.is_finite() || value <= 0.0 {
                    return Err("SetMaximumDeltaTime: expected a positive number".to_owned());
                }
                self.maximum_delta_time = value;
                Ok(Value::Nil)
            }
            Op::GetMaximumDeltaTime => Ok(Value::Num(f64::from(self.maximum_delta_time))),
            Op::SetVelocity => {
                let handle = self.arg_handle(args, 0)?;
                let v = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                let Some(body) = self.world.get_mut::<Rigidbody>(h) else {
                    return Err("SetVelocity: object has no Rigidbody".to_owned());
                };
                body.velocity = v;
                Ok(Value::Nil)
            }
            Op::GetVelocity => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let body = self
                    .world
                    .get::<Rigidbody>(h)
                    .ok_or_else(|| "GetVelocity: object has no Rigidbody".to_owned())?;
                Ok(Value::Vec3(body.velocity.to_array()))
            }
            Op::AddForce => {
                let handle = self.arg_handle(args, 0)?;
                let force = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                let dt = self.fixed_delta_time;
                let Some(body) = self.world.get_mut::<Rigidbody>(h) else {
                    return Err("AddForce: object has no Rigidbody".to_owned());
                };
                if body.is_kinematic {
                    return Ok(Value::Nil);
                }
                let mass = if body.mass > 0.0 { body.mass } else { 1.0 };
                body.velocity += force * (dt / mass);
                Ok(Value::Nil)
            }
            Op::FindCamera => {
                let revision = self.world.revision();
                if self.camera_cache.0 != revision {
                    let found = self
                        .world
                        .objects()
                        .find(|(h, o)| {
                            self.world.hierarchy_active(o) && self.world.has::<Camera>(*h)
                        })
                        .map(|(h, _)| h);
                    self.camera_cache = (revision, found);
                }
                Ok(self
                    .camera_cache
                    .1
                    .filter(|h| self.world.object(*h).is_some())
                    .map(|h| Value::Handle(h.bits()))
                    .unwrap_or(Value::Nil))
            }
            Op::SetCameraFieldOfView => {
                let handle = self.arg_handle(args, 0)?;
                let fov = args.get(1).and_then(Value::as_f64).unwrap_or(60.0) as f32;
                if !fov.is_finite() || !(1.0..=179.0).contains(&fov) {
                    return Err("SetCameraFieldOfView: expected 1..179 degrees".to_owned());
                }
                let h = self.object(handle)?;
                let Some(camera) = self.world.get_mut::<Camera>(h) else {
                    return Err("SetCameraFieldOfView: object has no Camera".to_owned());
                };
                camera.field_of_view = fov;
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::GetCameraFieldOfView => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let camera = self
                    .world
                    .get::<Camera>(h)
                    .ok_or_else(|| "GetCameraFieldOfView: object has no Camera".to_owned())?;
                Ok(Value::Num(f64::from(camera.field_of_view)))
            }
            Op::SetCameraOrthographic => {
                let handle = self.arg_handle(args, 0)?;
                let ortho = self.arg_bool(args, 1, false)?;
                let h = self.object(handle)?;
                let Some(camera) = self.world.get_mut::<Camera>(h) else {
                    return Err("SetCameraOrthographic: object has no Camera".to_owned());
                };
                camera.orthographic = ortho;
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::GetCameraOrthographic => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let camera = self
                    .world
                    .get::<Camera>(h)
                    .ok_or_else(|| "GetCameraOrthographic: object has no Camera".to_owned())?;
                Ok(Value::Bool(camera.orthographic))
            }
            Op::SetLightColor => {
                let handle = self.arg_handle(args, 0)?;
                let rgb = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                let Some(light) = self.world.get_mut::<Light>(h) else {
                    return Err("SetLightColor: object has no Light".to_owned());
                };
                light.color = [rgb.x.max(0.0), rgb.y.max(0.0), rgb.z.max(0.0)];
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::GetLightColor => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let light = self
                    .world
                    .get::<Light>(h)
                    .ok_or_else(|| "GetLightColor: object has no Light".to_owned())?;
                Ok(Value::Vec3(light.color))
            }
            Op::SetLightIntensity => {
                let handle = self.arg_handle(args, 0)?;
                let value = args.get(1).and_then(Value::as_f64).unwrap_or(1.0) as f32;
                if !value.is_finite() || value < 0.0 {
                    return Err("SetLightIntensity: expected a non-negative number".to_owned());
                }
                let h = self.object(handle)?;
                let Some(light) = self.world.get_mut::<Light>(h) else {
                    return Err("SetLightIntensity: object has no Light".to_owned());
                };
                light.intensity = value;
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::GetLightIntensity => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let light = self
                    .world
                    .get::<Light>(h)
                    .ok_or_else(|| "GetLightIntensity: object has no Light".to_owned())?;
                Ok(Value::Num(f64::from(light.intensity)))
            }
            Op::GetMaterialMetallic => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let renderer = self
                    .world
                    .get::<MeshRenderer>(h)
                    .ok_or_else(|| "GetMaterialMetallic: object has no MeshRenderer".to_owned())?;
                Ok(Value::Num(f64::from(renderer.material.metallic)))
            }
            Op::GetMaterialRoughness => {
                let handle = self.arg_handle(args, 0)?;
                let h = self.object(handle)?;
                let renderer = self
                    .world
                    .get::<MeshRenderer>(h)
                    .ok_or_else(|| "GetMaterialRoughness: object has no MeshRenderer".to_owned())?;
                Ok(Value::Num(f64::from(renderer.material.roughness)))
            }
            Op::SetSpriteTexture => {
                let handle = self.arg_handle(args, 0)?;
                let path = match args.get(1) {
                    Some(Value::Nil) | None => String::new(),
                    Some(Value::Str(s)) => s.clone(),
                    Some(_) => return Err("SetSpriteTexture: expected a path string".to_owned()),
                };
                let h = self.object(handle)?;
                let Some(sprite) = self.world.get_mut::<SpriteRenderer>(h) else {
                    return Err("SetSpriteTexture: object has no SpriteRenderer".to_owned());
                };
                sprite.texture = path;
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::SetSpriteColor => {
                let handle = self.arg_handle(args, 0)?;
                let rgb = self.arg_vec3(args, 1)?;
                let h = self.object(handle)?;
                let Some(sprite) = self.world.get_mut::<SpriteRenderer>(h) else {
                    return Err("SetSpriteColor: object has no SpriteRenderer".to_owned());
                };
                sprite.color = [rgb.x, rgb.y, rgb.z, 1.0];
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
            }
            Op::SetSpriteSize => {
                let handle = self.arg_handle(args, 0)?;
                let w = args.get(1).and_then(Value::as_f64).unwrap_or(1.0) as f32;
                let hgt = args.get(2).and_then(Value::as_f64).unwrap_or(1.0) as f32;
                let h = self.object(handle)?;
                let Some(sprite) = self.world.get_mut::<SpriteRenderer>(h) else {
                    return Err("SetSpriteSize: object has no SpriteRenderer".to_owned());
                };
                sprite.size = fabr_math::Vec2::new(w.max(0.0), hgt.max(0.0));
                self.world.note_hierarchy_change();
                Ok(Value::Nil)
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

    fn arg_mask(&self, args: &[Value], index: usize) -> u32 {
        match args.get(index).and_then(Value::as_f64) {
            Some(v) if v.is_finite() && v >= 0.0 => v.min(f64::from(u32::MAX)) as u32,
            Some(_) => 0,
            None => u32::MAX,
        }
    }

    fn arg_button(&self, args: &[Value], index: usize) -> Result<usize, String> {
        let button = args.get(index).and_then(Value::as_f64).unwrap_or(0.0);
        if !(0.0..3.0).contains(&button) {
            return Err(format!("invalid mouse button {button} (0..2)"));
        }
        Ok(button as usize)
    }

    fn arg_key(&self, args: &[Value], index: usize) -> Result<u32, String> {
        let code = args
            .get(index)
            .and_then(Value::as_f64)
            .ok_or_else(|| "expected key code".to_owned())?;
        if code < 0.0 || code > f64::from(u32::MAX) {
            return Err(format!("invalid key code {code}"));
        }
        Ok(code as u32)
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
            "Script" => self.world.add_component(
                handle,
                ScriptComponent {
                    script: String::new(),
                },
            ),
            "Transform" => false,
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
            "Script" => self
                .world
                .remove_component::<ScriptComponent>(handle)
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
            "Script" => self.world.has::<ScriptComponent>(handle),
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
                unscaled_time: 0.0,
                unscaled_delta_time: 0.0,
                time_scale: 1.0,
                fixed_delta_time: 0.02,
                fixed_time: 0.0,
                maximum_delta_time: 1.0 / 3.0,
                frame_count: 0,
                started: Instant::now(),
                input: InputState::default(),
                gravity: Vec3::new(0.0, -9.81, 0.0),
                last_hit: None,
                query_hits: Vec::new(),
                overlap_hits: Vec::new(),
                logs: Vec::new(),
                audio: Arc::new(Mutex::new(Mixer::default())),
                destroyed: Vec::new(),
                camera_cache: (u64::MAX, None),
            })),
        }
    }

    pub fn execute(&self, op: Op, args: &[Value]) -> Result<Value, String> {
        self.state.borrow_mut().execute(op, args)
    }

    pub fn with_state<R>(&self, f: impl FnOnce(&mut RuntimeState) -> R) -> R {
        f(&mut self.state.borrow_mut())
    }

    /// Advances the frame clock. `raw_dt` is unscaled; `delta_time` and `time` are scaled by
    /// `timeScale`, `frame_count` increments.
    pub fn step(&self, raw_dt: f32) {
        let mut state = self.state.borrow_mut();
        state.unscaled_delta_time = raw_dt;
        state.unscaled_time += raw_dt;
        state.delta_time = raw_dt * state.time_scale;
        state.time += state.delta_time;
        state.frame_count += 1;
        let dt = state.delta_time;
        state.input.smooth_axes(dt);
    }

    /// Applies a keyboard press to the input state (Unity `KeyCode` value).
    pub fn input_press(&self, key: u32) {
        self.state.borrow_mut().input.press(key);
    }

    pub fn input_release(&self, key: u32) {
        self.state.borrow_mut().input.release(key);
    }

    pub fn input_end_frame(&self) {
        self.state.borrow_mut().input.end_frame();
    }

    pub fn input_clear(&self) {
        self.state.borrow_mut().input.clear();
    }

    pub fn input_mouse_position(&self, x: f32, y: f32) {
        self.state.borrow_mut().input.set_mouse_position(x, y);
    }

    pub fn input_mouse_press(&self, button: usize) {
        self.state.borrow_mut().input.mouse_press(button);
    }

    pub fn input_mouse_release(&self, button: usize) {
        self.state.borrow_mut().input.mouse_release(button);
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
