//! Scene document: a flat list of game objects with stable ids and typed components.

use std::path::Path;

use fabr_math::Mat4;
use serde::{Deserialize, Serialize};

use crate::components::{
    AudioListener, AudioSource, BoxCollider, Camera, Light, MeshRenderer, Rigidbody,
    ScriptComponent, SphereCollider, SpriteRenderer, Transform,
};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(transparent)]
pub struct ObjectId(pub u64);

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComponentKind {
    Transform,
    MeshRenderer,
    Camera,
    Light,
    Script,
    Rigidbody,
    BoxCollider,
    SphereCollider,
    AudioSource,
    AudioListener,
    SpriteRenderer,
}

impl ComponentKind {
    pub const ADDABLE: [ComponentKind; 10] = [
        ComponentKind::MeshRenderer,
        ComponentKind::Camera,
        ComponentKind::Light,
        ComponentKind::Script,
        ComponentKind::Rigidbody,
        ComponentKind::BoxCollider,
        ComponentKind::SphereCollider,
        ComponentKind::AudioSource,
        ComponentKind::AudioListener,
        ComponentKind::SpriteRenderer,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ComponentKind::Transform => "Transform",
            ComponentKind::MeshRenderer => "Mesh Renderer",
            ComponentKind::Camera => "Camera",
            ComponentKind::Light => "Light",
            ComponentKind::Script => "Script",
            ComponentKind::Rigidbody => "Rigidbody",
            ComponentKind::BoxCollider => "Box Collider",
            ComponentKind::SphereCollider => "Sphere Collider",
            ComponentKind::AudioSource => "Audio Source",
            ComponentKind::AudioListener => "Audio Listener",
            ComponentKind::SpriteRenderer => "Sprite Renderer",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Component {
    Transform(Transform),
    MeshRenderer(MeshRenderer),
    Camera(Camera),
    Light(Light),
    Script(ScriptComponent),
    Rigidbody(Rigidbody),
    BoxCollider(BoxCollider),
    SphereCollider(SphereCollider),
    AudioSource(AudioSource),
    AudioListener(AudioListener),
    SpriteRenderer(SpriteRenderer),
}

impl Component {
    pub fn kind(&self) -> ComponentKind {
        match self {
            Component::Transform(_) => ComponentKind::Transform,
            Component::MeshRenderer(_) => ComponentKind::MeshRenderer,
            Component::Camera(_) => ComponentKind::Camera,
            Component::Light(_) => ComponentKind::Light,
            Component::Script(_) => ComponentKind::Script,
            Component::Rigidbody(_) => ComponentKind::Rigidbody,
            Component::BoxCollider(_) => ComponentKind::BoxCollider,
            Component::SphereCollider(_) => ComponentKind::SphereCollider,
            Component::AudioSource(_) => ComponentKind::AudioSource,
            Component::AudioListener(_) => ComponentKind::AudioListener,
            Component::SpriteRenderer(_) => ComponentKind::SpriteRenderer,
        }
    }

    pub fn default_of(kind: ComponentKind) -> Self {
        match kind {
            ComponentKind::Transform => Component::Transform(Transform::default()),
            ComponentKind::MeshRenderer => Component::MeshRenderer(MeshRenderer::default()),
            ComponentKind::Camera => Component::Camera(Camera::default()),
            ComponentKind::Light => Component::Light(Light::default()),
            ComponentKind::Script => Component::Script(ScriptComponent {
                script: String::new(),
            }),
            ComponentKind::Rigidbody => Component::Rigidbody(Rigidbody::default()),
            ComponentKind::BoxCollider => Component::BoxCollider(BoxCollider::default()),
            ComponentKind::SphereCollider => Component::SphereCollider(SphereCollider::default()),
            ComponentKind::AudioSource => Component::AudioSource(AudioSource::default()),
            ComponentKind::AudioListener => Component::AudioListener(AudioListener),
            ComponentKind::SpriteRenderer => Component::SpriteRenderer(SpriteRenderer::default()),
        }
    }
}

/// Unity: `GameObject`. A named node in the scene with a Transform and optional components.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GameObject {
    pub id: ObjectId,
    pub name: String,
    pub active: bool,
    pub parent: Option<ObjectId>,
    pub components: Vec<Component>,
}

impl GameObject {
    /// Unity: GameObject.transform.
    pub fn transform(&self) -> &Transform {
        self.components
            .iter()
            .find_map(|c| match c {
                Component::Transform(t) => Some(t),
                _ => None,
            })
            .expect("game object always has a transform")
    }

    pub fn transform_mut(&mut self) -> &mut Transform {
        self.components
            .iter_mut()
            .find_map(|c| match c {
                Component::Transform(t) => Some(t),
                _ => None,
            })
            .expect("game object always has a transform")
    }

