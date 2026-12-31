//! Rust gameplay plugin ABI and the Unity-shaped `Behaviour` SDK for cdylib scripts.

use std::ffi::c_void;

use fabr_math::{Quat, Vec3};

use crate::runtime::Op;
use crate::value::Value;

pub const ABI_VERSION: u32 = 5;

pub const KIND_NIL: u32 = 0;
pub const KIND_BOOL: u32 = 1;
pub const KIND_NUM: u32 = 2;
pub const KIND_VEC3: u32 = 3;
pub const KIND_HANDLE: u32 = 4;
pub const KIND_STR: u32 = 5;

/// C ABI value. `ptr`/`len` carry string bytes (valid for the duration of the call).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FabrVal {
    pub kind: u32,
    pub num: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub ptr: *const u8,
    pub len: u32,
}

impl FabrVal {
    pub const fn nil() -> Self {
        Self {
            kind: KIND_NIL,
            num: 0.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            ptr: std::ptr::null(),
            len: 0,
        }
    }
}

/// The engine passes this to every plugin entry point; `userdata` is only valid during the call.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FabrHost {
    pub userdata: *mut c_void,
    pub call: unsafe extern "C" fn(
        userdata: *mut c_void,
        op: u32,
        args: *const FabrVal,
        argc: u32,
        out: *mut FabrVal,
    ) -> i32,
}

