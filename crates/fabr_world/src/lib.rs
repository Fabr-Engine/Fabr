//! Runtime world: object handles over type-erased component columns, snapshot/restore.

use std::any::{Any, TypeId};
use std::collections::HashMap;

use fabr_core::{Handle, Slab};
use fabr_math::{Mat4, Quat, Vec3};
use fabr_scene::{
    AudioListener, AudioSource, BoxCollider, Camera, Component as SceneComponent, Light,
    MeshRenderer, ObjectId, Rigidbody, Scene, ScriptComponent, SphereCollider, SpriteRenderer,
    Transform,
};

/// Marker for component types stored in the world's `SoA` columns.
pub trait Component: Clone + Send + Sync + 'static {
    const NAME: &'static str;
}

impl Component for Transform {
    const NAME: &'static str = "Transform";
}
impl Component for MeshRenderer {
    const NAME: &'static str = "MeshRenderer";
}
impl Component for Camera {
    const NAME: &'static str = "Camera";
}
impl Component for Light {
    const NAME: &'static str = "Light";
}
impl Component for Rigidbody {
    const NAME: &'static str = "Rigidbody";
}
impl Component for BoxCollider {
    const NAME: &'static str = "BoxCollider";
}
impl Component for SphereCollider {
    const NAME: &'static str = "SphereCollider";
}
impl Component for AudioSource {
    const NAME: &'static str = "AudioSource";
}
impl Component for AudioListener {
    const NAME: &'static str = "AudioListener";
}
impl Component for SpriteRenderer {
    const NAME: &'static str = "SpriteRenderer";
}
impl Component for ScriptComponent {
    const NAME: &'static str = "Script";
}

#[derive(Clone, Debug)]
pub struct WorldObject {
    pub name: String,
    pub active: bool,
    pub parent: Option<Handle<WorldObject>>,
    pub source: Option<ObjectId>,
    /// Runtime physics layer (0 by default); queries filter with a bit mask. Not persisted
    /// in scene documents yet.
    pub layer: u32,
    /// Unity: `Object.DontDestroyOnLoad` — kept when another scene is loaded.
    pub dont_destroy: bool,
}

trait Column: Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn clone_box(&self) -> Box<dyn Column>;
    fn ensure_row(&mut self, index: usize);
    fn clear_row(&mut self, index: usize);
    fn copy_row(&mut self, from: usize, to: usize);
}

struct ColumnVec<T> {
    rows: Vec<Option<T>>,
}

impl<T: Clone + Send + Sync + 'static> Column for ColumnVec<T> {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn clone_box(&self) -> Box<dyn Column> {
        Box::new(Self {
            rows: self.rows.clone(),
        })
    }
    fn ensure_row(&mut self, index: usize) {
        if self.rows.len() <= index {
            self.rows.resize(index + 1, None);
        }
    }
    fn clear_row(&mut self, index: usize) {
        if let Some(row) = self.rows.get_mut(index) {
            *row = None;
        }
    }
    fn copy_row(&mut self, from: usize, to: usize) {
        let value = self.rows.get(from).cloned().flatten();
        if self.rows.len() <= to {
            self.rows.resize(to + 1, None);
        }
        self.rows[to] = value;
    }
}

/// Runtime instantiation of a scene. Columns are dense vectors of `Option<T>` aligned with
/// the object slab index, keyed by `TypeId`; cloning the world is a snapshot.
pub struct World {
    objects: Slab<WorldObject>,
    children: HashMap<Handle<WorldObject>, Vec<Handle<WorldObject>>>,
    columns: HashMap<TypeId, Box<dyn Column>>,
    revision: u64,
    transform_revision: u64,
}