    pub fn get<T: FromComponent>(&self) -> Option<&T> {
        self.components.iter().find_map(T::from_component)
    }

    pub fn get_mut<T: FromComponent>(&mut self) -> Option<&mut T> {
        self.components.iter_mut().find_map(T::from_component_mut)
    }

    pub fn has(&self, kind: ComponentKind) -> bool {
        self.components.iter().any(|c| c.kind() == kind)
    }

    /// Unity: GameObject.AddComponent<T>().
    pub fn add_component(&mut self, component: Component) {
        let kind = component.kind();
        if kind == ComponentKind::Transform {
            return;
        }
        if self.has(kind) {
            if let Some(existing) = self.components.iter_mut().find(|c| c.kind() == kind) {
                *existing = component;
            }
            return;
        }
        self.components.push(component);
    }

    /// Unity: Object.DestroyImmediate for a single component. Transform cannot be removed.
    pub fn remove_component(&mut self, kind: ComponentKind) -> bool {
        if kind == ComponentKind::Transform {
            return false;
        }
        let before = self.components.len();
        self.components.retain(|c| c.kind() != kind);
        self.components.len() != before
    }
}

/// Converts between a concrete component type and a [`Component`] variant.
pub trait FromComponent: Sized {
    fn from_component(component: &Component) -> Option<&Self>;
    fn from_component_mut(component: &mut Component) -> Option<&mut Self>;
}

impl FromComponent for Transform {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::Transform(t) => Some(t),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::Transform(t) => Some(t),
            _ => None,
        }
    }
}

impl FromComponent for MeshRenderer {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::MeshRenderer(m) => Some(m),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::MeshRenderer(m) => Some(m),
            _ => None,
        }
    }
}

impl FromComponent for Camera {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::Camera(c) => Some(c),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::Camera(c) => Some(c),
            _ => None,
        }
    }
}

impl FromComponent for Rigidbody {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::Rigidbody(r) => Some(r),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::Rigidbody(r) => Some(r),
            _ => None,
        }
    }
}

impl FromComponent for BoxCollider {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::BoxCollider(c) => Some(c),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::BoxCollider(c) => Some(c),
            _ => None,
        }
    }
}

impl FromComponent for SphereCollider {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::SphereCollider(c) => Some(c),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::SphereCollider(c) => Some(c),
            _ => None,
        }
    }
}

impl FromComponent for AudioSource {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::AudioSource(a) => Some(a),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::AudioSource(a) => Some(a),
            _ => None,
        }
    }
}

impl FromComponent for AudioListener {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::AudioListener(a) => Some(a),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::AudioListener(a) => Some(a),
            _ => None,
        }
    }
}

impl FromComponent for SpriteRenderer {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::SpriteRenderer(s) => Some(s),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::SpriteRenderer(s) => Some(s),
            _ => None,
        }
    }
}

impl FromComponent for ScriptComponent {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::Script(s) => Some(s),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::Script(s) => Some(s),
            _ => None,
        }
    }
}

impl FromComponent for Light {
    fn from_component(component: &Component) -> Option<&Self> {
        match component {
            Component::Light(l) => Some(l),
            _ => None,
        }
    }
    fn from_component_mut(component: &mut Component) -> Option<&mut Self> {
        match component {
            Component::Light(l) => Some(l),
            _ => None,
        }
    }
}

/// Unity: Scene. Single source of truth for the editor and the runtime.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Scene {
    pub name: String,
    pub next_id: u64,
    pub objects: Vec<GameObject>,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new("Untitled")
    }
}

