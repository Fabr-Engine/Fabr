//! Built-in components. Names and fields follow Unity's component vocabulary.

pub use fabr_asset::{Material, ShaderKind};
use fabr_math::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl Transform {
    pub fn local_matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position)
    }

    /// Unity: Transform.forward (local +Z).
    pub fn forward(&self) -> Vec3 {
        self.rotation * Vec3::Z
    }

    pub fn right(&self) -> Vec3 {
        self.rotation * Vec3::X
    }

    pub fn up(&self) -> Vec3 {
        self.rotation * Vec3::Y
    }

    /// Unity inspector rotation: degrees, Z then X then Y.
    pub fn euler_degrees(&self) -> Vec3 {
        let (y, x, z) = self.rotation.to_euler(fabr_math::EulerRot::YXZ);
        Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees())
    }

    pub fn set_euler_degrees(&mut self, euler: Vec3) {
        self.rotation = Quat::from_euler(
            fabr_math::EulerRot::YXZ,
            euler.y.to_radians(),
            euler.x.to_radians(),
            euler.z.to_radians(),
        );
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MeshKind {
    Cube,
    Sphere,
    Plane,
}

impl MeshKind {
    pub const ALL: [MeshKind; 3] = [MeshKind::Cube, MeshKind::Sphere, MeshKind::Plane];

    pub fn label(self) -> &'static str {
        match self {
            MeshKind::Cube => "Cube",
            MeshKind::Sphere => "Sphere",
            MeshKind::Plane => "Plane",
        }
    }
}

/// Unity: `MeshFilter` + `MeshRenderer` mesh reference. Either a built-in primitive or a model
/// path relative to the project root (`assets/models/*.glb`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum MeshSource {
    Primitive(MeshKind),
    Asset(String),
}

impl MeshSource {
    pub fn label(&self) -> String {
        match self {
            MeshSource::Primitive(kind) => kind.label().to_owned(),
            MeshSource::Asset(path) => path.clone(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MeshRenderer {
    pub mesh: MeshSource,
    pub material: Material,
}

impl Default for MeshRenderer {
    fn default() -> Self {
        Self {
            mesh: MeshSource::Primitive(MeshKind::Cube),
            material: Material::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Camera {
    /// Vertical field of view in degrees, like Unity's Camera.fieldOfView.
    pub field_of_view: f32,
    pub near_clip: f32,
    pub far_clip: f32,
    /// Unity: `Camera.orthographic` (2D cameras).
    #[serde(default)]
    pub orthographic: bool,
    /// Unity: `Camera.orthographicSize` (half the vertical view size in world units).
    #[serde(default = "default_ortho_size")]
    pub orthographic_size: f32,
}

fn default_ortho_size() -> f32 {
    5.0
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            field_of_view: 60.0,
            near_clip: 0.3,
            far_clip: 1000.0,
            orthographic: false,
            orthographic_size: 5.0,
        }
    }
}

/// Unity: `SpriteRenderer` (2D quad on the XY plane facing +Z, textured and tinted).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SpriteRenderer {
    /// PNG path relative to the project root; empty means a plain coloured quad.
    pub texture: String,
    pub color: [f32; 4],
    /// World-space width and height.
    pub size: fabr_math::Vec2,
}

impl Default for SpriteRenderer {
    fn default() -> Self {
        Self {
            texture: String::new(),
            color: [1.0, 1.0, 1.0, 1.0],
            size: fabr_math::Vec2::ONE,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightKind {
    Directional,
    Point,
}

impl LightKind {
    pub const ALL: [LightKind; 2] = [LightKind::Directional, LightKind::Point];

    pub fn label(self) -> &'static str {
        match self {
            LightKind::Directional => "Directional",
            LightKind::Point => "Point",
        }
    }
}

/// Unity: `Rigidbody`. `velocity` is the integrated linear velocity.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rigidbody {
    pub use_gravity: bool,
    pub is_kinematic: bool,
    pub mass: f32,
    pub velocity: Vec3,
}

impl Default for Rigidbody {
    fn default() -> Self {
        Self {
            use_gravity: true,
            is_kinematic: false,
            mass: 1.0,
            velocity: Vec3::ZERO,
        }
    }
}

/// Unity: `BoxCollider` (`size` is the full local box extents).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BoxCollider {
    pub size: Vec3,
    pub is_trigger: bool,
}

impl Default for BoxCollider {
    fn default() -> Self {
        Self {
            size: Vec3::ONE,
            is_trigger: false,
        }
    }
}

/// Unity: `SphereCollider`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SphereCollider {
    pub radius: f32,
    pub is_trigger: bool,
}

impl Default for SphereCollider {
    fn default() -> Self {
        Self {
            radius: 0.5,
            is_trigger: false,
        }
    }
}

/// Unity: `AudioSource`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AudioSource {
    /// WAV path relative to the project root.
    pub clip: Option<String>,
    pub volume: f32,
    pub looping: bool,
    pub play_on_awake: bool,
}

impl Default for AudioSource {
    fn default() -> Self {
        Self {
            clip: None,
            volume: 1.0,
            looping: false,
            play_on_awake: true,
        }
    }
}

/// Unity: `AudioListener` marker (normally on the camera).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AudioListener;

/// Unity: `MonoBehaviour` attachment. Path selects the script host by extension:
/// `.lua` (Lua host), `.so`/`.dylib`/`.dll` (Rust gameplay plugin), `.cs` (C# host).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ScriptComponent {
    pub script: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Light {
    pub kind: LightKind,
    pub color: [f32; 3],
    pub intensity: f32,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            kind: LightKind::Directional,
            color: [1.0, 0.97, 0.92],
            intensity: 1.0,
        }
    }
}