impl Clone for World {
    fn clone(&self) -> Self {
        Self {
            objects: self.objects.clone(),
            children: self.children.clone(),
            columns: self
                .columns
                .iter()
                .map(|(id, col)| (*id, col.clone_box()))
                .collect(),
            revision: self.revision,
            transform_revision: self.transform_revision,
        }
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> Self {
        let mut world = Self {
            objects: Slab::new(),
            children: HashMap::new(),
            columns: HashMap::new(),
            revision: 0,
            transform_revision: 0,
        };
        world.ensure_column::<Transform>();
        world
    }

    fn ensure_column<T: Component>(&mut self) {
        let capacity = self.objects.len();
        self.columns.entry(TypeId::of::<T>()).or_insert_with(|| {
            Box::new(ColumnVec::<T> {
                rows: Vec::with_capacity(capacity),
            })
        });
    }

    fn column<T: Component>(&self) -> Option<&ColumnVec<T>> {
        let col = self.columns.get(&TypeId::of::<T>())?;
        col.as_any().downcast_ref::<ColumnVec<T>>()
    }

    fn column_mut<T: Component>(&mut self) -> Option<&mut ColumnVec<T>> {
        let col = self.columns.get_mut(&TypeId::of::<T>())?;
        col.as_any_mut().downcast_mut::<ColumnVec<T>>()
    }

    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// True when any object carries a component of type `T`.
    pub fn has_column<T: Component>(&self) -> bool {
        self.columns.contains_key(&TypeId::of::<T>())
    }

    /// Bumped whenever the object/component structure changes (create, destroy, add/remove
    /// component), so renderers can cache derived lists and rebuild when it moves.
    /// Bumped whenever a Transform or a hierarchy active flag may have been mutated through
    /// `get_mut`. Cheaper than `revision` for render caches: structural changes also bump it.
    pub fn transform_revision(&self) -> u64 {
        self.transform_revision
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Call after mutating hierarchy state outside `get_mut` (activation flags) so render
    /// caches and the player's render list invalidate.
    pub fn note_hierarchy_change(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.transform_revision = self.transform_revision.wrapping_add(1);
    }

    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    pub fn objects(&self) -> impl Iterator<Item = (Handle<WorldObject>, &WorldObject)> {
        self.objects.iter()
    }

    pub fn children(&self, handle: Handle<WorldObject>) -> &[Handle<WorldObject>] {
        self.children
            .get(&handle)
            .map_or(&[], |children| children.as_slice())
    }

    pub fn object(&self, handle: Handle<WorldObject>) -> Option<&WorldObject> {
        self.objects.get(handle)
    }

    pub fn object_mut(&mut self, handle: Handle<WorldObject>) -> Option<&mut WorldObject> {
        self.objects.get_mut(handle)
    }

    pub fn create_object(
        &mut self,
        name: impl Into<String>,
        parent: Option<Handle<WorldObject>>,
    ) -> Handle<WorldObject> {
        self.ensure_column::<Transform>();
        let parent = parent.filter(|p| self.objects.contains(*p));
        let handle = self.objects.insert(WorldObject {
            name: name.into(),
            active: true,
            parent,
            source: None,
            layer: 0,
            dont_destroy: false,
        });
        if let Some(parent) = parent {
            self.children.entry(parent).or_default().push(handle);
        }
        let index = handle.index() as usize;
        for col in self.columns.values_mut() {
            col.ensure_row(index);
        }
        if let Some(col) = self.column_mut::<Transform>() {
            col.rows[index] = Some(Transform::default());
        }
        self.revision = self.revision.wrapping_add(1);
        self.transform_revision = self.transform_revision.wrapping_add(1);
        handle
    }

    /// Destroys the object and its children, like Unity's `Object.Destroy` on a hierarchy.
    pub fn destroy(&mut self, handle: Handle<WorldObject>) -> bool {
        let Some(parent) = self.objects.get(handle).map(|o| o.parent) else {
            return false;
        };
        let children = self.children.remove(&handle).unwrap_or_default();
        for child in children {
            self.destroy(child);
        }
        if let Some(parent) = parent
            && let Some(siblings) = self.children.get_mut(&parent)
            && let Some(pos) = siblings.iter().position(|h| *h == handle)
        {
            siblings.swap_remove(pos);
        }
        let index = handle.index() as usize;
        for col in self.columns.values_mut() {
            col.clear_row(index);
        }
        let removed = self.objects.remove(handle).is_some();
        if removed {
            self.revision = self.revision.wrapping_add(1);
            self.transform_revision = self.transform_revision.wrapping_add(1);
        }
        removed
    }

    pub fn add_component<T: Component>(&mut self, handle: Handle<WorldObject>, value: T) -> bool {
        if !self.objects.contains(handle) {
            return false;
        }
        self.ensure_column::<T>();
        let index = handle.index() as usize;
        if let Some(col) = self.columns.get_mut(&TypeId::of::<T>()) {
            col.ensure_row(index);
        }
        if let Some(col) = self.column_mut::<T>() {
            col.rows[index] = Some(value);
            self.revision = self.revision.wrapping_add(1);
            self.transform_revision = self.transform_revision.wrapping_add(1);
            true
        } else {
            false
        }
    }

    pub fn remove_component<T: Component>(&mut self, handle: Handle<WorldObject>) -> Option<T> {
        let index = handle.index() as usize;
        let col = self.column_mut::<T>()?;
        let removed = col.rows.get_mut(index)?.take();
        if removed.is_some() {
            self.revision = self.revision.wrapping_add(1);
            self.transform_revision = self.transform_revision.wrapping_add(1);
        }
        removed
    }

    pub fn get<T: Component>(&self, handle: Handle<WorldObject>) -> Option<&T> {
        self.column::<T>()?
            .rows
            .get(handle.index() as usize)?
            .as_ref()
    }

    pub fn get_mut<T: Component>(&mut self, handle: Handle<WorldObject>) -> Option<&mut T> {
        if TypeId::of::<T>() == TypeId::of::<Transform>()
            || TypeId::of::<T>() == TypeId::of::<WorldObject>()
        {
            self.transform_revision = self.transform_revision.wrapping_add(1);
        }
        self.column_mut::<T>()?
            .rows
            .get_mut(handle.index() as usize)?
            .as_mut()
    }

    pub fn has<T: Component>(&self, handle: Handle<WorldObject>) -> bool {
        self.get::<T>(handle).is_some()
    }

    pub fn world_matrix(&self, handle: Handle<WorldObject>) -> Mat4 {
        if self
            .objects
            .get(handle)
            .is_some_and(|obj| obj.parent.is_none())
        {
            return self
                .get::<Transform>(handle)
                .map(Transform::local_matrix)
                .unwrap_or(Mat4::IDENTITY);
        }
        let mut chain = Vec::new();
        let mut cursor = Some(handle);
        while let Some(current) = cursor {
            let Some(obj) = self.objects.get(current) else {
                break;
            };
            chain.push(
                self.get::<Transform>(current)
                    .map(Transform::local_matrix)
                    .unwrap_or(Mat4::IDENTITY),
            );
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

    /// Builds a runtime world from a scene document, preserving hierarchy and components.
    pub fn from_scene(scene: &Scene) -> (Self, HashMap<ObjectId, Handle<WorldObject>>) {
        let mut world = Self::new();
        let mut map: HashMap<ObjectId, Handle<WorldObject>> = HashMap::new();
        // Objects may list children before parents; instantiate in passes until stable.
        let mut pending: Vec<&fabr_scene::GameObject> = scene.objects.iter().collect();
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|obj| {
                let parent_ready = match obj.parent {
                    None => true,
                    Some(p) => map.contains_key(&p),
                };
                if !parent_ready {
                    return true;
                }
                let parent = obj.parent.and_then(|p| map.get(&p).copied());
                let handle = world.create_object(obj.name.clone(), parent);
                if let Some(w) = world.objects.get_mut(handle) {
                    w.active = obj.active;
                    w.source = Some(obj.id);
                }
                for component in &obj.components {
                    match component {
                        SceneComponent::Transform(t) => {
                            world.add_component(handle, t.clone());
                        }
                        SceneComponent::MeshRenderer(m) => {
                            world.add_component(handle, m.clone());
                        }
                        SceneComponent::Camera(c) => {
                            world.add_component(handle, c.clone());
                        }
                        SceneComponent::Light(l) => {
                            world.add_component(handle, l.clone());
                        }
                        SceneComponent::Script(s) => {
                            world.add_component(handle, s.clone());
                        }
                        SceneComponent::Rigidbody(r) => {
                            world.add_component(handle, r.clone());
                        }
                        SceneComponent::BoxCollider(c) => {
                            world.add_component(handle, c.clone());
                        }
                        SceneComponent::SphereCollider(c) => {
                            world.add_component(handle, c.clone());
                        }
                        SceneComponent::AudioSource(a) => {
                            world.add_component(handle, a.clone());
                        }
                        SceneComponent::AudioListener(a) => {
                            world.add_component(handle, a.clone());
                        }
                        SceneComponent::SpriteRenderer(s) => {
                            world.add_component(handle, s.clone());
                        }
                    }
                }
                map.insert(obj.id, handle);
                false
            });
            if pending.len() == before {
                // Broken parent reference: attach orphans to the root.
                for obj in pending.drain(..) {
                    let handle = world.create_object(obj.name.clone(), None);
                    if let Some(w) = world.objects.get_mut(handle) {
                        w.active = obj.active;
                        w.source = Some(obj.id);
                    }
                    for component in &obj.components {
                        match component {
                            SceneComponent::Transform(t) => {
                                world.add_component(handle, t.clone());
                            }
                            SceneComponent::MeshRenderer(m) => {
                                world.add_component(handle, m.clone());
                            }
                            SceneComponent::Camera(c) => {
                                world.add_component(handle, c.clone());
                            }
                            SceneComponent::Light(l) => {
                                world.add_component(handle, l.clone());
                            }
                            SceneComponent::Script(s) => {
                                world.add_component(handle, s.clone());
                            }
                            SceneComponent::Rigidbody(r) => {
                                world.add_component(handle, r.clone());
                            }
                            SceneComponent::BoxCollider(c) => {
                                world.add_component(handle, c.clone());
                            }
                            SceneComponent::SphereCollider(c) => {
                                world.add_component(handle, c.clone());
                            }
                            SceneComponent::AudioSource(a) => {
                                world.add_component(handle, a.clone());
                            }
                            SceneComponent::AudioListener(a) => {
                                world.add_component(handle, a.clone());
                            }
                            SceneComponent::SpriteRenderer(s) => {
                                world.add_component(handle, s.clone());
                            }
                        }
                    }
                    map.insert(obj.id, handle);
                }
            }
        }
        (world, map)
    }

    /// Unity: `Object.Instantiate(original)`. Clones the object and its descendants as a new
    /// subtree under the same parent and returns the new root handle.
    pub fn instantiate(&mut self, source: Handle<WorldObject>) -> Option<Handle<WorldObject>> {
        let source_obj = self.objects.get(source)?.clone();
        let mut frontier = vec![source];
        let mut order = Vec::new();
        while !frontier.is_empty() {
            let next: Vec<Handle<WorldObject>> = frontier
                .iter()
                .flat_map(|parent| {
                    self.objects
                        .iter()
                        .filter(|(_, o)| o.parent == Some(*parent))
                        .map(|(h, _)| h)
                        .collect::<Vec<_>>()
                })
                .collect();
            order.extend(frontier.iter().copied());
            frontier = next;
            if order.len() > 100_000 {
                return None;
            }
        }
        let mut map: HashMap<Handle<WorldObject>, Handle<WorldObject>> = HashMap::new();
        for original in order {
            let obj = self.objects.get(original)?.clone();
            let parent = if original == source {
                source_obj.parent
            } else {
                obj.parent.and_then(|p| map.get(&p).copied())
            };
            let is_root = original == source;
            let new_handle = self.create_object(obj.name.clone(), parent);
            if let Some(new_obj) = self.objects.get_mut(new_handle) {
                new_obj.active = obj.active;
                new_obj.layer = obj.layer;
                new_obj.dont_destroy = obj.dont_destroy;
            }
            let from = original.index() as usize;
            let to = new_handle.index() as usize;
            for col in self.columns.values_mut() {
                col.copy_row(from, to);
            }
            if is_root {
                // create_object resets Transform to default; copy_row restored the source's.
                map.insert(original, new_handle);
            } else {
                map.insert(original, new_handle);
            }
        }
        map.get(&source).copied()
    }

    /// Unity: `Object.Instantiate(prefab, position, rotation)` for a `.prefab` asset loaded at
    /// runtime. Creates the prefab subtree (hierarchy, active flags, components) under
    /// `parent` and returns the new root handle.
    pub fn instantiate_prefab(
        &mut self,
        prefab: &fabr_scene::Prefab,
        position: Option<Vec3>,
        rotation: Option<Quat>,
        parent: Option<Handle<WorldObject>>,
    ) -> Option<Handle<WorldObject>> {
        let root_id = prefab.objects.first()?.id;
        let mut map: HashMap<ObjectId, Handle<WorldObject>> = HashMap::new();
        for obj in &prefab.objects {
            let obj_parent = if obj.id == root_id {
                parent.filter(|p| self.objects.contains(*p))
            } else {
                obj.parent.and_then(|p| map.get(&p).copied())
            };
            let handle = self.create_object(obj.name.clone(), obj_parent);
            if let Some(w) = self.objects.get_mut(handle) {
                w.active = obj.active;
            }
            for component in &obj.components {
                match component {
                    SceneComponent::Transform(t) => {
                        self.add_component(handle, t.clone());
                    }
                    SceneComponent::MeshRenderer(m) => {
                        self.add_component(handle, m.clone());
                    }
                    SceneComponent::Camera(c) => {
                        self.add_component(handle, c.clone());
                    }
                    SceneComponent::Light(l) => {
                        self.add_component(handle, l.clone());
                    }
                    SceneComponent::Script(s) => {
                        self.add_component(handle, s.clone());
                    }
                    SceneComponent::Rigidbody(r) => {
                        self.add_component(handle, r.clone());
                    }
                    SceneComponent::BoxCollider(c) => {
                        self.add_component(handle, c.clone());
                    }
                    SceneComponent::SphereCollider(c) => {
                        self.add_component(handle, c.clone());
                    }
                    SceneComponent::AudioSource(a) => {
                        self.add_component(handle, a.clone());
                    }
                    SceneComponent::AudioListener(a) => {
                        self.add_component(handle, a.clone());
                    }
                    SceneComponent::SpriteRenderer(s) => {
                        self.add_component(handle, s.clone());
                    }
                }
            }
            map.insert(obj.id, handle);
        }
        let root = *map.get(&root_id)?;
        if let Some(pos) = position {
            self.set_world_position(root, pos);
        }
        if let Some(rot) = rotation {
            self.set_world_rotation(root, rot);
        }
        Some(root)
    }

    /// World matrices for the given handle bits    /// World matrices for the given handle bits, `None` when the object is missing or its
    /// hierarchy is inactive. Looks up the Transform column once for root objects.
    pub fn active_world_matrices(&self, handles: &[u64], out: &mut Vec<Option<Mat4>>) {
        out.clear();
        out.reserve(handles.len());
        let transforms = self.column::<Transform>();
        for &bits in handles {
            let handle = Handle::<WorldObject>::from_bits(bits);
            let Some(obj) = self.objects.get(handle) else {
                out.push(None);
                continue;
            };
            if !self.hierarchy_active(obj) {
                out.push(None);
                continue;
            }
            if obj.parent.is_none() {
                let matrix = transforms
                    .and_then(|col| col.rows.get(handle.index() as usize))
                    .and_then(|row| row.as_ref())
                    .map(Transform::local_matrix);
                out.push(matrix);
            } else {
                out.push(Some(self.world_matrix(handle)));
            }
        }
    }

    pub fn hierarchy_active(&self, obj: &WorldObject) -> bool {
        if !obj.active {
            return false;
        }
        let mut parent = obj.parent;
        let mut depth = 0;
        while let Some(handle) = parent {
            let Some(ancestor) = self.objects.get(handle) else {
                return false;
            };
            if !ancestor.active {
                return false;
            }
            parent = ancestor.parent;
            depth += 1;
            if depth > 256 {
                return false;
            }
        }
        true
    }

    /// The handle and all of its descendants (breadth first).
    pub fn subtree(&self, handle: Handle<WorldObject>) -> Vec<Handle<WorldObject>> {
        let mut out = vec![handle];
        let mut i = 0;
        while i < out.len() {
            if let Some(children) = self.children.get(&out[i]) {
                out.extend(children.iter().copied());
            }
            i += 1;
        }
        out
    }

    /// Unity: `Object.DontDestroyOnLoad`.
    pub fn set_dont_destroy(&mut self, handle: Handle<WorldObject>, persist: bool) -> bool {
        let Some(obj) = self.objects.get_mut(handle) else {
            return false;
        };
        obj.dont_destroy = persist;
        true
    }

    pub fn is_dont_destroy(&self, handle: Handle<WorldObject>) -> bool {
        self.objects.get(handle).is_some_and(|o| o.dont_destroy)
    }

    /// Adds every object of `scene` to this world (hierarchy and components preserved),
    /// returning the new handles by scene id. Used by `SceneManager.LoadScene`.
    pub fn append_scene(&mut self, scene: &Scene) -> HashMap<ObjectId, Handle<WorldObject>> {
        let mut map: HashMap<ObjectId, Handle<WorldObject>> = HashMap::new();
        let mut pending: Vec<&fabr_scene::GameObject> = scene.objects.iter().collect();
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|obj| {
                let parent_ready = match obj.parent {
                    None => true,
                    Some(p) => map.contains_key(&p),
                };
                if !parent_ready {
                    return true;
                }
                let parent = obj.parent.and_then(|p| map.get(&p).copied());
                let handle = self.create_object(obj.name.clone(), parent);
                if let Some(w) = self.objects.get_mut(handle) {
                    w.active = obj.active;
                    w.source = Some(obj.id);
                }
                for component in &obj.components {
                    self.add_scene_component(handle, component);
                }
                map.insert(obj.id, handle);
                false
            });
            if pending.len() == before {
                for obj in pending.drain(..) {
                    let handle = self.create_object(obj.name.clone(), None);
                    if let Some(w) = self.objects.get_mut(handle) {
                        w.active = obj.active;
                        w.source = Some(obj.id);
                    }
                    for component in &obj.components {
                        self.add_scene_component(handle, component);
                    }
                    map.insert(obj.id, handle);
                }
            }
        }
        map
    }

