//! Scene document for Fabr: `GameObject`s, components, RON serialization and undo.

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
}
