//! Prefabs: saved `GameObject` subtrees that can be instantiated into a scene.

use std::path::Path;

use fabr_math::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::document::{GameObject, ObjectId, Scene};

/// Unity: Prefab asset. `objects[0]` is the root; parents reference prefab-local ids.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Prefab {
    pub name: String,
    pub objects: Vec<GameObject>,
}

impl Prefab {
    /// Captures `root` and all of its descendants from `scene`.
    pub fn from_scene(scene: &Scene, root: ObjectId) -> Option<Self> {
        let root_obj = scene.object(root)?;
        let mut objects = vec![root_obj.clone()];
        let mut i = 0;
        while i < objects.len() {
            let parent = objects[i].id;
            for child in scene.objects.iter().filter(|o| o.parent == Some(parent)) {
                if !objects.iter().any(|o| o.id == child.id) {
                    objects.push(child.clone());
                }
            }
            i += 1;
        }
        Some(Self {
            name: root_obj.name.clone(),
            objects,
        })
    }

    pub fn root(&self) -> Option<&GameObject> {
        self.objects.first()
    }

    pub fn to_ron_string(&self) -> Result<String, String> {
        let config = ron::ser::PrettyConfig::default();
        ron::ser::to_string_pretty(self, config).map_err(|e| format!("serialize prefab: {e}"))
    }

    pub fn from_ron_str(text: &str) -> Result<Self, String> {
        ron::from_str(text).map_err(|e| format!("parse prefab: {e}"))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_ron_string()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        std::fs::write(path, text).map_err(|e| format!("write {}: {e}", path.display()))
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text =
            std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        Self::from_ron_str(&text)
    }
}

impl Scene {
    /// Unity: `Object.Instantiate(prefab)`. Adds a copy of the prefab subtree at the scene
    /// root and returns the new root id.
    pub fn instantiate(&mut self, prefab: &Prefab) -> Option<ObjectId> {
        let root_id = prefab.objects.first()?.id;
        let mut map = std::collections::HashMap::new();
        for obj in &prefab.objects {
            let id = ObjectId(self.next_id);
            self.next_id += 1;
            map.insert(obj.id, id);
            let parent = obj.parent.and_then(|p| map.get(&p).copied());
            self.objects.push(GameObject {
                id,
                name: obj.name.clone(),
                active: obj.active,
                parent,
                components: obj.components.clone(),
            });
        }
        map.get(&root_id).copied()
    }

    /// Unity: `Object.Instantiate(prefab, position, rotation)`.
    pub fn instantiate_at(
        &mut self,
        prefab: &Prefab,
        position: Vec3,
        rotation: Quat,
    ) -> Option<ObjectId> {
        let root = self.instantiate(prefab)?;
        if let Some(obj) = self.object_mut(root) {
            let t = obj.transform_mut();
            t.position = position;
            t.rotation = rotation;
        }
        Some(root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Material, MeshKind, MeshRenderer, MeshSource};
    use crate::document::Component;

    fn sample_scene() -> Scene {
        let mut scene = Scene::new("prefab_test");
        let root = scene.create_object("Crate", None);
        {
            let obj = scene.object_mut(root).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Primitive(MeshKind::Cube),
                material: Material::default(),
            }));
            obj.transform_mut().position = Vec3::new(1.0, 2.0, 3.0);
        }
        let child = scene.create_object("Lid", Some(root));
        scene.object_mut(child).unwrap().transform_mut().position = Vec3::new(0.0, 0.6, 0.0);
        scene
    }

    #[test]
    fn prefab_captures_root_and_descendants() {
        let scene = sample_scene();
        let root = scene.objects[0].id;
        let prefab = Prefab::from_scene(&scene, root).unwrap();
        assert_eq!(prefab.name, "Crate");
        assert_eq!(prefab.objects.len(), 2);
        assert_eq!(prefab.objects[1].name, "Lid");
        assert_eq!(prefab.objects[1].parent, Some(root));
        assert!(prefab.objects[0].get::<MeshRenderer>().is_some());
        assert!(Prefab::from_scene(&scene, ObjectId(999)).is_none());
    }

    #[test]
    fn prefab_round_trips_through_ron_file() {
        let scene = sample_scene();
        let prefab = Prefab::from_scene(&scene, scene.objects[0].id).unwrap();
        let dir = std::env::temp_dir().join(format!("fabr-prefab-{}", std::process::id()));
        let path = dir.join("crate.prefab");
        prefab.save(&path).unwrap();
        let back = Prefab::load(&path).unwrap();
        assert_eq!(prefab, back);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn instantiate_clones_hierarchy_with_new_ids() {
        let mut scene = sample_scene();
        let prefab = Prefab::from_scene(&scene, scene.objects[0].id).unwrap();
        let before = scene.objects.len();
        let new_root = scene.instantiate(&prefab).unwrap();
        assert_eq!(scene.objects.len(), before + 2);
        assert_ne!(new_root, scene.objects[0].id);
        let root = scene.object(new_root).unwrap();
        assert_eq!(root.name, "Crate");
        assert_eq!(root.transform().position, Vec3::new(1.0, 2.0, 3.0));
        assert!(root.get::<MeshRenderer>().is_some());
        let children = scene.children(Some(new_root));
        assert_eq!(children.len(), 1);
        let lid = scene.object(children[0]).unwrap();
        assert_eq!(lid.name, "Lid");
        assert_eq!(lid.transform().position, Vec3::new(0.0, 0.6, 0.0));
        // Original untouched.
        assert_eq!(scene.children(Some(scene.objects[0].id)).len(), 1);
    }

    #[test]
    fn instantiate_at_sets_root_transform() {
        let mut scene = sample_scene();
        let prefab = Prefab::from_scene(&scene, scene.objects[0].id).unwrap();
        let rotation = Quat::from_rotation_y(0.5);
        let root = scene
            .instantiate_at(&prefab, Vec3::new(5.0, 0.0, -2.0), rotation)
            .unwrap();
        let t = scene.object(root).unwrap().transform();
        assert_eq!(t.position, Vec3::new(5.0, 0.0, -2.0));
        assert_eq!(t.rotation, rotation);
    }
}
