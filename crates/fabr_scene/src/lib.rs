//! Scene document for Fabr: `GameObject`s, components, RON serialization and undo.

pub mod binary;
pub mod components;
pub mod document;
pub mod prefab;
pub mod undo;

pub use components::{
    AudioListener, AudioSource, BoxCollider, Camera, Light, LightKind, Material, MeshKind,
    MeshRenderer, MeshSource, Rigidbody, ScriptComponent, ShaderKind, SphereCollider,
    SpriteRenderer, Transform,
};
pub use document::{Component, ComponentKind, FromComponent, GameObject, ObjectId, Scene};
pub use prefab::Prefab;
pub use undo::UndoStack;

#[cfg(test)]
mod tests {
    use super::*;
    use fabr_math::Vec3;

    #[test]
    fn default_scene_has_expected_objects() {
        let scene = Scene::editor_default();
        let names: Vec<&str> = scene.objects.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(
            names,
            ["Main Camera", "Directional Light", "Cube", "Ground"]
        );
        let cube = scene.objects.iter().find(|o| o.name == "Cube").unwrap();
        assert!(cube.get::<MeshRenderer>().is_some());
    }

    #[test]
    fn transform_composition_follows_parent() {
        let mut scene = Scene::new("t");
        let parent = scene.create_object("Parent", None);
        let child = scene.create_object("Child", Some(parent));
        scene.object_mut(parent).unwrap().transform_mut().position = Vec3::new(1.0, 2.0, 3.0);
        scene.object_mut(child).unwrap().transform_mut().position = Vec3::new(0.5, 0.0, 0.0);
        let m = scene.world_matrix(child);
        let origin = m.transform_point3(Vec3::ZERO);
        assert!((origin - Vec3::new(1.5, 2.0, 3.0)).length() < 1e-5);
    }

    #[test]
    fn removal_takes_children_with_it() {
        let mut scene = Scene::new("t");
        let parent = scene.create_object("Parent", None);
        let child = scene.create_object("Child", Some(parent));
        let other = scene.create_object("Other", None);
        assert!(scene.remove_object(parent));
        assert_eq!(scene.objects.len(), 1);
        assert!(scene.contains(other));
        assert!(!scene.contains(child));
        assert!(!scene.remove_object(child));
    }

    #[test]
    fn components_add_replace_and_remove() {
        let mut scene = Scene::new("t");
        let id = scene.create_object("Box", None);
        let obj = scene.object_mut(id).unwrap();
        assert!(obj.has(ComponentKind::Transform));
        assert!(!obj.has(ComponentKind::MeshRenderer));
        obj.add_component(Component::MeshRenderer(MeshRenderer::default()));
        obj.add_component(Component::Camera(Camera::default()));
        assert!(obj.get::<MeshRenderer>().is_some());
        assert!(obj.get::<Camera>().is_some());
        assert!(!obj.remove_component(ComponentKind::Transform));
        assert!(obj.remove_component(ComponentKind::MeshRenderer));
        assert!(!obj.has(ComponentKind::MeshRenderer));
    }

    #[test]
    fn scene_round_trips_through_ron() {
        let scene = Scene::editor_default();
        let text = scene.to_ron_string().unwrap();
        let back = Scene::from_ron_str(&text).unwrap();
        assert_eq!(scene, back);
        assert_eq!(back.next_id, scene.next_id);
    }

    #[test]
    fn saved_scene_keeps_world_transforms() {
        let mut scene = Scene::editor_default();
        let cube = scene.objects.iter().find(|o| o.name == "Cube").unwrap().id;
        scene.object_mut(cube).unwrap().transform_mut().rotation =
            fabr_math::Quat::from_rotation_y(0.7);
        let text = scene.to_ron_string().unwrap();
        let back = Scene::from_ron_str(&text).unwrap();
        assert!(
            (scene.world_matrix(cube) - back.world_matrix(cube))
                .to_cols_array()
                .iter()
                .all(|v| v.abs() < 1e-6)
        );
    }

    #[test]
    fn save_and_load_file_roundtrip() {
        let path = std::env::temp_dir().join(format!("fabr-scene-{}.ember", std::process::id()));
        let scene = Scene::editor_default();
        scene.save(&path).unwrap();
        let back = Scene::load(&path).unwrap();
        assert_eq!(scene, back);
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(text.contains("Cube"));
        assert!(text.contains("MeshRenderer"));
    }