    fn add_scene_component(&mut self, handle: Handle<WorldObject>, component: &SceneComponent) {
        match component {
            SceneComponent::Transform(t) => {
                self.add_component(handle, t.clone());
            }
            SceneComponent::MeshRenderer(m) => {
                self.add_component(handle, m.clone());
            }
            SceneComponent::Camera(c) => {
                self.add_component(handle, c.clone());
            }
            SceneComponent::Light(l) => {
                self.add_component(handle, l.clone());
            }
            SceneComponent::Script(s) => {
                self.add_component(handle, s.clone());
            }
            SceneComponent::Rigidbody(r) => {
                self.add_component(handle, r.clone());
            }
            SceneComponent::BoxCollider(c) => {
                self.add_component(handle, c.clone());
            }
            SceneComponent::SphereCollider(c) => {
                self.add_component(handle, c.clone());
            }
            SceneComponent::AudioSource(a) => {
                self.add_component(handle, a.clone());
            }
            SceneComponent::AudioListener(a) => {
                self.add_component(handle, a.clone());
            }
            SceneComponent::SpriteRenderer(s) => {
                self.add_component(handle, s.clone());
            }
        }
    }

    /// Sets the runtime physics layer of an object and returns it.
    pub fn set_layer(&mut self, handle: Handle<WorldObject>, layer: u32) -> bool {
        let Some(obj) = self.objects.get_mut(handle) else {
            return false;
        };
        obj.layer = layer;
        true
    }

