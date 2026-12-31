//! Fabr's own physics: AABB colliders, raycasts, gravity integration, box/sphere
//! collisions, triggers and a fixed timestep.

use fabr_core::Handle;
use fabr_math::{Mat4, Vec3};
use fabr_scene::{BoxCollider, Rigidbody, SphereCollider, Transform};
use fabr_world::{World, WorldObject};

/// Unity: `Physics.gravity` default (0, -9.81, 0).
pub const GRAVITY: Vec3 = Vec3::new(0.0, -9.81, 0.0);
/// Unity: `Time.fixedDeltaTime` default 0.02 s.
pub const FIXED_DT: f32 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn from_center_half(center: Vec3, half: Vec3) -> Self {
        Self {
            min: center - half,
            max: center + half,
        }
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn intersects(&self, other: &Aabb) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }

    /// Per-axis overlap extents when the boxes intersect.
    pub fn overlap(&self, other: &Aabb) -> Option<Vec3> {
        let o = Vec3::new(
            self.max.x.min(other.max.x) - self.min.x.max(other.min.x),
            self.max.y.min(other.max.y) - self.min.y.max(other.min.y),
            self.max.z.min(other.max.z) - self.min.z.max(other.min.z),
        );
        if o.x > 0.0 && o.y > 0.0 && o.z > 0.0 {
            Some(o)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RaycastHit {
    pub object: Handle<WorldObject>,
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerKind {
    Enter,
    Stay,
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerEvent {
    pub trigger: Handle<WorldObject>,
    pub other: Handle<WorldObject>,
    pub kind: TriggerKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollisionKind {
    Enter,
    Stay,
    Exit,
}

/// Contact between a rigidbody and a non-trigger collider (`a` and `b` are the two objects).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollisionEvent {
    pub a: Handle<WorldObject>,
    pub b: Handle<WorldObject>,
    pub kind: CollisionKind,
}

/// Everything one fixed physics step produced: trigger overlaps (Enter / Stay / Exit) and
/// rigidbody contacts (Enter / Stay / Exit).
#[derive(Clone, Debug, Default)]
pub struct StepEvents {
    pub triggers: Vec<TriggerEvent>,
    pub collisions: Vec<CollisionEvent>,
}

#[derive(Clone, Copy, Debug)]
enum Shape {
    Box,
    Sphere { radius: f32 },
}

#[derive(Clone, Copy, Debug)]
struct Collider {
    object: Handle<WorldObject>,
    shape: Shape,
    aabb: Aabb,
    trigger: bool,
}

fn collider_shape(world: &World, handle: Handle<WorldObject>) -> Option<(Shape, Aabb, bool)> {
    let matrix = world.world_matrix(handle);
    if let Some(c) = world.get::<BoxCollider>(handle) {
        let half = Vec3::from_array(c.size.to_array().map(f32::abs)) * 0.5;
        let aabb = box_aabb(&matrix, half);
        let _ = half;
        return Some((Shape::Box, aabb, c.is_trigger));
    }
    if let Some(c) = world.get::<SphereCollider>(handle) {
        let center = matrix.transform_point3(Vec3::ZERO);
        let scale = matrix
            .x_axis
            .truncate()
            .length()
            .max(matrix.y_axis.truncate().length())
            .max(matrix.z_axis.truncate().length());
        let radius = c.radius * scale;
        return Some((
            Shape::Sphere { radius },
            Aabb::from_center_half(center, Vec3::splat(radius)),
            c.is_trigger,
        ));
    }
    None
}

fn box_aabb(matrix: &Mat4, half: Vec3) -> Aabb {
    let center = matrix.transform_point3(Vec3::ZERO);
    let ex = matrix.x_axis.truncate().abs() * half.x
        + matrix.y_axis.truncate().abs() * half.y
        + matrix.z_axis.truncate().abs() * half.z;
    Aabb::from_center_half(center, ex)
}

fn colliders(world: &World) -> Vec<Collider> {
    colliders_filtered(world, u32::MAX)
}

fn colliders_filtered(world: &World, layer_mask: u32) -> Vec<Collider> {
    let mut out = Vec::new();
    for (handle, obj) in world.objects() {
        if !active_in_world(world, handle)
            || obj.layer >= 32
            || (1u32 << obj.layer) & layer_mask == 0
        {
            continue;
        }
        if let Some((shape, aabb, trigger)) = collider_shape(world, handle) {
            out.push(Collider {
                object: handle,
                shape,
                aabb,
                trigger,
            });
        }
    }
    out
}

fn active_in_world(world: &World, handle: Handle<WorldObject>) -> bool {
    let mut cursor = Some(handle);
    let mut depth = 0;
    while let Some(h) = cursor {
        let Some(obj) = world.object(h) else {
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

fn ray_aabb(origin: Vec3, dir: Vec3, aabb: &Aabb) -> Option<(f32, Vec3)> {
    let mut tmin = 0.0f32;
    let mut tmax = f32::INFINITY;
    let mut normal = Vec3::ZERO;
    for axis in 0..3 {
        let o = origin[axis];
        let d = dir[axis];
        if d.abs() < 1e-8 {
            if o < aabb.min[axis] || o > aabb.max[axis] {
                return None;
            }
            continue;
        }
        let mut t1 = (aabb.min[axis] - o) / d;
        let mut t2 = (aabb.max[axis] - o) / d;
        let mut sign = -1.0f32;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
            sign = 1.0;
        }
        if t1 > tmin {
            tmin = t1;
            normal = Vec3::ZERO;
            normal[axis] = sign;
        }
        if t2 < tmax {
            tmax = t2;
        }
        if tmin > tmax {
            return None;
        }
    }
    if tmax < 0.0 {
        None
    } else {
        Some((tmin, normal))
    }
}

fn ray_sphere(origin: Vec3, dir: Vec3, center: Vec3, radius: f32) -> Option<(f32, Vec3)> {
    let oc = origin - center;
    let b = oc.dot(dir);
    let c = oc.dot(oc) - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    if t < 0.0 {
        return None;
    }
    let point = origin + dir * t;
    Some((t, (point - center).normalize_or_zero()))
}

#[derive(Clone, Debug)]
pub struct PhysicsWorld {
    pub gravity: Vec3,
    pub fixed_dt: f32,
    trigger_pairs: Vec<(Handle<WorldObject>, Handle<WorldObject>)>,
    collision_pairs: Vec<(Handle<WorldObject>, Handle<WorldObject>)>,
}

impl Default for PhysicsWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl PhysicsWorld {
    pub fn new() -> Self {
        Self {
            gravity: GRAVITY,
            fixed_dt: FIXED_DT,
            trigger_pairs: Vec::new(),
            collision_pairs: Vec::new(),
        }
    }

    /// Unity: `Physics.Raycast(origin, direction, out hitInfo, maxDistance)`. Hits the nearest
    /// non-trigger box or sphere collider along the normalised direction.
    pub fn raycast(
        world: &World,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Option<RaycastHit> {
        let dir = direction.normalize_or_zero();
        if dir == Vec3::ZERO || max_distance <= 0.0 {
            return None;
        }
        let mut best: Option<RaycastHit> = None;
        for collider in colliders(world) {
            if collider.trigger {
                continue;
            }
            let hit = match collider.shape {
                Shape::Box => ray_aabb(origin, dir, &collider.aabb),
                Shape::Sphere { radius } => ray_sphere(origin, dir, collider.aabb.center(), radius),
            };
            let Some((t, normal)) = hit else {
                continue;
            };
            if t > max_distance {
                continue;
            }
            let better = best.as_ref().is_none_or(|b| t < b.distance);
            if better {
                best = Some(RaycastHit {
                    object: collider.object,
                    distance: t,
                    point: origin + dir * t,
                    normal,
                });
            }
        }
        best
    }

    /// Unity-style `Step`: advances one fixed step and returns only trigger Enter/Exit events.
    pub fn step(&mut self, world: &mut World, dt: f32) -> Vec<TriggerEvent> {
        self.step_events(world, dt)
            .triggers
            .into_iter()
            .filter(|e| e.kind != TriggerKind::Stay)
            .collect()
    }

    /// Unity: `Physics.RaycastAll`: every non-trigger collider along the ray, nearest first,
    /// filtered by `layer_mask` (bit test against the object's runtime layer).
    pub fn raycast_all(
        world: &World,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        layer_mask: u32,
    ) -> Vec<RaycastHit> {
        let dir = direction.normalize_or_zero();
        if dir == Vec3::ZERO || max_distance <= 0.0 {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for collider in colliders_filtered(world, layer_mask) {
            if collider.trigger {
                continue;
            }
            let hit = match collider.shape {
                Shape::Box => ray_aabb(origin, dir, &collider.aabb),
                Shape::Sphere { radius } => ray_sphere(origin, dir, collider.aabb.center(), radius),
            };
            let Some((t, normal)) = hit else {
                continue;
            };
            if t > max_distance {
                continue;
            }
            hits.push(RaycastHit {
                object: collider.object,
                distance: t,
                point: origin + dir * t,
                normal,
            });
        }
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        hits
    }

    /// Unity: `Physics.OverlapSphere`: every active collider (triggers included) whose shape
    /// touches the sphere, filtered by `layer_mask`.
    pub fn overlap_sphere(
        world: &World,
        center: Vec3,
        radius: f32,
        layer_mask: u32,
    ) -> Vec<Handle<WorldObject>> {
        if radius < 0.0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for collider in colliders_filtered(world, layer_mask) {
            let aabb = &collider.aabb;
            let closest = Vec3::new(
                center.x.clamp(aabb.min.x, aabb.max.x),
                center.y.clamp(aabb.min.y, aabb.max.y),
                center.z.clamp(aabb.min.z, aabb.max.z),
            );
            let distance = match collider.shape {
                Shape::Box => (center - closest).length(),
                Shape::Sphere { radius: r } => (center - aabb.center()).length() - r,
            };
            if distance <= radius {
                out.push(collider.object);
            }
        }
        out
    }

    /// Advances the simulation by one fixed step. Returns trigger (Enter / Stay / Exit) and
    /// rigidbody contact (Enter / Stay / Exit) events.
    pub fn step_events(&mut self, world: &mut World, dt: f32) -> StepEvents {
        if self.trigger_pairs.is_empty()
            && self.collision_pairs.is_empty()
            && !world.has_column::<Rigidbody>()
            && !world.has_column::<BoxCollider>()
            && !world.has_column::<SphereCollider>()
        {
            return StepEvents::default();
        }
        let bodies: Vec<Handle<WorldObject>> = world
            .objects()
            .filter(|(h, _)| {
                active_in_world(world, *h)
                    && world.get::<Rigidbody>(*h).is_some_and(|r| !r.is_kinematic)
            })
            .map(|(h, _)| h)
            .collect();

        for handle in &bodies {
            let (use_gravity, velocity) = match world.get::<Rigidbody>(*handle) {
                Some(r) => (r.use_gravity, r.velocity),
                None => continue,
            };
            let mut velocity = velocity;
            if use_gravity {
                velocity += self.gravity * dt;
            }
            if let Some(t) = world.get_mut::<Transform>(*handle) {
                t.position += velocity * dt;
            }
            if let Some(r) = world.get_mut::<Rigidbody>(*handle) {
                r.velocity = velocity;
            }
        }

        // Resolve each dynamic body against static colliders (and kinematic bodies).
        let snapshot = colliders(world);
        let mut contacts: Vec<(Handle<WorldObject>, Handle<WorldObject>)> = Vec::new();
        for handle in &bodies {
            if collider_shape(world, *handle).is_none() {
                continue;
            }
            for _ in 0..2 {
                let Some((_, aabb_a, _)) = collider_shape(world, *handle) else {
                    break;
                };
                let center_a = aabb_a.center();
                let mut moved = false;
                for other in &snapshot {
                    if other.object == *handle || other.trigger {
                        continue;
                    }
                    let other_dynamic = world
                        .get::<Rigidbody>(other.object)
                        .is_some_and(|r| !r.is_kinematic);
                    if other_dynamic {
                        continue;
                    }
                    let Some(current_a) = collider_shape(world, *handle).map(|(_, a, _)| a) else {
                        break;
                    };
                    let Some(overlap) = current_a.overlap(&other.aabb) else {
                        continue;
                    };
                    let pair = if handle.bits() <= other.object.bits() {
                        (*handle, other.object)
                    } else {
                        (other.object, *handle)
                    };
                    if !contacts.contains(&pair) {
                        contacts.push(pair);
                    }
                    let axis = if overlap.x <= overlap.y && overlap.x <= overlap.z {
                        0
                    } else if overlap.y <= overlap.z {
                        1
                    } else {
                        2
                    };
                    let center_b = other.aabb.center();
                    let sign = if center_a[axis] >= center_b[axis] {
                        1.0
                    } else {
                        -1.0
                    };
                    if let Some(t) = world.get_mut::<Transform>(*handle) {
                        t.position[axis] += sign * overlap[axis];
                    }
                    if let Some(r) = world.get_mut::<Rigidbody>(*handle)
                        && r.velocity[axis] * sign < 0.0
                    {
                        r.velocity[axis] = 0.0;
                    }
                    moved = true;
                }
                if !moved {
                    break;
                }
            }
        }

        // Trigger overlaps.
        let current = colliders(world);
        let mut pairs: Vec<(Handle<WorldObject>, Handle<WorldObject>)> = Vec::new();
        for trigger in current.iter().filter(|c| c.trigger) {
            for other in &current {
                if other.object == trigger.object || !trigger.aabb.intersects(&other.aabb) {
                    continue;
                }
                let pair = if trigger.object.bits() <= other.object.bits() {
                    (trigger.object, other.object)
                } else {
                    (other.object, trigger.object)
                };
                if !pairs.contains(&pair) {
                    pairs.push(pair);
                }
            }
        }
        let mut events = Vec::new();
        for pair in &pairs {
            let was_overlapping = self.trigger_pairs.contains(pair);
            let trigger = trigger_of(&current, *pair);
            if let Some((trigger, other)) = trigger {
                events.push(TriggerEvent {
                    trigger,
                    other,
                    kind: if was_overlapping {
                        TriggerKind::Stay
                    } else {
                        TriggerKind::Enter
                    },
                });
            }
        }
        for pair in &self.trigger_pairs {
            if !pairs.contains(pair)
                && let Some((trigger, other)) = trigger_of(&current, *pair)
            {
                events.push(TriggerEvent {
                    trigger,
                    other,
                    kind: TriggerKind::Exit,
                });
            }
        }
        // Exits must be found even when the trigger collider was destroyed.
        for pair in &self.trigger_pairs {
            if !pairs.contains(pair)
                && !events.iter().any(|e| {
                    e.trigger == pair.0 && e.other == pair.1
                        || e.trigger == pair.1 && e.other == pair.0
                })
            {
                let is_trigger_first = snapshot
                    .iter()
                    .find(|c| c.object == pair.0)
                    .is_some_and(|c| c.trigger);
                let (trigger, other) = if is_trigger_first {
                    (pair.0, pair.1)
                } else {
                    (pair.1, pair.0)
                };
                events.push(TriggerEvent {
                    trigger,
                    other,
                    kind: TriggerKind::Exit,
                });
            }
        }
        self.trigger_pairs = pairs;

        let mut collisions = Vec::new();
        for pair in &contacts {
            let kind = if self.collision_pairs.contains(pair) {
                CollisionKind::Stay
            } else {
                CollisionKind::Enter
            };
            collisions.push(CollisionEvent {
                a: pair.0,
                b: pair.1,
                kind,
            });
        }
        for pair in &self.collision_pairs {
            if !contacts.contains(pair) {
                collisions.push(CollisionEvent {
                    a: pair.0,
                    b: pair.1,
                    kind: CollisionKind::Exit,
                });
            }
        }
        self.collision_pairs = contacts;
        StepEvents {
            triggers: events,
            collisions,
        }
    }
}

fn trigger_of(
    colliders: &[Collider],
    pair: (Handle<WorldObject>, Handle<WorldObject>),
) -> Option<(Handle<WorldObject>, Handle<WorldObject>)> {
    let first = colliders.iter().find(|c| c.object == pair.0)?;
    let second = colliders.iter().find(|c| c.object == pair.1)?;
    if first.trigger {
        Some((first.object, second.object))
    } else if second.trigger {
        Some((second.object, first.object))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world_with_ground() -> (World, Handle<WorldObject>) {
        let mut world = World::new();
        let ground = world.create_object("Ground", None);
        world.add_component(
            ground,
            BoxCollider {
                size: Vec3::new(20.0, 1.0, 20.0),
                is_trigger: false,
            },
        );
        world.get_mut::<Transform>(ground).unwrap().position = Vec3::new(0.0, -0.5, 0.0);
        (world, ground)
    }

    #[test]
    fn dynamic_box_falls_and_rests_on_ground() {
        let (mut world, _ground) = world_with_ground();
        let cube = world.create_object("Cube", None);
        world.add_component(cube, BoxCollider::default());
        world.add_component(cube, Rigidbody::default());
        world.get_mut::<Transform>(cube).unwrap().position = Vec3::new(0.0, 3.0, 0.0);

        let mut physics = PhysicsWorld::new();
        for _ in 0..180 {
            physics.step(&mut world, physics.fixed_dt);
        }
        let t = world.get::<Transform>(cube).unwrap();
        assert!(
            (t.position.y - 0.5).abs() < 0.05,
            "rests on top of ground: {}",
            t.position.y
        );
        let rb = world.get::<Rigidbody>(cube).unwrap();
        assert!(
            rb.velocity.y.abs() < 0.1,
            "settled velocity: {:?}",
            rb.velocity
        );
    }

    #[test]
    fn kinematic_and_static_bodies_do_not_fall() {
        let mut world = World::new();
        let stat = world.create_object("Static", None);
        world.add_component(stat, BoxCollider::default());
        world.get_mut::<Transform>(stat).unwrap().position = Vec3::new(0.0, 5.0, 0.0);
        let kin = world.create_object("Kinematic", None);
        world.add_component(
            kin,
            Rigidbody {
                is_kinematic: true,
                ..Rigidbody::default()
            },
        );
        world.get_mut::<Transform>(kin).unwrap().position = Vec3::new(5.0, 5.0, 0.0);
        let mut physics = PhysicsWorld::new();
        for _ in 0..100 {
            physics.step(&mut world, physics.fixed_dt);
        }
        assert_eq!(world.get::<Transform>(stat).unwrap().position.y, 5.0);
        assert_eq!(world.get::<Transform>(kin).unwrap().position.y, 5.0);
    }

    #[test]
    fn moving_box_stops_at_wall() {
        let mut world = World::new();
        let wall = world.create_object("Wall", None);
        world.add_component(
            wall,
            BoxCollider {
                size: Vec3::new(1.0, 4.0, 4.0),
                is_trigger: false,
            },
        );
        world.get_mut::<Transform>(wall).unwrap().position = Vec3::new(2.0, 0.0, 0.0);

        let cube = world.create_object("Cube", None);
        world.add_component(cube, BoxCollider::default());
        world.add_component(
            cube,
            Rigidbody {
                use_gravity: false,
                velocity: Vec3::new(5.0, 0.0, 0.0),
                ..Rigidbody::default()
            },
        );
        let mut physics = PhysicsWorld::new();
        for _ in 0..60 {
            physics.step(&mut world, physics.fixed_dt);
        }
        let t = world.get::<Transform>(cube).unwrap();
        assert!(
            (t.position.x - 1.0).abs() < 0.05,
            "stops before wall left face at 1.5-0.5: {}",
            t.position.x
        );
        let rb = world.get::<Rigidbody>(cube).unwrap();
        assert!(
            rb.velocity.x.abs() < 0.1,
            "wall kills x velocity: {:?}",
            rb.velocity
        );
    }

    #[test]
    fn sphere_collider_falls_onto_ground() {
        let (mut world, _ground) = world_with_ground();
        let ball = world.create_object("Ball", None);
        world.add_component(ball, SphereCollider::default());
        world.add_component(ball, Rigidbody::default());
        world.get_mut::<Transform>(ball).unwrap().position = Vec3::new(2.0, 2.0, 0.0);
        let mut physics = PhysicsWorld::new();
        for _ in 0..150 {
            physics.step(&mut world, physics.fixed_dt);
        }
        let y = world.get::<Transform>(ball).unwrap().position.y;
        assert!(
            (y - 0.5).abs() < 0.05,
            "sphere of radius 0.5 rests at y 0.5: {y}"
        );
    }

    #[test]
    fn raycast_returns_nearest_collider() {
        let mut world = World::new();
        let near = world.create_object("Near", None);
        world.add_component(near, BoxCollider::default());
        let far = world.create_object("Far", None);
        world.add_component(far, BoxCollider::default());
        world.get_mut::<Transform>(far).unwrap().position = Vec3::new(0.0, 0.0, -5.0);

        let hit = PhysicsWorld::raycast(
            &world,
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(0.0, 0.0, -1.0),
            100.0,
        )
        .expect("hits near box");
        assert_eq!(hit.object, near);
        assert!((hit.distance - 4.5).abs() < 1e-4);
        assert!((hit.point - Vec3::new(0.0, 0.0, 0.5)).length() < 1e-4);
        assert!((hit.normal - Vec3::new(0.0, 0.0, 1.0)).length() < 1e-4);

        assert!(
            PhysicsWorld::raycast(
                &world,
                Vec3::new(0.0, 0.0, 5.0),
                Vec3::new(0.0, 1.0, 0.0),
                100.0
            )
            .is_none()
        );
        assert!(
            PhysicsWorld::raycast(
                &world,
                Vec3::new(0.0, 0.0, 5.0),
                Vec3::new(0.0, 0.0, -1.0),
                2.0
            )
            .is_none()
        );
    }

    #[test]
    fn raycast_hits_sphere_and_ignores_triggers() {
        let mut world = World::new();
        let trigger = world.create_object("Trigger", None);
        world.add_component(
            trigger,
            BoxCollider {
                size: Vec3::splat(4.0),
                is_trigger: true,
            },
        );
        let ball = world.create_object("Ball", None);
        world.add_component(
            ball,
            SphereCollider {
                radius: 0.5,
                is_trigger: false,
            },
        );
        world.get_mut::<Transform>(ball).unwrap().position = Vec3::new(0.0, 0.0, -2.0);

        let hit = PhysicsWorld::raycast(
            &world,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, -1.0),
            10.0,
        )
        .expect("sphere hit");
        assert_eq!(hit.object, ball);
        assert!(
            (hit.distance - 1.5).abs() < 1e-3,
            "distance {}",
            hit.distance
        );
    }

    #[test]
    fn triggers_report_enter_and_exit() {
        let mut world = World::new();
        let zone = world.create_object("Zone", None);
        world.add_component(
            zone,
            BoxCollider {
                size: Vec3::new(2.0, 2.0, 2.0),
                is_trigger: true,
            },
        );
        let cube = world.create_object("Cube", None);
        world.add_component(cube, BoxCollider::default());
        world.add_component(
            cube,
            Rigidbody {
                use_gravity: true,
                velocity: Vec3::ZERO,
                ..Rigidbody::default()
            },
        );
        world.get_mut::<Transform>(cube).unwrap().position = Vec3::new(0.0, 4.0, 0.0);

        let mut physics = PhysicsWorld::new();
        let mut events = Vec::new();
        for _ in 0..150 {
            events.extend(physics.step(&mut world, physics.fixed_dt));
        }
        assert!(
            events
                .iter()
                .any(|e| e.kind == TriggerKind::Enter && e.trigger == zone && e.other == cube),
            "{events:?}"
        );
        assert!(
            events
                .iter()
                .any(|e| e.kind == TriggerKind::Exit && e.trigger == zone && e.other == cube),
            "{events:?}"
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| e.kind == TriggerKind::Enter)
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| e.kind == TriggerKind::Exit)
                .count(),
            1
        );
        // Triggers do not block the fall.
        assert!(world.get::<Transform>(cube).unwrap().position.y < 0.0);
    }

    #[test]
    fn trigger_stays_while_overlapping() {
        let mut world = World::new();
        let zone = world.create_object("Zone", None);
        world.add_component(
            zone,
            BoxCollider {
                size: Vec3::new(2.0, 2.0, 2.0),
                is_trigger: true,
            },
        );
        let cube = world.create_object("Cube", None);
        world.add_component(cube, BoxCollider::default());
        world.get_mut::<Transform>(cube).unwrap().position = Vec3::ZERO;
        let mut physics = PhysicsWorld::new();
        let first = physics.step(&mut world, physics.fixed_dt);
        assert!(first.iter().any(|e| e.kind == TriggerKind::Enter));
        for _ in 0..5 {
            let events = physics.step(&mut world, physics.fixed_dt);
            assert!(
                events.is_empty(),
                "no repeat events while staying: {events:?}"
            );
        }
    }
    #[test]
    fn step_events_reports_trigger_stay() {
        let mut world = World::new();
        let zone = world.create_object("Zone", None);
        world.add_component(
            zone,
            BoxCollider {
                size: Vec3::new(2.0, 2.0, 2.0),
                is_trigger: true,
            },
        );
        let cube = world.create_object("Cube", None);
        world.add_component(cube, BoxCollider::default());
        let mut physics = PhysicsWorld::new();
        let first = physics.step_events(&mut world, physics.fixed_dt);
        assert_eq!(first.triggers[0].kind, TriggerKind::Enter);
        for _ in 0..3 {
            let events = physics.step_events(&mut world, physics.fixed_dt);
            assert!(
                events
                    .triggers
                    .iter()
                    .any(|e| e.kind == TriggerKind::Stay && e.trigger == zone && e.other == cube),
                "{:?}",
                events.triggers
            );
        }
        // step() keeps its Enter/Exit-only contract.
        let plain = physics.step(&mut world, physics.fixed_dt);
        assert!(plain.is_empty());
    }

    #[test]
    fn collisions_report_enter_stay_and_exit() {
        let mut world = World::new();
        let ground = world.create_object("Ground", None);
        world.add_component(
            ground,
            BoxCollider {
                size: Vec3::new(10.0, 1.0, 10.0),
                is_trigger: false,
            },
        );
        world.get_mut::<Transform>(ground).unwrap().position = Vec3::new(0.0, -0.5, 0.0);
        let cube = world.create_object("Cube", None);
        world.add_component(cube, BoxCollider::default());
        world.add_component(
            cube,
            Rigidbody {
                use_gravity: true,
                velocity: Vec3::ZERO,
                ..Rigidbody::default()
            },
        );
        world.get_mut::<Transform>(cube).unwrap().position = Vec3::new(0.0, 3.0, 0.0);

        let mut physics = PhysicsWorld::new();
        let mut enters = 0;
        let mut stays = 0;
        let mut exits = 0;
        for _ in 0..120 {
            let events = physics.step_events(&mut world, physics.fixed_dt);
            for event in &events.collisions {
                assert!(
                    (event.a == ground && event.b == cube)
                        || (event.a == cube && event.b == ground),
                    "{event:?}"
                );
                match event.kind {
                    CollisionKind::Enter => enters += 1,
                    CollisionKind::Stay => stays += 1,
                    CollisionKind::Exit => exits += 1,
                }
            }
            if enters > 0 && stays >= 2 {
                break;
            }
        }
        assert!(enters >= 1, "landing emits Enter");
        assert!(stays >= 2, "resting contact emits Stay");
        assert_eq!(exits, 0, "no Exit while resting");
        let y = world.get::<Transform>(cube).unwrap().position.y;
        assert!((y - 0.5).abs() < 0.05, "cube rests on ground: {y}");

        // Teleporting away ends the contact with an Exit.
        world.get_mut::<Transform>(cube).unwrap().position = Vec3::new(0.0, 8.0, 0.0);
        world.get_mut::<Rigidbody>(cube).unwrap().velocity = Vec3::ZERO;
        world.get_mut::<Rigidbody>(cube).unwrap().use_gravity = false;
        let events = physics.step_events(&mut world, physics.fixed_dt);
        assert!(
            events
                .collisions
                .iter()
                .any(|e| e.kind == CollisionKind::Exit),
            "{:?}",
            events.collisions
        );
    }
    #[test]
    fn raycast_all_and_overlap_sphere_with_layer_masks() {
        let mut world = World::new();
        let near = world.create_object("Near", None);
        world.add_component(near, BoxCollider::default());
        let far = world.create_object("Far", None);
        world.add_component(far, BoxCollider::default());
        world.get_mut::<Transform>(far).unwrap().position = Vec3::new(0.0, 0.0, -5.0);
        world.set_layer(far, 2);

        let hits = PhysicsWorld::raycast_all(
            &world,
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(0.0, 0.0, -1.0),
            100.0,
            u32::MAX,
        );
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].object, near);
        assert_eq!(hits[1].object, far);
        assert!(hits[0].distance < hits[1].distance);
        assert!((hits[0].point - Vec3::new(0.0, 0.0, 0.5)).length() < 1e-4);
        assert!((hits[0].normal - Vec3::new(0.0, 0.0, 1.0)).length() < 1e-4);

        // Layer mask keeps only objects whose layer bit is set.
        let only_far = PhysicsWorld::raycast_all(
            &world,
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(0.0, 0.0, -1.0),
            100.0,
            1 << 2,
        );
        assert_eq!(only_far.len(), 1);
        assert_eq!(only_far[0].object, far);

        let sphere = PhysicsWorld::overlap_sphere(&world, Vec3::ZERO, 1.0, u32::MAX);
        assert_eq!(sphere, vec![near]);
        let far_sphere =
            PhysicsWorld::overlap_sphere(&world, Vec3::new(0.0, 0.0, -5.0), 1.0, 1 << 2);
        assert_eq!(far_sphere, vec![far]);
        assert!(PhysicsWorld::overlap_sphere(&world, Vec3::ZERO, 1.0, 1 << 2).is_empty());
    }
}