    #[test]
    fn undo_redo_restores_object_graph() {
        let mut scene = Scene::new("t");
        let mut undo = UndoStack::default();
        let before = scene.clone();
        let cube = scene.create_object("Cube", None);
        undo.push(before, &scene);
        assert!(undo.can_undo());
        assert!(undo.undo(&mut scene));
        assert!(!scene.contains(cube));
        assert!(!undo.can_undo());
        assert!(undo.can_redo());
        assert!(undo.redo(&mut scene));
        assert!(scene.contains(cube));
        assert!(!undo.can_redo());
    }

    #[test]
    fn undo_push_ignores_noop_edits_and_clears_redo() {
        let mut scene = Scene::new("t");
        let mut undo = UndoStack::new(2);
        undo.push(scene.clone(), &scene);
        assert!(!undo.can_undo());

        let a = scene.clone();
        scene.create_object("A", None);
        undo.push(a, &scene);

        let b = scene.clone();
        scene.create_object("B", None);
        undo.push(b, &scene);

        assert!(undo.undo(&mut scene));
        assert!(undo.can_redo());
        let c = scene.clone();
        scene.create_object("C", None);
        undo.push(c, &scene);
        assert!(!undo.can_redo());

        let d = scene.clone();
        scene.create_object("D", None);
        undo.push(d, &scene);
        assert!(undo.undo(&mut scene));
        assert!(undo.can_undo());
        assert!(undo.undo(&mut scene));
        assert!(!undo.can_undo());
    }

    #[test]
    fn inactive_parent_hides_child() {
        let mut scene = Scene::new("t");
        let parent = scene.create_object("Parent", None);
        let child = scene.create_object("Child", Some(parent));
        assert!(scene.active_in_hierarchy(child));
        scene.object_mut(parent).unwrap().active = false;
        assert!(!scene.active_in_hierarchy(child));
    }
    fn every_component_camera() -> Camera {
        Camera {
            field_of_view: 75.0,
            near_clip: 0.1,
            far_clip: 500.0,
            orthographic: true,
            orthographic_size: 12.0,
        }
    }