    pub fn layer(&self, handle: Handle<WorldObject>) -> Option<u32> {
        self.objects.get(handle).map(|o| o.layer)
    }

    /// Unity: `Transform.childCount`.
    pub fn child_count(&self, handle: Handle<WorldObject>) -> usize {
        self.objects
            .iter()
            .filter(|(_, o)| o.parent == Some(handle))
            .count()
    }

    /// Unity: `Transform.GetChild(index)`.
    pub fn child_at(
        &self,
        handle: Handle<WorldObject>,
        index: usize,
    ) -> Option<Handle<WorldObject>> {
        self.objects
            .iter()
            .filter(|(_, o)| o.parent == Some(handle))
            .nth(index)
            .map(|(h, _)| h)
    }

    /// Unity: `Transform.Find(name)` (direct children only).
    pub fn find_child(
        &self,
        handle: Handle<WorldObject>,
        name: &str,
    ) -> Option<Handle<WorldObject>> {
        self.objects
            .iter()
            .find(|(_, o)| o.parent == Some(handle) && o.name == name)
            .map(|(h, _)| h)
    }

    /// Unity: `Transform.root`.
    pub fn root(&self, handle: Handle<WorldObject>) -> Handle<WorldObject> {
        let mut cursor = handle;
        let mut depth = 0;
        while let Some(parent) = self.objects.get(cursor).and_then(|o| o.parent) {
            cursor = parent;
            depth += 1;
            if depth > 256 {
                break;
            }
        }
        cursor
    }

