# Physics and queries

`fabr_physics` provides AABB box and sphere colliders, gravity integration for dynamic
`Rigidbody`s, AABB push-out against static/kinematic colliders, trigger overlaps and rigidbody
contact callbacks, plus ray and overlap queries.

## Components

- `Rigidbody`: `use_gravity`, `is_kinematic`, `mass`, `velocity`; script `velocity` get/set and
  `AddForce(force)` (`velocity += force / mass * fixedDeltaTime`, kinematic bodies ignore it).
- `BoxCollider`: full local `size`, `is_trigger`.
- `SphereCollider`: `radius`, `is_trigger`.
- Colliders are read from the runtime world each fixed step; transforms are axis-aligned
  bounds from the object's `Transform` (rotation/scale via world matrix, AABB approximation).

## Queries

| Unity | Lua | C# | Rust (`Context`) |
|---|---|---|---|
| `Physics.Raycast(origin, dir, out hit, max, mask)` | `Physics.RaycastHit(origin, dir, max, mask)` → `{object, point, normal, distance}` or `nil` | `Physics.Raycast(origin, dir, out RaycastHit hit, max, mask)` | `ctx.raycast_hit(origin, dir, max, mask)` → `RaycastHitInfo` |
| `Physics.Raycast` (object only) | `Physics.Raycast(origin, dir, max, mask)` → `GameObject` or `nil` | `Physics.Raycast(origin, dir, out GameObject other, max, mask)` / `bool Raycast(...)` | `ctx.raycast(origin, dir, max)` |
| `Physics.RaycastAll` | `Physics.RaycastAll(origin, dir, max, mask)` → array of hit tables, nearest first | `Physics.RaycastAll(origin, dir, max, mask)` → `RaycastHit[]` | `ctx.raycast_all(origin, dir, max, mask)` → `Vec<RaycastHitInfo>` |
| `Physics.OverlapSphere` | `Physics.OverlapSphere(center, radius, mask)` → array of `GameObject` | same → `GameObject[]` | `ctx.overlap_sphere(center, radius, mask)` → `Vec<u64>` |

- Directions are normalised; rays with zero length or non-positive `maxDistance` hit nothing.
- Rays ignore trigger colliders (documented divergence: Unity's default `queriesHitTriggers` is
  true); `OverlapSphere` includes triggers.
- Overlap test: AABB distance to the sphere centre ≤ radius (boxes) or sphere-to-sphere distance.
- `hit.point`, `hit.normal` (world space), `hit.distance` (along the normalised ray) and the hit
  `GameObject` come from the same collider test the solver uses.
- There is no `Physics.SphereCast`, `CapsuleCast`, `CheckSphere` or `Ray` value type yet.

## Layers

`GameObject.layer` is an integer 0..31 (default 0), get/set in Lua
(`gameObject.layer`), C# (`gameObject.layer`) and Rust (`ctx.layer(h)` / `ctx.set_layer(h, n)`).
Every query takes an optional `layerMask` (default all bits, `0xFFFFFFFF`); an object matches
when `(1 << layer) & layerMask != 0`. Values outside 0..31 are rejected.

Layers are **runtime only**: they are not stored in scene documents or prefabs yet, so a scene
starts with every object on layer 0. The editor inspector has no layer field.

## Callbacks

`OnTriggerEnter/Stay/Exit(other)` and `OnCollisionEnter/Stay/Exit(other)` fire after each
fixed step (see `docs/sdk/lifecycle.md`). Collisions are reported for rigidbody-vs-static and
rigidbody-vs-kinematic contacts recorded during push-out resolution; dynamic-vs-dynamic pairs
are not resolved and produce no callbacks.

## Gravity

`Physics.gravity` (default `(0, -9.81, 0)`) is read/write in Lua
(`Physics.gravity = Vector3(0, -20, 0)`), C# (`Physics.gravity = new Vector3(...)`) and Rust
(`ctx.gravity()` / `ctx.set_gravity(v)`). Dynamic bodies with `use_gravity` integrate the
latest value on every fixed step.

## Limitations

- AABB push-out only: no friction, restitution, rotation/torque, sleeping, continuous
  collision, joints, `CharacterController`, `CapsuleCollider`, `MeshCollider` or 2D physics.
- Trigger and collision events carry only the other `GameObject`, not a contact point list.

Tests: `fabr_physics` unit tests (`raycast_returns_nearest_collider`,
`raycast_all_and_overlap_sphere_with_layer_masks`, `triggers_report_enter_and_exit`,
`step_events_reports_trigger_stay`, `collisions_report_enter_stay_and_exit`, body/trigger
tests); `runtime_raycast_hit_all_overlap_and_layers`, `lua_and_csharp_raycast_hit_queries`,
`lua_trigger_stay_and_collision_callbacks`, `csharp_collision_callbacks` in
`crates/fabr_script/src/lib.rs`.