    fn full_scene() -> Scene {
        let mut scene = Scene::new("full");
        let root = scene.create_object("Root", None);
        let child = scene.create_object("Child \u{e9}", Some(root));
        {
            let obj = scene.object_mut(root).unwrap();
            obj.add_component(Component::Camera(every_component_camera()));
            obj.add_component(Component::Light(Light {
                kind: LightKind::Point,
                color: [0.2, 0.4, 0.6],
                intensity: 2.5,
            }));
            obj.add_component(Component::AudioListener(AudioListener));
            obj.add_component(Component::AudioSource(AudioSource {
                clip: Some("assets/audio/tone.wav".into()),
                volume: 0.7,
                looping: true,
                play_on_awake: false,
            }));
            obj.add_component(Component::Rigidbody(Rigidbody {
                use_gravity: false,
                is_kinematic: true,
                mass: 3.0,
                velocity: Vec3::new(1.0, 2.0, 3.0),
            }));
            obj.add_component(Component::BoxCollider(BoxCollider {
                size: Vec3::new(1.0, 2.0, 3.0),
                is_trigger: true,
            }));
            obj.add_component(Component::SphereCollider(SphereCollider {
                radius: 2.0,
                is_trigger: false,
            }));
            obj.add_component(Component::Script(ScriptComponent {
                script: "assets/scripts/spin.lua".into(),
            }));
            obj.add_component(Component::SpriteRenderer(SpriteRenderer {
                texture: "assets/textures/checker.png".into(),
                color: [0.1, 0.2, 0.3, 0.4],
                size: fabr_math::Vec2::new(3.0, 4.0),
            }));
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Asset("assets/models/crate.glb".into()),
                material: Material {
                    shader: ShaderKind::Unlit,
                    base_color: [0.5, 0.6, 0.7, 1.0],
                    metallic: 0.2,
                    roughness: 0.8,
                    texture: Some("assets/textures/checker.png".into()),
                },
            }));
            obj.transform_mut().position = Vec3::new(1.5, -2.0, 3.25);
            obj.transform_mut()
                .set_euler_degrees(Vec3::new(10.0, 20.0, 30.0));
            obj.transform_mut().scale = Vec3::new(2.0, 2.0, 2.0);
        }
        {
            let obj = scene.object_mut(child).unwrap();
            obj.active = false;
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Primitive(MeshKind::Sphere),
                material: Material {
                    texture: None,
                    ..Material::default()
                },
            }));
        }
        scene
    }

    #[test]
    fn binary_round_trips_every_component() {
        let scene = full_scene();
        let bytes = scene.to_binary();
        assert!(binary::is_binary(&bytes));
        let back = Scene::from_binary(&bytes).unwrap();
        assert_eq!(back, scene);
    }

    #[test]
    fn binary_round_trips_default_and_empty_scenes() {
        for scene in [Scene::editor_default(), Scene::new("empty")] {
            let back = Scene::from_binary(&scene.to_binary()).unwrap();
            assert_eq!(back, scene);
        }
    }

    #[test]
    fn binary_scene_is_compact_and_auto_detected() {
        let mut scene = Scene::new("many");
        for i in 0..300 {
            let id = scene.create_object(format!("Cube{i}"), None);
            scene
                .object_mut(id)
                .unwrap()
                .add_component(Component::MeshRenderer(MeshRenderer::default()));
        }
        let text = scene.to_ron_string().unwrap();
        let bytes = scene.to_binary();
        assert!(
            bytes.len() * 2 < text.len(),
            "binary {} bytes vs text {} bytes",
            bytes.len(),
            text.len()
        );
        let path = std::env::temp_dir().join(format!("fabr-bin-{}.ember", std::process::id()));
        scene.save_binary(&path).unwrap();
        assert!(binary::is_binary(&std::fs::read(&path).unwrap()));
        let back = Scene::load(&path).unwrap();
        assert_eq!(back, scene);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn binary_varint_rejects_tenth_byte_overflow() {
        let base = Scene::new("a").to_binary();
        assert_eq!(base.len(), 24, "empty scene layout");
        let mut overflow = base[..22].to_vec();
        overflow.extend_from_slice(&[0x80; 9]);
        overflow.push(0x02);
        overflow.extend_from_slice(&base[23..]);
        assert!(Scene::from_binary(&overflow).is_err());
        let mut valid = base[..22].to_vec();
        valid.extend_from_slice(&[0x80; 9]);
        valid.push(0x01);
        valid.extend_from_slice(&base[23..]);
        let scene = Scene::from_binary(&valid).unwrap();
        assert_eq!(scene.next_id, 1 << 63);
    }

    #[test]
    fn binary_rejects_truncated_and_corrupt_input() {
        let bytes = full_scene().to_binary();
        assert!(Scene::from_binary(&bytes[..bytes.len() - 3]).is_err());
        let mut bad = bytes.clone();
        bad.extend_from_slice(&[1, 2, 3]);
        assert!(Scene::from_binary(&bad).is_err());
        assert!(Scene::from_binary(b"not a scene").is_err());
        let mut wrong_version = bytes.clone();
        wrong_version[8] = 99;
        assert!(Scene::from_binary(&wrong_version).is_err());
    }

    #[test]
    fn load_reports_truncated_binary_scene() {
        let bytes = full_scene().to_binary();
        let dir = std::env::temp_dir().join(format!("fabr-trunc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let truncated = dir.join("truncated.ember");
        std::fs::write(&truncated, &bytes[..5]).unwrap();
        let err = Scene::load(&truncated).unwrap_err();
        assert!(err.contains("truncated binary scene header"), "{err}");
        let corrupt = dir.join("corrupt.ember");
        let mut bad_magic = bytes.clone();
        bad_magic[7] = b'X';
        std::fs::write(&corrupt, &bad_magic).unwrap();
        let err = Scene::load(&corrupt).unwrap_err();
        assert!(err.contains("truncated binary scene header"), "{err}");
        let text = dir.join("scene.ember");
        std::fs::write(&text, full_scene().to_ron_string().unwrap()).unwrap();
        assert_eq!(Scene::load(&text).unwrap(), full_scene());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