/// Unity-shaped behaviour hooks: `Start` once, `Update` every frame.
pub trait Behaviour: Send + 'static {
    fn new(ctx: &Context<'_>) -> Self
    where
        Self: Sized;
    /// Unity: `Awake`, called once before `Start` while the object is active.
    fn awake(&mut self, _ctx: &Context<'_>) {}
    /// Unity: `OnEnable`, after `Awake` and each time the object becomes active.
    fn on_enable(&mut self, _ctx: &Context<'_>) {}
    fn start(&mut self, _ctx: &Context<'_>) {}
    /// Unity: `LateUpdate`, after every `Update` in the frame.
    fn late_update(&mut self, _ctx: &Context<'_>, _dt: f32) {}
    /// Unity: `OnDisable`, when the object becomes inactive or is destroyed.
    fn on_disable(&mut self, _ctx: &Context<'_>) {}
    /// Unity: `OnDestroy`, called when the object is destroyed.
    fn on_destroy(&mut self, _ctx: &Context<'_>) {}
    /// Unity: `FixedUpdate`, called on the physics fixed timestep.
    fn fixed_update(&mut self, _ctx: &Context<'_>, _dt: f32) {}
    fn update(&mut self, ctx: &Context<'_>, dt: f32);
    /// Unity: `OnTriggerEnter` / `OnTriggerStay` / `OnTriggerExit` (other object handle).
    fn on_trigger_enter(&mut self, _ctx: &Context<'_>, _other: u64) {}
    fn on_trigger_stay(&mut self, _ctx: &Context<'_>, _other: u64) {}
    fn on_trigger_exit(&mut self, _ctx: &Context<'_>, _other: u64) {}
    /// Unity: `OnCollisionEnter` / `OnCollisionStay` / `OnCollisionExit` (other object handle).
    fn on_collision_enter(&mut self, _ctx: &Context<'_>, _other: u64) {}
    fn on_collision_stay(&mut self, _ctx: &Context<'_>, _other: u64) {}
    fn on_collision_exit(&mut self, _ctx: &Context<'_>, _other: u64) {}
}

/// Unity: `RaycastHit` (object handle, world point, surface normal, distance).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaycastHitInfo {
    pub object: u64,
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

pub struct Context<'a> {
    host: &'a FabrHost,
    handle: u64,
}

pub struct TransformAccess<'a, 'b> {
    ctx: &'a Context<'b>,
    handle: u64,
}

impl<'a> Context<'a> {
    /// # Safety
    /// `host` must be a valid pointer for the duration of the call.
    pub unsafe fn from_raw(host: *const FabrHost, handle: u64) -> Self {
        Self {
            host: unsafe { &*host },
            handle,
        }
    }

    /// Own game object handle (the object the behaviour is attached to).
    pub fn handle(&self) -> u64 {
        self.handle
    }

    pub fn log(&self, msg: impl AsRef<str>) {
        let _ = self.call(Op::Log, &[Value::Str(msg.as_ref().to_owned())]);
    }

    /// Unity: `GameObject.Find`.
    pub fn find(&self, name: &str) -> Option<u64> {
        match self.call(Op::FindObject, &[Value::Str(name.to_owned())]) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    pub fn object_name(&self) -> String {
        self.name(self.handle)
    }

    pub fn name(&self, handle: u64) -> String {
        match self.call(Op::GetName, &[Value::Handle(handle)]) {
            Ok(Value::Str(s)) => s,
            _ => String::new(),
        }
    }

    pub fn set_name(&self, handle: u64, name: &str) {
        let _ = self.call(
            Op::SetName,
            &[Value::Handle(handle), Value::Str(name.to_owned())],
        );
    }

    pub fn destroy(&self, handle: u64) {
        let _ = self.call(Op::Destroy, &[Value::Handle(handle)]);
    }

    /// Unity: `Object.Instantiate(prefabAsset, position, rotation)`; loads a `.prefab` file
    /// and returns the new root handle.
    pub fn instantiate_prefab(
        &self,
        path: &str,
        position: Option<Vec3>,
        rotation_euler: Option<Vec3>,
    ) -> Option<u64> {
        let position = position.map(vec3).unwrap_or(Value::Nil);
        let rotation = rotation_euler.map(vec3).unwrap_or(Value::Nil);
        match self.call(
            Op::InstantiatePrefab,
            &[Value::Str(path.to_owned()), position, rotation],
        ) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    /// Unity: `Object.Instantiate(original)`; returns the clone root handle.
    pub fn instantiate(&self, handle: u64) -> Option<u64> {
        match self.call(Op::Instantiate, &[Value::Handle(handle)]) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    /// Unity: `AudioSource.Play` on the object's `AudioSource` component.
    pub fn play_audio(&self, handle: u64) {
        let _ = self.call(Op::AudioPlay, &[Value::Handle(handle)]);
    }

    /// Unity: `AudioSource.Stop`.
    pub fn stop_audio(&self, handle: u64) {
        let _ = self.call(Op::AudioStop, &[Value::Handle(handle)]);
    }

    /// Unity: `Physics.Raycast(origin, direction, out hitInfo, maxDistance)`; returns the hit
    /// object handle.
    pub fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<u64> {
        match self.call(
            Op::Raycast,
            &[
                vec3(origin),
                vec3(direction),
                Value::Num(f64::from(max_distance)),
            ],
        ) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    /// Unity: `new GameObject(name)`.
    pub fn create_gameobject(&self, name: &str) -> Option<u64> {
        match self.call(
            Op::CreateGameObject,
            &[Value::Str(name.to_owned()), Value::Nil],
        ) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    /// Unity: `GameObject.CreatePrimitive(kind)` ("Cube", "Sphere", "Plane").
    pub fn create_primitive(&self, kind: &str) -> Option<u64> {
        match self.call(
            Op::CreatePrimitive,
            &[Value::Str(kind.to_owned()), Value::Nil],
        ) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    /// Unity: `GameObject.SetActive`.
    pub fn set_active(&self, handle: u64, active: bool) {
        let _ = self.call(Op::SetActive, &[Value::Handle(handle), Value::Bool(active)]);
    }

    /// Unity: `GameObject.activeSelf`.
    pub fn active_self(&self, handle: u64) -> bool {
        matches!(
            self.call(Op::GetActiveSelf, &[Value::Handle(handle)]),
            Ok(Value::Bool(true))
        )
    }

    /// Unity: `GameObject.activeInHierarchy`.
    pub fn active_in_hierarchy(&self, handle: u64) -> bool {
        matches!(
            self.call(Op::GetActiveInHierarchy, &[Value::Handle(handle)]),
            Ok(Value::Bool(true))
        )
    }

    /// Unity: `Transform.SetParent(parent, worldPositionStays)`.
    pub fn set_parent(&self, handle: u64, parent: Option<u64>, world_position_stays: bool) {
        let parent = parent.map(Value::Handle).unwrap_or(Value::Nil);
        let _ = self.call(
            Op::SetParent,
            &[
                Value::Handle(handle),
                parent,
                Value::Bool(world_position_stays),
            ],
        );
    }

    /// Unity: `Transform.parent`.
    pub fn parent(&self, handle: u64) -> Option<u64> {
        match self.call(Op::GetParent, &[Value::Handle(handle)]) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    /// Unity: `Transform.childCount`.
    pub fn child_count(&self, handle: u64) -> usize {
        match self.call(Op::GetChildCount, &[Value::Handle(handle)]) {
            Ok(Value::Num(n)) => n as usize,
            _ => 0,
        }
    }

    /// Unity: `Transform.GetChild`.
    pub fn child(&self, handle: u64, index: usize) -> Option<u64> {
        match self.call(
            Op::GetChild,
            &[Value::Handle(handle), Value::Num(index as f64)],
        ) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    /// Unity: `Transform.Find` (direct child by name).
    pub fn find_child(&self, handle: u64, name: &str) -> Option<u64> {
        match self.call(
            Op::FindChild,
            &[Value::Handle(handle), Value::Str(name.to_owned())],
        ) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    /// Unity: `Transform.root`.
    pub fn root(&self, handle: u64) -> Option<u64> {
        match self.call(Op::GetRoot, &[Value::Handle(handle)]) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    /// Unity: `GameObject.AddComponent<T>()` by component name (`"Rigidbody"`, ...).
    pub fn add_component(&self, handle: u64, kind: &str) -> bool {
        matches!(
            self.call(
                Op::AddComponent,
                &[Value::Handle(handle), Value::Str(kind.to_owned())]
            ),
            Ok(Value::Bool(true))
        )
    }

    pub fn remove_component(&self, handle: u64, kind: &str) -> bool {
        matches!(
            self.call(
                Op::RemoveComponent,
                &[Value::Handle(handle), Value::Str(kind.to_owned())]
            ),
            Ok(Value::Bool(true))
        )
    }

    pub fn has_component(&self, handle: u64, kind: &str) -> bool {
        matches!(
            self.call(
                Op::HasComponent,
                &[Value::Handle(handle), Value::Str(kind.to_owned())]
            ),
            Ok(Value::Bool(true))
        )
    }

    fn num(&self, op: Op, args: &[Value]) -> f64 {
        match self.call(op, args) {
            Ok(Value::Num(n)) => n,
            _ => 0.0,
        }
    }

    /// Unity: `Time.deltaTime` (scaled; fixed step inside `fixed_update`).
    pub fn delta_time(&self) -> f32 {
        self.num(Op::DeltaTime, &[]) as f32
    }

    /// Unity: `Time.time`.
    pub fn time(&self) -> f32 {
        self.num(Op::Time, &[]) as f32
    }

    pub fn fixed_delta_time(&self) -> f32 {
        self.num(Op::GetFixedDeltaTime, &[]) as f32
    }

    pub fn fixed_time(&self) -> f32 {
        self.num(Op::GetFixedTime, &[]) as f32
    }

    pub fn unscaled_delta_time(&self) -> f32 {
        self.num(Op::GetUnscaledDeltaTime, &[]) as f32
    }

    pub fn unscaled_time(&self) -> f32 {
        self.num(Op::GetUnscaledTime, &[]) as f32
    }

    /// Unity: `Time.timeScale`.
    pub fn time_scale(&self) -> f32 {
        self.num(Op::GetTimeScale, &[]) as f32
    }

    pub fn set_time_scale(&self, scale: f32) {
        let _ = self.call(Op::SetTimeScale, &[Value::Num(f64::from(scale))]);
    }

    /// Unity: `Time.maximumDeltaTime`.
    pub fn maximum_delta_time(&self) -> f32 {
        self.num(Op::GetMaximumDeltaTime, &[]) as f32
    }

    pub fn set_maximum_delta_time(&self, value: f32) {
        let _ = self.call(Op::SetMaximumDeltaTime, &[Value::Num(f64::from(value))]);
    }

    /// Unity: `Rigidbody.velocity`.
    pub fn velocity(&self, handle: u64) -> Vec3 {
        match self.call(Op::GetVelocity, &[Value::Handle(handle)]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ZERO,
        }
    }

    pub fn set_velocity(&self, handle: u64, velocity: Vec3) {
        let _ = self.call(Op::SetVelocity, &[Value::Handle(handle), vec3(velocity)]);
    }

    /// Unity-style `Rigidbody.AddForce`: adds `force / mass * fixedDeltaTime` to velocity.
    pub fn add_force(&self, handle: u64, force: Vec3) {
        let _ = self.call(Op::AddForce, &[Value::Handle(handle), vec3(force)]);
    }

    /// Unity: `Time.frameCount`.
    pub fn frame_count(&self) -> u64 {
        self.num(Op::GetFrameCount, &[]) as u64
    }

    /// Unity: `Time.realtimeSinceStartup`.
    pub fn realtime_since_startup(&self) -> f32 {
        self.num(Op::GetRealtimeSinceStartup, &[]) as f32
    }

    /// Unity: `Input.GetKey` (Unity `KeyCode` number, e.g. `119` for W).
    pub fn key(&self, code: u32) -> bool {
        matches!(
            self.call(Op::GetKey, &[Value::Num(f64::from(code))]),
            Ok(Value::Bool(true))
        )
    }

    pub fn key_down(&self, code: u32) -> bool {
        matches!(
            self.call(Op::GetKeyDown, &[Value::Num(f64::from(code))]),
            Ok(Value::Bool(true))
        )
    }

    pub fn key_up(&self, code: u32) -> bool {
        matches!(
            self.call(Op::GetKeyUp, &[Value::Num(f64::from(code))]),
            Ok(Value::Bool(true))
        )
    }

    /// Unity: `Input.GetAxis` / `GetAxisRaw` for the built-in axes.
    pub fn axis(&self, name: &str) -> f32 {
        self.num(Op::GetAxis, &[Value::Str(name.to_owned())]) as f32
    }

    /// Unity: `Input.GetAxisRaw`.
    pub fn axis_raw(&self, name: &str) -> f32 {
        self.num(Op::GetAxisRaw, &[Value::Str(name.to_owned())]) as f32
    }

    /// Unity: `Input.GetMouseButton` (0 left, 1 right, 2 middle).
    pub fn mouse_button(&self, button: u32) -> bool {
        matches!(
            self.call(Op::GetMouseButton, &[Value::Num(f64::from(button))]),
            Ok(Value::Bool(true))
        )
    }

    pub fn mouse_button_down(&self, button: u32) -> bool {
        matches!(
            self.call(Op::GetMouseButtonDown, &[Value::Num(f64::from(button))]),
            Ok(Value::Bool(true))
        )
    }

    pub fn mouse_button_up(&self, button: u32) -> bool {
        matches!(
            self.call(Op::GetMouseButtonUp, &[Value::Num(f64::from(button))]),
            Ok(Value::Bool(true))
        )
    }

    /// Unity: `Input.mousePosition` (x, y in window pixels, z = 0).
    pub fn mouse_position(&self) -> Vec3 {
        match self.call(Op::GetMousePosition, &[]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ZERO,
        }
    }

    /// Unity: `Input.anyKey`.
    pub fn any_key(&self) -> bool {
        matches!(self.call(Op::AnyKey, &[]), Ok(Value::Bool(true)))
    }

    pub fn any_key_down(&self) -> bool {
        matches!(self.call(Op::AnyKeyDown, &[]), Ok(Value::Bool(true)))
    }

    /// Unity: `Transform.lossyScale`.
    pub fn lossy_scale(&self, handle: u64) -> Vec3 {
        match self.call(Op::GetLossyScale, &[Value::Handle(handle)]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ONE,
        }
    }

    pub fn transform_direction(&self, handle: u64, direction: Vec3) -> Vec3 {
        match self.call(
            Op::TransformDirection,
            &[Value::Handle(handle), vec3(direction)],
        ) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => direction,
        }
    }

    pub fn inverse_transform_direction(&self, handle: u64, direction: Vec3) -> Vec3 {
        match self.call(
            Op::InverseTransformDirection,
            &[Value::Handle(handle), vec3(direction)],
        ) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => direction,
        }
    }

    pub fn is_child_of(&self, handle: u64, parent: u64) -> bool {
        matches!(
            self.call(
                Op::IsChildOf,
                &[Value::Handle(handle), Value::Handle(parent)]
            ),
            Ok(Value::Bool(true))
        )
    }

    pub fn detach_children(&self, handle: u64) {
        let _ = self.call(Op::DetachChildren, &[Value::Handle(handle)]);
    }

    /// Unity: `Physics.gravity`.
    pub fn gravity(&self) -> Vec3 {
        match self.call(Op::GetGravity, &[]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::new(0.0, -9.81, 0.0),
        }
    }

    pub fn set_gravity(&self, gravity: Vec3) {
        let _ = self.call(Op::SetGravity, &[vec3(gravity)]);
    }

    /// Unity: `SceneManager.LoadScene` (replace non-persistent objects) or additive load.
    pub fn load_scene(&self, path: &str, additive: bool) -> bool {
        matches!(
            self.call(
                Op::LoadScene,
                &[Value::Str(path.to_owned()), Value::Bool(additive)]
            ),
            Ok(Value::Bool(true))
        )
    }

    /// Unity: `Object.DontDestroyOnLoad`.
    pub fn dont_destroy_on_load(&self, handle: u64) {
        let _ = self.call(Op::DontDestroyOnLoad, &[Value::Handle(handle)]);
    }

    /// Attaches (or replaces) a `ScriptComponent` with `path` on the object; the script starts
    /// on the next engine frame (`Awake`, `OnEnable`, `Start`).
    pub fn set_script(&self, handle: u64, path: &str) -> bool {
        matches!(
            self.call(
                Op::SetScript,
                &[Value::Handle(handle), Value::Str(path.to_owned())]
            ),
            Ok(Value::Bool(true))
        )
    }

    /// Unity: `MeshRenderer.mesh` by primitive name ("Cube", "Sphere", "Plane") or asset path.
    pub fn set_mesh(&self, handle: u64, mesh: &str) {
        let _ = self.call(
            Op::SetMesh,
            &[Value::Handle(handle), Value::Str(mesh.to_owned())],
        );
    }

    pub fn mesh(&self, handle: u64) -> String {
        match self.call(Op::GetMesh, &[Value::Handle(handle)]) {
            Ok(Value::Str(s)) => s,
            _ => String::new(),
        }
    }

    /// Unity: `Material.color` (base colour RGB).
    pub fn set_material_color(&self, handle: u64, color: Vec3) {
        let _ = self.call(Op::SetMaterialColor, &[Value::Handle(handle), vec3(color)]);
    }

    pub fn material_color(&self, handle: u64) -> Vec3 {
        match self.call(Op::GetMaterialColor, &[Value::Handle(handle)]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ONE,
        }
    }

    pub fn set_material_metallic(&self, handle: u64, value: f32) {
        let _ = self.call(
            Op::SetMaterialMetallic,
            &[Value::Handle(handle), Value::Num(f64::from(value))],
        );
    }

    pub fn set_material_roughness(&self, handle: u64, value: f32) {
        let _ = self.call(
            Op::SetMaterialRoughness,
            &[Value::Handle(handle), Value::Num(f64::from(value))],
        );
    }

    /// Unity: `Material.mainTexture` (PNG path relative to the project root, `None` clears).
    pub fn set_material_texture(&self, handle: u64, path: Option<&str>) {
        let value = match path {
            Some(p) => Value::Str(p.to_owned()),
            None => Value::Nil,
        };
        let _ = self.call(Op::SetMaterialTexture, &[Value::Handle(handle), value]);
    }

    pub fn material_texture(&self, handle: u64) -> String {
        match self.call(Op::GetMaterialTexture, &[Value::Handle(handle)]) {
            Ok(Value::Str(s)) => s,
            _ => String::new(),
        }
    }

    /// Unity: `Material.shader` ("Pbr", "Unlit", "Sprite").
    pub fn set_material_shader(&self, handle: u64, shader: &str) {
        let _ = self.call(
            Op::SetMaterialShader,
            &[Value::Handle(handle), Value::Str(shader.to_owned())],
        );
    }

    pub fn material_shader(&self, handle: u64) -> String {
        match self.call(Op::GetMaterialShader, &[Value::Handle(handle)]) {
            Ok(Value::Str(s)) => s,
            _ => String::new(),
        }
    }

    /// Unity: `SpriteRenderer.sprite` (PNG path).
    pub fn set_sprite_texture(&self, handle: u64, path: Option<&str>) {
        let value = match path {
            Some(p) => Value::Str(p.to_owned()),
            None => Value::Nil,
        };
        let _ = self.call(Op::SetSpriteTexture, &[Value::Handle(handle), value]);
    }

    pub fn set_sprite_color(&self, handle: u64, color: Vec3) {
        let _ = self.call(Op::SetSpriteColor, &[Value::Handle(handle), vec3(color)]);
    }

    pub fn set_sprite_size(&self, handle: u64, width: f32, height: f32) {
        let _ = self.call(
            Op::SetSpriteSize,
            &[
                Value::Handle(handle),
                Value::Num(f64::from(width)),
                Value::Num(f64::from(height)),
            ],
        );
    }

    /// Unity: `RaycastHit` fields for a hit.
    pub fn raycast_hit(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        layer_mask: u32,
    ) -> Option<RaycastHitInfo> {
        let Ok(Value::Handle(handle)) = self.call(
            Op::Raycast,
            &[
                vec3(origin),
                vec3(direction),
                Value::Num(f64::from(max_distance)),
                Value::Num(f64::from(layer_mask)),
            ],
        ) else {
            return None;
        };
        let vec = |op: Op| match self.call(op, &[]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ZERO,
        };
        Some(RaycastHitInfo {
            object: handle,
            point: vec(Op::GetLastHitPoint),
            normal: vec(Op::GetLastHitNormal),
            distance: self.num(Op::GetLastHitDistance, &[]) as f32,
        })
    }

    /// Unity: `Physics.RaycastAll`, nearest first.
    pub fn raycast_all(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        layer_mask: u32,
    ) -> Vec<RaycastHitInfo> {
        let count = self.num(
            Op::RaycastAllCount,
            &[
                vec3(origin),
                vec3(direction),
                Value::Num(f64::from(max_distance)),
                Value::Num(f64::from(layer_mask)),
            ],
        ) as usize;
        let mut hits = Vec::with_capacity(count);
        for index in 0..count {
            let idx = Value::Num(index as f64);
            let Ok(Value::Handle(object)) =
                self.call(Op::RaycastAllGet, std::slice::from_ref(&idx))
            else {
                break;
            };
            let point = match self.call(Op::GetQueryHitPoint, std::slice::from_ref(&idx)) {
                Ok(Value::Vec3(v)) => Vec3::from_array(v),
                _ => Vec3::ZERO,
            };
            let normal = match self.call(Op::GetQueryHitNormal, std::slice::from_ref(&idx)) {
                Ok(Value::Vec3(v)) => Vec3::from_array(v),
                _ => Vec3::ZERO,
            };
            let distance = self.num(Op::GetQueryHitDistance, &[idx]) as f32;
            hits.push(RaycastHitInfo {
                object,
                point,
                normal,
                distance,
            });
        }
        hits
    }

    /// Unity: `Physics.OverlapSphere`.
    pub fn overlap_sphere(&self, center: Vec3, radius: f32, layer_mask: u32) -> Vec<u64> {
        let count = self.num(
            Op::OverlapSphereCount,
            &[
                vec3(center),
                Value::Num(f64::from(radius)),
                Value::Num(f64::from(layer_mask)),
            ],
        ) as usize;
        let mut out = Vec::with_capacity(count);
        for index in 0..count {
            match self.call(Op::OverlapSphereGet, &[Value::Num(index as f64)]) {
                Ok(Value::Handle(h)) => out.push(h),
                _ => break,
            }
        }
        out
    }

    /// Unity: `GameObject.layer` (runtime only, 0..31).
    pub fn set_layer(&self, handle: u64, layer: u32) {
        let _ = self.call(
            Op::SetLayer,
            &[Value::Handle(handle), Value::Num(f64::from(layer))],
        );
    }

    pub fn layer(&self, handle: u64) -> u32 {
        self.num(Op::GetLayer, &[Value::Handle(handle)]) as u32
    }

    /// Unity: `Camera.main` (first active object with a `Camera` component).
    pub fn camera_main(&self) -> Option<u64> {
        match self.call(Op::FindCamera, &[]) {
            Ok(Value::Handle(h)) => Some(h),
            _ => None,
        }
    }

    pub fn set_camera_fov(&self, handle: u64, fov: f32) {
        let _ = self.call(
            Op::SetCameraFieldOfView,
            &[Value::Handle(handle), Value::Num(f64::from(fov))],
        );
    }

    pub fn camera_fov(&self, handle: u64) -> f32 {
        self.num(Op::GetCameraFieldOfView, &[Value::Handle(handle)]) as f32
    }

    pub fn set_camera_orthographic(&self, handle: u64, orthographic: bool) {
        let _ = self.call(
            Op::SetCameraOrthographic,
            &[Value::Handle(handle), Value::Bool(orthographic)],
        );
    }

    pub fn camera_orthographic(&self, handle: u64) -> bool {
        matches!(
            self.call(Op::GetCameraOrthographic, &[Value::Handle(handle)]),
            Ok(Value::Bool(true))
        )
    }

    pub fn set_light_color(&self, handle: u64, color: Vec3) {
        let _ = self.call(Op::SetLightColor, &[Value::Handle(handle), vec3(color)]);
    }

    pub fn light_color(&self, handle: u64) -> Vec3 {
        match self.call(Op::GetLightColor, &[Value::Handle(handle)]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ONE,
        }
    }

    pub fn set_light_intensity(&self, handle: u64, intensity: f32) {
        let _ = self.call(
            Op::SetLightIntensity,
            &[Value::Handle(handle), Value::Num(f64::from(intensity))],
        );
    }

    pub fn light_intensity(&self, handle: u64) -> f32 {
        self.num(Op::GetLightIntensity, &[Value::Handle(handle)]) as f32
    }

    /// Own transform (`transform` in Unity).
    pub fn transform(&self) -> TransformAccess<'_, 'a> {
        TransformAccess {
            ctx: self,
            handle: self.handle,
        }
    }

    pub fn transform_of(&self, handle: u64) -> TransformAccess<'_, 'a> {
        TransformAccess { ctx: self, handle }
    }

    fn call(&self, op: Op, args: &[Value]) -> Result<Value, ()> {
        let mut storage: Vec<(FabrVal, Option<Vec<u8>>)> = Vec::with_capacity(args.len());
        for value in args {
            storage.push(match value {
                Value::Nil => (FabrVal::nil(), None),
                Value::Bool(b) => (
                    FabrVal {
                        kind: KIND_BOOL,
                        num: if *b { 1.0 } else { 0.0 },
                        ..FabrVal::nil()
                    },
                    None,
                ),
                Value::Num(n) => (
                    FabrVal {
                        kind: KIND_NUM,
                        num: *n,
                        ..FabrVal::nil()
                    },
                    None,
                ),
                Value::Vec3([x, y, z]) => (
                    FabrVal {
                        kind: KIND_VEC3,
                        x: f64::from(*x),
                        y: f64::from(*y),
                        z: f64::from(*z),
                        ..FabrVal::nil()
                    },
                    None,
                ),
                Value::Handle(h) => (
                    FabrVal {
                        kind: KIND_HANDLE,
                        num: *h as f64,
                        ..FabrVal::nil()
                    },
                    None,
                ),
                Value::Str(s) => {
                    let bytes = s.as_bytes().to_vec();
                    (
                        FabrVal {
                            kind: KIND_STR,
                            ptr: bytes.as_ptr(),
                            len: bytes.len() as u32,
                            ..FabrVal::nil()
                        },
                        Some(bytes),
                    )
                }
            });
        }
        // Strings must point at their stored buffers, not the temporary locals above.
        for (slot, bytes) in storage.iter_mut() {
            if let Some(bytes) = bytes {
                slot.ptr = bytes.as_ptr();
                slot.len = bytes.len() as u32;
            }
        }
        let vals: Vec<FabrVal> = storage.iter().map(|(v, _)| *v).collect();
        let mut out = FabrVal::nil();
        let rc = unsafe {
            (self.host.call)(
                self.host.userdata,
                op as u32,
                vals.as_ptr(),
                vals.len() as u32,
                &mut out,
            )
        };
        if rc != 0 {
            return Err(());
        }
        let value = match out.kind {
            KIND_BOOL => Value::Bool(out.num != 0.0),
            KIND_NUM => Value::Num(out.num),
            KIND_VEC3 => Value::Vec3([out.x as f32, out.y as f32, out.z as f32]),
            KIND_HANDLE => Value::Handle(out.num as u64),
            KIND_STR => {
                let bytes = if out.ptr.is_null() || out.len == 0 {
                    &[][..]
                } else {
                    unsafe { std::slice::from_raw_parts(out.ptr, out.len as usize) }
                };
                Value::Str(String::from_utf8_lossy(bytes).into_owned())
            }
            _ => Value::Nil,
        };
        Ok(value)
    }
}

impl TransformAccess<'_, '_> {
    /// Unity: `Transform.position` (root objects; local transform).
    pub fn position(&self) -> Vec3 {
        match self
            .ctx
            .call(Op::GetPosition, &[Value::Handle(self.handle)])
        {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ZERO,
        }
    }

    pub fn set_position(&self, position: Vec3) {
        let _ = self.ctx.call(
            Op::SetPosition,
            &[Value::Handle(self.handle), vec3(position)],
        );
    }

    /// Euler degrees (Unity inspector rotation).
    pub fn rotation_euler(&self) -> Vec3 {
        match self
            .ctx
            .call(Op::GetRotationEuler, &[Value::Handle(self.handle)])
        {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ZERO,
        }
    }

    pub fn set_rotation_euler(&self, euler: Vec3) {
        let _ = self.ctx.call(
            Op::SetRotationEuler,
            &[Value::Handle(self.handle), vec3(euler)],
        );
    }

    pub fn scale(&self) -> Vec3 {
        match self.ctx.call(Op::GetScale, &[Value::Handle(self.handle)]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ONE,
        }
    }

    pub fn set_scale(&self, scale: Vec3) {
        let _ = self
            .ctx
            .call(Op::SetScale, &[Value::Handle(self.handle), vec3(scale)]);
    }

    /// Unity: `Transform.localPosition`.
    pub fn local_position(&self) -> Vec3 {
        match self
            .ctx
            .call(Op::GetLocalPosition, &[Value::Handle(self.handle)])
        {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ZERO,
        }
    }

    pub fn set_local_position(&self, position: Vec3) {
        let _ = self.ctx.call(
            Op::SetLocalPosition,
            &[Value::Handle(self.handle), vec3(position)],
        );
    }

    /// Unity: `Transform.localRotation` as Euler degrees.
    pub fn local_euler(&self) -> Vec3 {
        match self
            .ctx
            .call(Op::GetLocalRotationEuler, &[Value::Handle(self.handle)])
        {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::ZERO,
        }
    }

    pub fn set_local_euler(&self, euler: Vec3) {
        let _ = self.ctx.call(
            Op::SetLocalRotationEuler,
            &[Value::Handle(self.handle), vec3(euler)],
        );
    }

    /// World-space rotation as a quaternion (built from `Transform.rotation` euler degrees).
    pub fn world_rotation(&self) -> Quat {
        let e = self.rotation_euler();
        Quat::from_euler(
            fabr_math::EulerRot::YXZ,
            e.y.to_radians(),
            e.x.to_radians(),
            e.z.to_radians(),
        )
    }

    pub fn forward(&self) -> Vec3 {
        match self.ctx.call(Op::GetForward, &[Value::Handle(self.handle)]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::Z,
        }
    }

    pub fn right(&self) -> Vec3 {
        match self.ctx.call(Op::GetRight, &[Value::Handle(self.handle)]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::X,
        }
    }

    pub fn up(&self) -> Vec3 {
        match self.ctx.call(Op::GetUp, &[Value::Handle(self.handle)]) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => Vec3::Y,
        }
    }

    pub fn transform_point(&self, point: Vec3) -> Vec3 {
        match self.ctx.call(
            Op::TransformPoint,
            &[Value::Handle(self.handle), vec3(point)],
        ) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => point,
        }
    }

    pub fn inverse_transform_point(&self, point: Vec3) -> Vec3 {
        match self.ctx.call(
            Op::InverseTransformPoint,
            &[Value::Handle(self.handle), vec3(point)],
        ) {
            Ok(Value::Vec3(v)) => Vec3::from_array(v),
            _ => point,
        }
    }

    pub fn translate(&self, delta: Vec3) {
        let _ = self
            .ctx
            .call(Op::Translate, &[Value::Handle(self.handle), vec3(delta)]);
    }

    pub fn rotate(&self, euler: Vec3) {
        let _ = self
            .ctx
            .call(Op::Rotate, &[Value::Handle(self.handle), vec3(euler)]);
    }
}

fn vec3(v: Vec3) -> Value {
    Value::Vec3(v.to_array())
}

/// Exports the behaviour at `$ty` as the plugin entry points the engine resolves by symbol.
#[macro_export]
macro_rules! export_behaviour {
    ($ty:ty) => {
        static __FABR_INSTANCES: std::sync::Mutex<Vec<Option<Box<dyn $crate::plugin::Behaviour>>>> =
            std::sync::Mutex::new(Vec::new());

        #[unsafe(no_mangle)]
        pub extern "C" fn fabr_plugin_abi() -> u32 {
            $crate::plugin::ABI_VERSION
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_create(
            host: *const $crate::plugin::FabrHost,
            object: u64,
        ) -> u64 {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let behaviour = <$ty as $crate::plugin::Behaviour>::new(&ctx);
            let mut list = __FABR_INSTANCES.lock().unwrap();
            let id = list.len() as u64;
            list.push(Some(Box::new(behaviour)));
            id
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_awake(
            id: u64,
            host: *const $crate::plugin::FabrHost,
            object: u64,
        ) {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(Some(behaviour)) = list.get_mut(id as usize) {
                behaviour.awake(&ctx);
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_on_enable(
            id: u64,
            host: *const $crate::plugin::FabrHost,
            object: u64,
        ) {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(Some(behaviour)) = list.get_mut(id as usize) {
                behaviour.on_enable(&ctx);
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_on_disable(
            id: u64,
            host: *const $crate::plugin::FabrHost,
            object: u64,
        ) {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(Some(behaviour)) = list.get_mut(id as usize) {
                behaviour.on_disable(&ctx);
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_late_update(
            id: u64,
            host: *const $crate::plugin::FabrHost,
            object: u64,
            dt: f32,
        ) {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(Some(behaviour)) = list.get_mut(id as usize) {
                behaviour.late_update(&ctx, dt);
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_on_destroy(
            id: u64,
            host: *const $crate::plugin::FabrHost,
            object: u64,
        ) {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(Some(behaviour)) = list.get_mut(id as usize) {
                behaviour.on_destroy(&ctx);
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_start(
            id: u64,
            host: *const $crate::plugin::FabrHost,
            object: u64,
        ) {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(Some(behaviour)) = list.get_mut(id as usize) {
                behaviour.start(&ctx);
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_update(
            id: u64,
            host: *const $crate::plugin::FabrHost,
            object: u64,
            dt: f32,
        ) {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(Some(behaviour)) = list.get_mut(id as usize) {
                behaviour.update(&ctx, dt);
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_fixed_update(
            id: u64,
            host: *const $crate::plugin::FabrHost,
            object: u64,
            dt: f32,
        ) {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(Some(behaviour)) = list.get_mut(id as usize) {
                behaviour.fixed_update(&ctx, dt);
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_trigger(
            id: u64,
            host: *const $crate::plugin::FabrHost,
            object: u64,
            other: u64,
            kind: u32,
        ) {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(Some(behaviour)) = list.get_mut(id as usize) {
                match kind {
                    0 => behaviour.on_trigger_enter(&ctx, other),
                    1 => behaviour.on_trigger_exit(&ctx, other),
                    _ => behaviour.on_trigger_stay(&ctx, other),
                }
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn fabr_plugin_collision(
            id: u64,
            host: *const $crate::plugin::FabrHost,
            object: u64,
            other: u64,
            kind: u32,
        ) {
            let ctx = unsafe { $crate::plugin::Context::from_raw(host, object) };
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(Some(behaviour)) = list.get_mut(id as usize) {
                match kind {
                    0 => behaviour.on_collision_enter(&ctx, other),
                    1 => behaviour.on_collision_exit(&ctx, other),
                    _ => behaviour.on_collision_stay(&ctx, other),
                }
            }
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn fabr_plugin_destroy(id: u64) {
            let mut list = __FABR_INSTANCES.lock().unwrap();
            if let Some(slot) = list.get_mut(id as usize) {
                *slot = None;
            }
        }
    };
}