    pub fn is_descendant_of(
        &self,
        handle: Handle<WorldObject>,
        ancestor: Handle<WorldObject>,
    ) -> bool {
        let mut cursor = self.objects.get(handle).and_then(|o| o.parent);
        let mut depth = 0;
        while let Some(current) = cursor {
            if current == ancestor {
                return true;
            }
            cursor = self.objects.get(current).and_then(|o| o.parent);
            depth += 1;
            if depth > 256 {
                break;
            }
        }
        false
    }

    /// Unity: `Transform.SetParent(parent, worldPositionStays)`. Rejects cycles and missing
    /// parents; keeps the world position and rotation when `world_position_stays` is set.
    pub fn set_parent(
        &mut self,
        handle: Handle<WorldObject>,
        parent: Option<Handle<WorldObject>>,
        world_position_stays: bool,
    ) -> bool {
        if !self.objects.contains(handle) {
            return false;
        }
        if let Some(parent) = parent
            && (!self.objects.contains(parent)
                || parent == handle
                || self.is_descendant_of(parent, handle))
        {
            return false;
        }
        if self.objects.get(handle).and_then(|o| o.parent) == parent {
            return true;
        }
        let keep_pos = self.world_position(handle);
        let keep_rot = self.world_rotation(handle);
        let old_parent = self.objects.get(handle).and_then(|o| o.parent);
        if let Some(obj) = self.objects.get_mut(handle) {
            obj.parent = parent;
        }
        if let Some(old) = old_parent
            && let Some(siblings) = self.children.get_mut(&old)
            && let Some(pos) = siblings.iter().position(|h| *h == handle)
        {
            siblings.swap_remove(pos);
        }
        if let Some(parent) = parent {
            self.children.entry(parent).or_default().push(handle);
        }
        if world_position_stays {
            if let Some(pos) = keep_pos {
                self.set_world_position(handle, pos);
            }
            if let Some(rot) = keep_rot {
                self.set_world_rotation(handle, rot);
            }
        }
        self.revision = self.revision.wrapping_add(1);
        self.transform_revision = self.transform_revision.wrapping_add(1);
        true
    }

