//! Asset data for Fabr: mesh data, primitives, glTF/PNG import and material descriptions.

pub mod gltf_loader;
pub mod image;
pub mod material;
pub mod mesh;
pub mod primitives;

pub use gltf_loader::load_model;
pub use image::{ImageData, load_png};
pub use material::{Material, ShaderKind};
pub use mesh::{MeshData, MeshVertex};
pub use primitives::{cube, plane, quad, sphere};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primitives_are_indexed_and_bounded() {
        let cube = cube();
        assert_eq!(cube.vertices.len(), 24);
        assert_eq!(cube.indices.len(), 36);
        assert!(
            cube.indices
                .iter()
                .all(|&i| (i as usize) < cube.vertices.len())
        );
        let (min, max) = cube.bounds().unwrap();
        assert!((max - min - fabr_math::Vec3::splat(1.0)).length() < 1e-5);

        let sphere = sphere(16, 12);
        assert!(!sphere.indices.is_empty());
        let (min, max) = sphere.bounds().unwrap();
        assert!((max - min - fabr_math::Vec3::splat(1.0)).length() < 1e-4);

        let quad = quad();
        assert_eq!(quad.vertices.len(), 4);
        assert_eq!(quad.indices.len(), 6);
        assert!(
            quad.vertices
                .iter()
                .all(|v| v.normal == [0.0, 0.0, 1.0] && v.pos[2] == 0.0)
        );
        assert_eq!(quad.vertices[0].uv, [0.0, 1.0]);

        let plane = plane(2.0);
        assert_eq!(plane.vertices.len(), 4);
        assert_eq!(plane.indices.len(), 6);
        assert!(plane.vertices.iter().all(|v| v.normal == [0.0, 1.0, 0.0]));
    }

    #[test]
    fn merged_meshes_keep_indices_in_range() {
        let mut a = cube();
        let b = plane(1.0);
        a.merge(&b);
        assert_eq!(a.vertices.len(), 28);
        assert_eq!(a.indices.len(), 42);
        assert!(a.indices.iter().all(|&i| (i as usize) < a.vertices.len()));
    }

    #[test]
    fn apply_matrix_moves_positions_and_normals() {
        let mut moved = plane(1.0);
        moved.apply_matrix(fabr_math::Mat4::from_translation(fabr_math::Vec3::new(
            0.0, 2.0, 0.0,
        )));
        assert!(moved.vertices.iter().all(|v| (v.pos[1] - 2.0).abs() < 1e-4));

        let mut rotated = plane(1.0);
        rotated.apply_matrix(fabr_math::Mat4::from_quat(
            fabr_math::Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        ));
        assert!(rotated.vertices.iter().all(|v| v.normal[2].abs() > 0.99));
    }

    #[test]
    fn default_material_matches_unity_defaults() {
        let m = Material::default();
        assert_eq!(m.shader, ShaderKind::Pbr);
        assert_eq!(m.base_color, [0.85, 0.85, 0.88, 1.0]);
        assert!(m.metallic >= 0.0 && m.metallic <= 1.0);
        assert!(m.roughness > 0.0 && m.roughness <= 1.0);
        assert!(m.texture.is_none());
    }
}
