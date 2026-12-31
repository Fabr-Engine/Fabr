//! Material description shared by the scene document, the editor and the renderer.

use serde::{Deserialize, Serialize};

/// Unity: Shader selection. Fabr ships two default shaders: PBR (lit) and Unlit.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShaderKind {
    Pbr,
    Unlit,
    Sprite,
}

impl ShaderKind {
    pub const ALL: [ShaderKind; 3] = [ShaderKind::Pbr, ShaderKind::Unlit, ShaderKind::Sprite];

    pub fn label(self) -> &'static str {
        match self {
            ShaderKind::Pbr => "Fabr/PBR",
            ShaderKind::Unlit => "Fabr/Unlit",
            ShaderKind::Sprite => "Fabr/Sprite",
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

impl Eq for Material {}

impl std::hash::Hash for Material {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.shader.hash(state);
        for value in self.base_color {
            value.to_bits().hash(state);
        }
        self.metallic.to_bits().hash(state);
        self.roughness.to_bits().hash(state);
        self.texture.hash(state);
    }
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