    /// Unity: `Transform.position` (world space).
    pub fn world_position(&self, handle: Handle<WorldObject>) -> Option<Vec3> {
        self.objects.get(handle)?;
        Some(self.world_matrix(handle).transform_point3(Vec3::ZERO))
    }

    /// Sets the world position by converting into the parent's local space.
    pub fn set_world_position(&mut self, handle: Handle<WorldObject>, world: Vec3) -> bool {
        let Some(obj) = self.objects.get(handle) else {
            return false;
        };
        let local = match obj.parent {
            Some(parent) => self.world_matrix(parent).inverse().transform_point3(world),
            None => world,
        };
        let Some(transform) = self.get_mut::<Transform>(handle) else {
            return false;
        };
        transform.position = local;
        true
    }

    /// Unity: `Transform.rotation` (world space, composition of local rotations).
    pub fn world_rotation(&self, handle: Handle<WorldObject>) -> Option<Quat> {
        self.objects.get(handle)?;
        let mut chain = Vec::new();
        let mut cursor = Some(handle);
        while let Some(current) = cursor {
            let Some(obj) = self.objects.get(current) else {
                break;
            };
            chain.push(
                self.get::<Transform>(current)
                    .map(|t| t.rotation)
                    .unwrap_or(Quat::IDENTITY),
            );
            cursor = obj.parent;
            if chain.len() > 256 {
                break;
            }
        }
        let mut rotation = Quat::IDENTITY;
        for local in chain.iter().rev() {
            rotation *= *local;
        }
        Some(rotation)
    }

    /// Sets the world rotation by converting into the parent's local rotation.
    pub fn set_world_rotation(&mut self, handle: Handle<WorldObject>, world: Quat) -> bool {
        let Some(obj) = self.objects.get(handle) else {
            return false;
        };
        let parent_rotation = obj
            .parent
            .and_then(|parent| self.world_rotation(parent))
            .unwrap_or(Quat::IDENTITY);
        let local = parent_rotation.inverse() * world;
        let Some(transform) = self.get_mut::<Transform>(handle) else {
            return false;
        };
        transform.rotation = local.normalize();
        true
    }

    /// Product of local scales down the hierarchy (approximation for non-uniform parents).
    pub fn world_scale(&self, handle: Handle<WorldObject>) -> Option<Vec3> {
        self.objects.get(handle)?;
        let mut scale = Vec3::ONE;
        let mut cursor = Some(handle);
        let mut depth = 0;
        while let Some(current) = cursor {
            let Some(obj) = self.objects.get(current) else {
                break;
            };
            if let Some(t) = self.get::<Transform>(current) {
                scale *= t.scale;
            }
            cursor = obj.parent;
            depth += 1;
            if depth > 256 {
                break;
            }
        }
        Some(scale)
    }

    pub fn snapshot(&self) -> World {
        self.clone()
    }