impl Scene {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            next_id: 1,
            objects: Vec::new(),
        }
    }

    pub fn create_object(&mut self, name: impl Into<String>, parent: Option<ObjectId>) -> ObjectId {
        let id = ObjectId(self.next_id);
        self.next_id += 1;
        let parent = parent.filter(|p| self.contains(*p));
        self.objects.push(GameObject {
            id,
            name: name.into(),
            active: true,
            parent,
            components: vec![Component::Transform(Transform::default())],
        });
        id
    }

    pub fn contains(&self, id: ObjectId) -> bool {
        self.objects.iter().any(|o| o.id == id)
    }

    pub fn object(&self, id: ObjectId) -> Option<&GameObject> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn object_mut(&mut self, id: ObjectId) -> Option<&mut GameObject> {
        self.objects.iter_mut().find(|o| o.id == id)
    }

    /// Unity: Object.Destroy. Children are destroyed with their parent.
    pub fn remove_object(&mut self, id: ObjectId) -> bool {
        if !self.contains(id) {
            return false;
        }
        let mut doomed = vec![id];
        let mut i = 0;
        while i < doomed.len() {
            let parent = doomed[i];
            for child in self.objects.iter().filter(|o| o.parent == Some(parent)) {
                if !doomed.contains(&child.id) {
                    doomed.push(child.id);
                }
            }
            i += 1;
        }
        self.objects.retain(|o| !doomed.contains(&o.id));
        true
    }

    pub fn children(&self, parent: Option<ObjectId>) -> Vec<ObjectId> {
        self.objects
            .iter()
            .filter(|o| o.parent == parent)
            .map(|o| o.id)
            .collect()
    }

    pub fn roots(&self) -> Vec<ObjectId> {
        self.children(None)
    }

    /// True when the object and every ancestor is active.
    pub fn active_in_hierarchy(&self, id: ObjectId) -> bool {
        let mut cursor = Some(id);
        let mut depth = 0;
        while let Some(id) = cursor {
            let Some(obj) = self.object(id) else {
                return false;
            };
            if !obj.active {
                return false;
            }
            cursor = obj.parent;
            depth += 1;
            if depth > 256 {
                return false;
            }
        }
        true
    }

    pub fn local_matrix(&self, id: ObjectId) -> Mat4 {
        self.object(id)
            .map(|o| o.transform().local_matrix())
            .unwrap_or(Mat4::IDENTITY)
    }

    pub fn world_matrix(&self, id: ObjectId) -> Mat4 {
        let mut chain = Vec::new();
        let mut cursor = Some(id);
        while let Some(current) = cursor {
            let Some(obj) = self.object(current) else {
                break;
            };
            chain.push(obj.transform().local_matrix());
            cursor = obj.parent;
            if chain.len() > 256 {
                break;
            }
        }
        let mut matrix = Mat4::IDENTITY;
        for local in chain.iter().rev() {
            matrix *= *local;
        }
        matrix
    }

    pub fn to_ron_string(&self) -> Result<String, String> {
        let config = ron::ser::PrettyConfig::default();
        ron::ser::to_string_pretty(self, config).map_err(|e| format!("serialize scene: {e}"))
    }

    pub fn from_ron_str(text: &str) -> Result<Self, String> {
        ron::from_str(text).map_err(|e| format!("parse scene: {e}"))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_ron_string()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        std::fs::write(path, text).map_err(|e| format!("write {}: {e}", path.display()))
    }

    /// Loads a scene, auto-detecting the compact binary format by its `FABRSCN\0` header and
    /// falling back to RON text.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        if crate::binary::is_binary(&bytes) {
            return Self::from_binary(&bytes);
        }
        if crate::binary::is_truncated_binary(&bytes) {
            return Err(format!(
                "read {}: truncated binary scene header",
                path.display()
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|e| format!("read {}: not UTF-8: {e}", path.display()))?;
        Self::from_ron_str(&text)
    }

    /// The scene the editor opens first: a lit cube on a plane with a camera and a light.
    pub fn editor_default() -> Self {
        let mut scene = Scene::new("main");
        let camera = scene.create_object("Main Camera", None);
        if let Some(obj) = scene.object_mut(camera) {
            obj.add_component(Component::Camera(Camera::default()));
            let t = obj.transform_mut();
            t.position = fabr_math::Vec3::new(0.0, 1.6, -5.0);
            t.set_euler_degrees(fabr_math::Vec3::new(10.0, 0.0, 0.0));
        }
        let light = scene.create_object("Directional Light", None);
        if let Some(obj) = scene.object_mut(light) {
            obj.add_component(Component::Light(Light::default()));
            obj.transform_mut()
                .set_euler_degrees(fabr_math::Vec3::new(50.0, -30.0, 0.0));
        }
        let cube = scene.create_object("Cube", None);
        if let Some(obj) = scene.object_mut(cube) {
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: crate::components::MeshSource::Primitive(crate::components::MeshKind::Cube),
                material: crate::components::Material {
                    base_color: [0.91, 0.45, 0.23, 1.0],
                    ..Default::default()
                },
            }));
        }
        let ground = scene.create_object("Ground", None);
        if let Some(obj) = scene.object_mut(ground) {
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: crate::components::MeshSource::Primitive(crate::components::MeshKind::Plane),
                material: crate::components::Material {
                    base_color: [0.2, 0.22, 0.26, 1.0],
                    roughness: 0.9,
                    ..Default::default()
                },
            }));
            let t = obj.transform_mut();
            t.position = fabr_math::Vec3::new(0.0, -0.5, 0.0);
            t.scale = fabr_math::Vec3::new(2.5, 1.0, 2.5);
        }
        scene
    }
}
