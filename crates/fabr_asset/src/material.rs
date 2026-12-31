//! Material description shared by the scene document, the editor and the renderer.

use serde::{Deserialize, Serialize};

/// Unity: Shader selection. Fabr ships two default shaders: PBR (lit) and Unlit.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShaderKind {
    Pbr,
    Unlit,
}

impl ShaderKind {
    pub const ALL: [ShaderKind; 2] = [ShaderKind::Pbr, ShaderKind::Unlit];

    pub fn label(self) -> &'static str {
        match self {
            ShaderKind::Pbr => "Fabr/PBR",
            ShaderKind::Unlit => "Fabr/Unlit",
        }
    }
}

/// Unity: Material (URP Lit / Unlit surface). `roughness` is Unity's inverted smoothness.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Material {
    pub shader: ShaderKind,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    /// PNG path relative to the project root, sampled as the base colour map.
    pub texture: Option<String>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            shader: ShaderKind::Pbr,
            base_color: [0.85, 0.85, 0.88, 1.0],
            metallic: 0.05,
            roughness: 0.55,
            texture: None,
        }
    }
}