    pub fn restore(&mut self, snapshot: &World) {
        self.objects = snapshot.objects.clone();
        self.columns = snapshot
            .columns
            .iter()
            .map(|(id, col)| (*id, col.clone_box()))
            .collect();
        self.revision = snapshot.revision;
        self.transform_revision = snapshot.transform_revision;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fabr_math::Vec3;

    #[test]
    fn add_get_remove_components() {
        let mut world = World::new();
        let obj = world.create_object("Box", None);
        assert!(world.has::<Transform>(obj));
        assert!(!world.has::<MeshRenderer>(obj));
        assert!(world.add_component(obj, MeshRenderer::default()));
        assert!(world.add_component(obj, Camera::default()));
        assert!(world.has::<MeshRenderer>(obj));
        assert!(world.remove_component::<MeshRenderer>(obj).is_some());
        assert!(!world.has::<MeshRenderer>(obj));
        assert!(world.has::<Camera>(obj));
        assert!(world.remove_component::<Camera>(obj).is_some());
    }

    #[test]
    fn handles_go_stale_after_destroy() {
        let mut world = World::new();
        let obj = world.create_object("Box", None);
        assert!(world.destroy(obj));
        assert!(world.object(obj).is_none());
        assert!(!world.has::<Transform>(obj));
        let other = world.create_object("Other", None);
        assert_ne!(obj, other);
        assert!(!world.destroy(obj));
    }

    #[test]
    fn subtree_follows_reparenting() {
        let mut world = World::new();
        let a = world.create_object("A", None);
        let b = world.create_object("B", None);
        let child = world.create_object("Child", Some(a));
        let grandchild = world.create_object("Grandchild", Some(child));
        assert_eq!(world.subtree(a), [a, child, grandchild]);
        assert!(world.set_parent(child, Some(b), false));
        assert_eq!(world.subtree(a), [a]);
        assert_eq!(world.subtree(b), [b, child, grandchild]);
        assert!(world.destroy(a));
        assert!(world.object(b).is_some());
        assert!(world.object(grandchild).is_some());
        assert_eq!(world.subtree(b), [b, child, grandchild]);
    }

    #[test]
    fn destroy_removes_children() {
        let mut world = World::new();
        let parent = world.create_object("Parent", None);
        let child = world.create_object("Child", Some(parent));
        let grandchild = world.create_object("Grandchild", Some(child));
        assert_eq!(world.len(), 3);
        assert!(world.destroy(parent));
        assert_eq!(world.len(), 0);
        assert!(world.get::<Transform>(grandchild).is_none());
    }

    #[test]
    fn world_matrix_composes_parent_chain() {
        let mut world = World::new();
        let parent = world.create_object("Parent", None);
        let child = world.create_object("Child", Some(parent));
        world.get_mut::<Transform>(parent).unwrap().position = Vec3::new(2.0, 0.0, 0.0);
        world.get_mut::<Transform>(child).unwrap().position = Vec3::new(0.0, 3.0, 0.0);
        let origin = world.world_matrix(child).transform_point3(Vec3::ZERO);
        assert!((origin - Vec3::new(2.0, 3.0, 0.0)).length() < 1e-5);
    }

    #[test]
    fn from_scene_maps_ids_and_components() {
        let scene = Scene::editor_default();
        let (world, map) = World::from_scene(&scene);
        assert_eq!(world.len(), scene.objects.len());
        let cube_id = scene.objects.iter().find(|o| o.name == "Cube").unwrap().id;
        let cube = map[&cube_id];
        assert!(world.has::<MeshRenderer>(cube));
        let light_id = scene
            .objects
            .iter()
            .find(|o| o.name == "Directional Light")
            .unwrap()
            .id;
        assert!(world.has::<Light>(map[&light_id]));
        assert_eq!(world.world_matrix(cube), scene.world_matrix(cube_id));
    }

    #[test]
    fn from_scene_keeps_child_before_parent() {
        let mut scene = Scene::new("t");
        let parent = scene.create_object("Parent", None);
        let child = scene.create_object("Child", Some(parent));
        scene.objects.reverse();
        assert_eq!(scene.objects[0].id, child);
        let (world, map) = World::from_scene(&scene);
        let child_w = map[&child];
        let parent_w = map[&parent];
        assert_eq!(world.object(child_w).unwrap().parent, Some(parent_w));
    }

    #[test]
    fn instantiate_clones_components_and_children() {
        let mut world = World::new();
        let source = world.create_object("Crate", None);
        world.add_component(source, MeshRenderer::default());
        world.get_mut::<Transform>(source).unwrap().position = Vec3::new(1.0, 2.0, 3.0);
        let child = world.create_object("Lid", Some(source));
        world.get_mut::<Transform>(child).unwrap().position = Vec3::new(0.0, 0.5, 0.0);
        assert_eq!(world.len(), 2);

        let clone = world.instantiate(source).expect("clone");
        assert_ne!(clone, source);
        assert_eq!(world.len(), 4);
        let clone_obj = world.object(clone).unwrap();
        assert_eq!(clone_obj.name, "Crate");
        assert_eq!(clone_obj.parent, None);
        assert!(world.has::<MeshRenderer>(clone));
        assert_eq!(
            world.get::<Transform>(clone).unwrap().position,
            Vec3::new(1.0, 2.0, 3.0)
        );
        let children: Vec<Handle<WorldObject>> = world
            .objects()
            .filter(|(_, o)| o.parent == Some(clone))
            .map(|(h, _)| h)
            .collect();
        assert_eq!(children.len(), 1);
        assert_eq!(world.object(children[0]).unwrap().name, "Lid");
        assert_eq!(
            world.get::<Transform>(children[0]).unwrap().position,
            Vec3::new(0.0, 0.5, 0.0)
        );

        world.get_mut::<Transform>(clone).unwrap().position = Vec3::new(9.0, 9.0, 9.0);
        assert_eq!(
            world.get::<Transform>(source).unwrap().position,
            Vec3::new(1.0, 2.0, 3.0)
        );
        assert!(
            world
                .instantiate(fabr_core::Handle::from_bits(u64::MAX))
                .is_none()
        );
    }

    #[test]
    fn instantiate_keeps_parent_for_clone_root() {
        let mut world = World::new();
        let parent = world.create_object("Parent", None);
        let child = world.create_object("Child", Some(parent));
        let clone = world.instantiate(child).unwrap();
        assert_eq!(world.object(clone).unwrap().parent, Some(parent));
        assert_eq!(world.len(), 3);
    }

    #[test]
    fn revision_bumps_on_structure_changes_only() {
        let mut world = World::new();
        let start = world.revision();
        let obj = world.create_object("A", None);
        let after_create = world.revision();
        assert!(after_create > start);
        world.get_mut::<Transform>(obj).unwrap().position = Vec3::new(1.0, 0.0, 0.0);
        assert_eq!(world.revision(), after_create, "moving does not bump");
        world.add_component(obj, MeshRenderer::default());
        let after_add = world.revision();
        assert!(after_add > after_create);
        world.remove_component::<MeshRenderer>(obj);
        assert!(world.revision() > after_add);
        let before_destroy = world.revision();
        world.destroy(obj);
        assert!(world.revision() > before_destroy);
    }

    #[test]
    fn snapshot_restore_rewinds_edits() {
        let mut world = World::new();
        let obj = world.create_object("Box", None);
        world.get_mut::<Transform>(obj).unwrap().position = Vec3::new(1.0, 2.0, 3.0);
        let snap = world.snapshot();
        world.get_mut::<Transform>(obj).unwrap().position = Vec3::new(9.0, 9.0, 9.0);
        let extra = world.create_object("Extra", None);
        world.restore(&snap);
        assert_eq!(world.len(), 1);
        assert_eq!(
            world.get::<Transform>(obj).unwrap().position,
            Vec3::new(1.0, 2.0, 3.0)
        );
        assert!(world.object(extra).is_none());
    }
    #[test]
    fn instantiate_prefab_builds_runtime_subtree() {
        use fabr_scene::{
            Component, Material, MeshKind, MeshRenderer, MeshSource, Prefab, Scene, ScriptComponent,
        };
        let mut scene = Scene::new("p");
        let root = scene.create_object("Crate", None);
        {
            let obj = scene.object_mut(root).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Primitive(MeshKind::Cube),
                material: Material::default(),
            }));
            obj.add_component(Component::Script(ScriptComponent {
                script: "assets/scripts/spin.lua".into(),
            }));
            obj.transform_mut().position = Vec3::new(1.0, 2.0, 3.0);
        }
        let lid = scene.create_object("Lid", Some(root));
        scene.object_mut(lid).unwrap().transform_mut().position = Vec3::new(0.0, 0.5, 0.0);
        let prefab = Prefab::from_scene(&scene, root).unwrap();

        let mut world = World::new();
        let parent = world.create_object("Holder", None);
        let inst = world
            .instantiate_prefab(
                &prefab,
                Some(Vec3::new(10.0, 0.0, 0.0)),
                Some(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
                Some(parent),
            )
            .unwrap();
        let obj = world.object(inst).unwrap();
        assert_eq!(obj.name, "Crate");
        assert_eq!(obj.parent, Some(parent));
        assert!(world.has::<MeshRenderer>(inst));
        assert_eq!(
            world
                .get::<ScriptComponent>(inst)
                .map(|s| s.script.as_str()),
            Some("assets/scripts/spin.lua"),
            "prefab scripts are carried into the runtime world"
        );
        assert_eq!(world.child_count(inst), 1);
        let lid_handle = world.child_at(inst, 0).unwrap();
        assert_eq!(world.object(lid_handle).unwrap().name, "Lid");
        let world_pos = world.world_position(lid_handle).unwrap();
        // parent at x=10, root rotated 90 deg about Y: local (0, 0.5, 0) stays vertical.
        assert!(
            (world_pos - Vec3::new(10.0, 0.5, 0.0)).length() < 1e-4,
            "{world_pos:?}"
        );
        let fwd = world.world_rotation(inst).unwrap() * Vec3::Z;
        assert!((fwd - Vec3::X).length() < 1e-4, "{fwd:?}");
    }
}
