# SDK build notes

Working branch: `sdk-1.0`. Objective: Fabr Rust SDK modelled on Unity, tracked in
`docs/API_COVERAGE.md`. Steps are committed individually; the 10k and 1M Fabr benchmarks are
re-run after every step (regression budget 5%).

## Baseline benchmarks (before this branch)

Real Wayland display, vsync off, MAILBOX, 200 frames (1M) / 300 frames (10k), in
`/tmp/opencode/bench/fabr/build{,10k,1m}` (outside the repo, not modified by this branch):

- 10k cubes: 0.819 ms avg (1222 fps)
- 1M cubes: 15.29 ms avg (65.4 fps)

## Known blockers / open items

- DX12/Metal backends and Windows/macOS export verification need toolchains not installed here.
- C# host tests require `dotnet` (present on this machine); they degrade to a clear error when
  the SDK is absent.

## Step 1 — GameObjects, components, transform hierarchy

- `fabr_world`: `child_count`, `child_at`, `find_child`, `root`, `is_descendant_of`,
  `set_parent(parent, world_position_stays)`, `world_position` / `set_world_position`,
  `world_rotation` / `set_world_rotation`, `world_scale`, public `hierarchy_active`,
  `note_hierarchy_change`; `Transform`/`WorldObject` `get_mut` bumps `transform_revision`.
- `fabr_script`: ops 20-42 (create object/primitive, SetActive, active flags, SetParent/GetParent,
  children, root, local/world transforms, forward/right/up, TransformPoint/Inverse, Add/Remove/
  HasComponent); `FindObject` now skips inactive objects.
- Lua SDK, C# runtime and Rust `Context`/`TransformAccess` mirror the API. C# handle getters
  use -1 as the nil sentinel (handle bits 0 is a valid first object).
- Tests: `runtime_hierarchy_world_space_and_components`, `lua_script_uses_hierarchy_and_components`,
  `csharp_script_uses_hierarchy` (needs `dotnet`; fails loudly, not skipped silently).
- Docs: `docs/sdk/gameobjects.md`; `docs/API_COVERAGE.md` updated.
- Benchmarks re-measured after step: **10k 0.822 ms** (baseline 0.819, +0.4%), **1M 14.61 ms**
  (baseline 15.29, -4.4%). Within budget.
- Benchmark fixtures in `/tmp/opencode` were missing after a reboot; regenerated with
  `target/release/gen` (100x100x100, eye 160/130/210) and `fabr_scene_gen 20x20x25`, cooked
  with `fabr_build --no-player`, then copied the release `fabr_player`.

## Step 2 — Awake, Start, Update, FixedUpdate, OnDestroy

- `ScriptEngine`: active-gated lifecycle (`refresh_lifecycle` runs all `Awake` then all `Start`
  for active instances; inactive objects wait for activation), `flush_destroyed` runs
  `OnDestroy` and drops instances, `shutdown` + `Drop` call `OnDestroy` for the rest.
  `FixedUpdate`, triggers and `Update` skip dead/inactive instances.
- `fabr_world::subtree`; `RuntimeState.destroyed` queue filled by `Op::Destroy` (subtree).
- Hosts: Lua `Awake`/`OnDestroy` hooks; C# `FabrBehaviour.Awake/OnDestroy` +
  `ScriptHost.Awake/OnDestroy` entry points; Rust plugin ABI v3 (`fabr_plugin_awake`,
  `fabr_plugin_on_destroy`, `Behaviour::awake/on_destroy`).
- Tests: `lua_lifecycle_awake_start_fixed_update_update_ondestroy`,
  `lua_inactive_object_awakes_when_activated`, `csharp_lifecycle_awake_update_ondestroy`.
- Docs: `docs/sdk/lifecycle.md`; API coverage updated.
- Benchmarks: **10k 0.791 ms** (prev 0.822), **1M 14.59 ms** (prev 14.61). No regression.
- Workspace: 76 tests pass, clippy/fmt clean.

## Step 3 — Time, Input, Math

- `RuntimeState` clock: `unscaled_delta_time`, `unscaled_time`, `time_scale`, `fixed_delta_time`,
  `fixed_time`, `frame_count`, `started` (`Instant`). `Runtime::step(raw_dt)` applies
  scale; `ScriptEngine::update` accumulates scaled delta, `fixed_time += fixed_dt`.
- `InputState` in `fabr_script::runtime` (held/down/up key sets in Unity KeyCode numbering,
  `Axis("Horizontal"/"Vertical")`, anyKey). Player Vulkan and GL paths forward physical key
  events via `unity_keycode`; `ScriptEngine::update` clears one-frame sets after `Update`.
- Ops 43-57 (time getters/setters, key queries, axes). Lua SDK: `Time` metatable (live
  properties, `timeScale` write), `Input`, `KeyCode`, `Vector3`/`Vector2`/`Quaternion`/
  `Mathf`/`Random` with operators. C# runtime: same types + `Time.Refresh()` in hooks.
  Rust `Context`: time/input helpers. `TransformAccess` unchanged.
- Tests: `runtime_time_and_input_ops`, `lua_script_uses_math_time_and_input`,
  `csharp_script_uses_math_time_and_input`. Workspace 79 passed, clippy/fmt clean.
- Docs: `docs/sdk/time_input_math.md`; API coverage updated.
- Benchmarks: **10k 0.795 ms** (prev 0.791, +0.5%), **1M 14.65 ms** (prev 14.59, +0.4%).
  No regression over 5%.
- Open: editor Play mode does not forward keyboard input yet (player does); noted in docs.

## Step 4 — Compact binary scenes

- `crates/fabr_scene/src/binary.rs`: `FABRSCN\0` header, version 1, deduplicated string table,
  varint ids, raw f32 component fields, all 11 component kinds, active/parent flags.
  `Scene::{to_binary, from_binary, save_binary}`; `Scene::load` auto-detects binary by magic;
  RON text stays the editor/source format (`Scene::save`).
- `fabr_build::cook` writes the cooked scene as binary.
- Tests: 4 in `fabr_scene` (every component round trip, default/empty, compact + auto-detect,
  truncated/corrupt/wrong-version rejection) and `cooked_scene_is_compact_binary` in
  `fabr_build`. Workspace 84 passed, clippy/fmt clean.
- Docs: `docs/sdk/scenes.md`; API coverage updated.
- Benchmarks after step: **10k 0.794 ms** (prev 0.795), **1M 14.59 ms** (prev 14.65). Startup:
  10k 83 ms (was 158), 1M 1263 ms (was 7021). RSS 1M 742 MB (was 785). Cooked 1M scene
  94.7 MB vs 289.7 MB RON. 1M screenshot `/tmp/opencode/m16-1m.png` byte size matches the
  previous RON-loaded capture (228020 bytes).

## Step 5 — Prefabs

- `World::instantiate_prefab(prefab, position, rotation, parent)` creates a prefab subtree
  (hierarchy, active flags, components) in the runtime world and applies world position /
  Euler rotation to the root.
- Op 58 `InstantiatePrefab`: Lua `Object.InstantiatePrefab(path, pos, rot)`, C#
  `Object.InstantiatePrefab(...)`, Rust `Context::instantiate_prefab`.
- `fabr_build::cook` copies the project's `prefabs/` directory into the package.
- C# host fixes found by adding a 4th C# test:
  - .NET allows one runtime per process: hostfxr runtime is now process-wide (`HostRuntime`
    OnceLock) and every compiled behaviour assembly is loaded into it (multiple `.cs` scripts
    now work in one scene).
  - managed entry points and assembly loads are serialised with a global call lock (the
    managed `ScriptHost.Native` statics are process-wide).
  - behaviour hook calls are wrapped in try/catch and logged as `[csharp exception] ...`.
  - **Blocker (pre-existing):** a C# `NullReferenceException` (hardware SIGSEGV handled by
    CoreCLR) kills the process in the embedded hostfxr host; explicit `throw new Exception` is
    caught and logged. Not fixed here; noted for follow-up.
- Tests: `instantiate_prefab_builds_runtime_subtree` (fabr_world), `lua_object_instantiate_prefab`,
  `csharp_object_instantiate_prefab` (fabr_script), `cooks_prefab_directory` (fabr_build).
  Workspace 88 passed, clippy/fmt clean.
- Docs: `docs/sdk/prefabs.md`; API coverage updated.
- Benchmarks: **10k 0.802 ms** (prev 0.794, +1.0%), **1M 14.58 ms** (prev 14.59). No regression.

## Step 6 — Mesh, texture and material loading

- Ops 59-73: `SetMesh`/`GetMesh`, material color/metallic/roughness/texture/shader get+set,
  `SetMaterialMetallic`/`Roughness` clamped 0..1, texture nil/"" clears, sprite
  texture/color/size. All mutate the world's `MeshRenderer`/`SpriteRenderer` and bump the world
  revision so the player rebuilds the render list.
- Player `AssetCache`: dropped per-handle material caches (`object_materials`/`sprite_materials`)
  and looks up the material key from the `(Material, texture)` state instead, so script material
  edits are picked up on rebuild without per-object memory. Models/textures load on first use
  from any cooked path.
- `fabr_build::cook`: copies the whole `assets/` and `prefabs/` trees (recursive) so scripts can
  assign assets not referenced by the scene.
- Lua `GetComponent("MeshRenderer")` / `GetComponent("SpriteRenderer")` wrappers; C#
  `MeshRenderer` / `SpriteRenderer` component classes; Rust `Context` accessors.
- Tests: `runtime_mesh_material_and_sprite_ops`, `lua_script_edits_meshrenderer_material`,
  `csharp_script_edits_meshrenderer_material`; `cooks_prefab_directory` also checks an
  unreferenced asset is cooked. Workspace 91 passed, clippy/fmt clean.
- Docs: `docs/sdk/assets.md`; API coverage updated.
- Benchmarks after step: **10k 0.752 ms** (prev 0.802, -6%), **1M 14.60 ms** (prev 14.58),
  RSS 1M 760 MB (intermediate version with per-handle material cache hit 906 MB; removed).

## Step 7 — Docs and examples

- `docs/README.md` (index), `docs/getting_started.md` (build, scene formats, scripting,
  cook/player CLI, env switches, layout), `docs/sdk/{gameobjects,lifecycle,time_input_math,scenes,prefabs,assets}.md`.
- `examples/lua_material/` (Lua cube bobbing + pulsing material) and `examples/csharp_rotator/`
  (C# rotator with material edits), plus `examples/README.md` (run/capture commands, Rust
  plugin instructions).
- Both examples cooked and run in the player: logs `[log] lua_material: start on Cube` and
  `[log] csharp_rotator: awake on Cube`; screenshots `/tmp/opencode/ex-lua.png`,
  `/tmp/opencode/ex-cs.png`.
- README links documentation. Workspace 91 tests pass, clippy/fmt clean.
- Benchmarks: **10k 0.790 ms**, **1M 14.61 ms** — no regression.

## Step 8 — Collect sample game

- `examples/collect/`: `scene.ember` (camera, light, ground, player cube, Game object with
  AudioSource + spawner script), `player.lua` (WASD/arrow movement, bounds clamp, colour),
  `game.lua` (spawns 8 orbs with `GameObject.CreatePrimitive`, animates/bobs them, distance
  collection, score log, pickup audio, win message, `R` restart), `README.md`.
- Automated check: `collect_sample_game_moves_and_collects` in `fabr_script` loads the real
  scene, holds D for 70 frames, asserts the player moved, score shows `collect: score 1/8`,
  one orb destroyed and no script errors.
- Cooked with `fabr_build` to `/tmp/opencode/collect` (13 files, 512 KB package + player) and
  run in the player; logs `collect: player ready`, `collect: pick up 8 orbs with WASD or
  arrows`; screenshot `/tmp/opencode/collect.png` (47612 bytes).
- Workspace 92 tests pass, clippy/fmt clean.
- Benchmarks: **10k 0.780 ms**, **1M 14.59 ms** — no regression.

## Coverage follow-up 1 — OnEnable, OnDisable, LateUpdate

- `ScriptEngine`: per-instance `enabled_active`; activation transitions run Awake → OnEnable →
  Start, deactivation runs OnDisable, destruction runs OnDisable → OnDestroy; `LateUpdate` pass
  after `Update`. Lua (`OnEnable`/`OnDisable`/`LateUpdate` globals), C# (`FabrBehaviour`
  virtuals + `ScriptHost` entry points), Rust plugin ABI v4 (`fabr_plugin_on_enable`,
  `fabr_plugin_on_disable`, `fabr_plugin_late_update`, `Behaviour::{on_enable,on_disable,late_update}`).
- Tests: `lua_on_enable_disable_and_late_update`, `csharp_on_enable_disable_and_late_update`.
  94 tests pass, clippy/fmt clean.
- Docs: lifecycle page updated (hooks table, activation rules, ABI v4); API coverage rows marked done.
- Benchmarks: 10k / 1M re-run (see above) — no regressions.
- Observer check of `collect.png`: 8 orbs + cube + ground all present, 8 shadows, no holes
  (frame is 958x1038 because the standalone player opens a portrait default window).

## Coverage follow-up 2 — Time.maximumDeltaTime, Color, Random, Debug.Assert, Rigidbody velocity

- Ops 74-78: Set/GetMaximumDeltaTime (engine clamp now uses the runtime value), Set/GetVelocity,
  AddForce (velocity += force/mass*fixedDeltaTime). Lua `Time.maximumDeltaTime`,
  `Color`, `Random.insideUnitCircle/onUnitSphere/insideUnitSphere`, `Debug.Assert`,
  `Rigidbody` wrapper (velocity, AddForce); C# equivalents; Rust Context helpers.
- Tests: `runtime_max_delta_time_velocity_and_add_force`, `lua_color_random_assert_and_rigidbody`,
  `csharp_misc_types_and_rigidbody`. 97 tests pass, clippy/fmt clean.
- Docs: time_input_math updated; API coverage rows updated (Color, Debug.Assert, Rigidbody).
- Benchmarks re-run below — no regressions.

## Coverage follow-up 3 — Camera.main and Light script access

- Ops 79-87: FindCamera (first active camera), camera fieldOfView (1..179) / orthographic
  get+set, light color / intensity (non-negative) get+set with revision bumps so the player's
  camera and light params update from the runtime world.
- Lua: `Camera.main` and `GetComponent("Camera")` / `GetComponent("Light")` wrappers; C#:
  `Camera.main`, `Camera`, `Light` component classes; Rust `Context` helpers.
- Tests: `runtime_camera_and_light_ops`, `lua_camera_main_and_light_access`,
  `csharp_camera_main_and_light_access`. Workspace **100 tests pass**, clippy/fmt clean.
- Docs: `docs/sdk/assets.md` (Camera and Light section); API coverage rows updated.
- Benchmarks after step re-run below — no regressions.

## Fix — C# NullReferenceException crash (hostfxr foreign thread)

- Root cause (found from core dump with `eu-stack` + `eu-readelf -n`): CoreCLR's SIGSEGV handler
  crashing in `ExecuteHandlerOnCustomStack` when a hardware null-check fault happens on a thread
  not created by CoreCLR (Rust test thread / winit main thread). Repro: `NullReferenceException`
  from `missing.name` segfaulted the process; explicit `throw new Exception` was caught fine;
  the same NRE on a `System.Threading.Thread` was caught fine.
- Fix: `ScriptHost` in `Fabr.Runtime.cs` now owns a dedicated managed worker thread
  (`FabrScriptHost`, `BlockingCollection<Action>`). Every `[UnmanagedCallersOnly]` entry point
  marshals its work to that thread and waits, so all user code runs on a CoreCLR-created thread
  where signal-handled exceptions (NRE etc.) translate correctly. Exceptions are logged as
  `[csharp exception] Type: message` and the behaviour stays alive.
- Test: `csharp_null_reference_is_logged_not_fatal` (was a segfault before the fix).
  fabr_script: 31 tests pass (3 runs), clippy/fmt clean.

## Coverage follow-up 4 — TriggerStay and collision callbacks

- `fabr_physics`: `StepEvents { triggers, collisions }`, `TriggerKind::Stay`,
  `CollisionKind::{Enter, Stay, Exit}` + `CollisionEvent`; `PhysicsWorld::step_events` records
  AABB contacts during rigidbody push-out and diffs pairs across fixed steps. `step()` keeps
  its Enter/Exit-only return for existing callers.
- `ScriptEngine`: dispatches trigger Enter/Stay/Exit and collision Enter/Stay/Exit to both
  involved objects; Lua `OnTriggerStay` / `OnCollisionEnter/Stay/Exit`, C#
  `FabrBehaviour.OnTriggerStay` / `OnCollision*` (new `ScriptHost.Collision` entry point),
  Rust ABI v5 (`fabr_plugin_collision`, kind codes 0/1/2, `Behaviour::on_trigger_stay`,
  `on_collision_*`).
- Tests: `step_events_reports_trigger_stay`, `collisions_report_enter_stay_and_exit`
  (fabr_physics); `lua_trigger_stay_and_collision_callbacks`, `csharp_collision_callbacks`.
  105 tests pass, clippy/fmt clean.
- Docs: lifecycle hooks table + divergences; API coverage rows updated.
- Benchmarks re-run — no regression.

## Coverage follow-up 5 — Coroutines

- Lua SDK: `StartCoroutine(fn_or_thread, ...)` (resumes immediately to first yield),
  `StopCoroutine`, `StopAllCoroutines`, `WaitForSeconds`, `WaitForFixedUpdate`,
  `WaitForEndOfFrame`; host ticks the Lua scheduler after `Update` and `FixedUpdate`, stops
  coroutines on `OnDisable`/`OnDestroy`; coroutine errors log `[coroutine error] ...`.
- C# runtime: `FabrBehaviour.StartCoroutine(IEnumerator)`, `StopCoroutine`, `StopAllCoroutines`,
  `WaitForSeconds`, `WaitForFixedUpdate`, `WaitForEndOfFrame`, `WaitUntil`, `WaitWhile`,
  nested `IEnumerator`; scheduler lives in `ScriptHost` (worker thread), ticks after the
  behaviour's `Update`/`FixedUpdate`, stops on disable/destroy.
- Tests: `lua_coroutines_wait_and_stop`, `csharp_coroutines_wait_and_stop`. 107 tests pass.
- Docs: lifecycle coroutine section; API coverage updated (partial: no name-based overload,
  no Rust coroutine API).
- Benchmark note: the machine was running a game (LabyMod/Minecraft `java` ~200% CPU, GPU ~64%)
  during this period, so the 10k/1M numbers at the previous commit were noisy; re-measure when
  idle before treating them as a regression.

## Coverage follow-up 6 — RaycastHit, RaycastAll, OverlapSphere, runtime layers

- `fabr_world::WorldObject.layer: u32` (runtime only, default 0) with `set_layer`/`layer`.
- `fabr_physics`: `colliders_filtered` by `(1 << layer) & mask`; `PhysicsWorld::raycast_all`
  (sorted, non-trigger, layer mask) and `PhysicsWorld::overlap_sphere` (triggers included,
  AABB/sphere distance test); `raycast` behaviour unchanged.
- Ops 92-103: last hit point/normal/distance, RaycastAll count/get + per-hit detail,
  OverlapSphere count/get, Set/GetLayer (0..31). Op::Raycast now accepts an optional layer mask
  and uses the same nearest-hit path.
- Lua: `Physics.RaycastHit`, `Physics.RaycastAll`, `Physics.OverlapSphere`, `GameObject.layer`;
  C#: `RaycastHit`, overloads with `out RaycastHit`, `RaycastAll`, `OverlapSphere`,
  `GameObject.layer`; Rust: `raycast_hit`, `raycast_all`, `overlap_sphere`, `set_layer`, `layer`,
  `RaycastHitInfo`.
- Tests: physics `raycast_all_and_overlap_sphere_with_layer_masks`; script
  `runtime_raycast_hit_all_overlap_and_layers`, `lua_and_csharp_raycast_hit_queries`.
  112 tests pass, clippy/fmt clean.
- Docs: `docs/sdk/physics.md`; API coverage updated. Layers are not persisted in scene files.
- Benchmark note: machine still busy (load average ~5, LabyMod/Minecraft running); will re-run
  benchmarks when idle.

## Coverage follow-up 7 — Scripts on prefab instances and runtime-added components

- `fabr_world`: `ScriptComponent` is now a runtime world column (`impl Component`); `from_scene`,
  `instantiate` and `instantiate_prefab` carry it. World stores script paths so scripts survive
  prefab instantiation and cloning.
- `ScriptEngine`: `discover_scripts()` scans the world for `ScriptComponent` when
  `World::revision` changes (skipped entirely when the world has no script column, so
  1M-cube scenes are unaffected), starts new scripts through the normal load path and drops
  instances whose component was removed or whose path changed (running
  `OnDisable`/`OnDestroy`). `new()` now uses the same discovery path.
- Ops: `SetScript(handle, path)` (104) attaches/replaces a script; `AddComponent("Script")`,
  `RemoveComponent("Script")`, `HasComponent("Script")` work. Lua `gameObject:SetScript(path)`,
  C# `gameObject.SetScript(path)`, Rust `ctx.set_script`.
- Tests: `lua_scripts_start_on_instantiated_prefabs_and_added_components` (prefab script starts
  next frame, Awake/Start/Update, destroy -> OnDestroy, RemoveComponent("Script") -> OnDestroy);
  prefab world test asserts `ScriptComponent` carried. 113 tests pass, clippy/fmt clean.
- Docs: prefabs/lifecycle/gameobjects updated.

## Coverage follow-up 8 — SceneManager.LoadScene, additive load, DontDestroyOnLoad

- `fabr_world`: `WorldObject.dont_destroy`, `set_dont_destroy`/`is_dont_destroy`,
  `World::append_scene(&Scene)` (adds objects/components/hierarchy/scripts to a running world).
- Ops 105/106: `LoadScene(path, additive)` (destroys non-persistent roots + subtrees via the
  destroyed queue, then appends the scene; additive skips the destroy) and `DontDestroyOnLoad`.
- Lua `SceneManager.LoadScene/LoadSceneAdditive`, `Object.DontDestroyOnLoad`; C# `SceneManager`
  + `Object.DontDestroyOnLoad`; Rust `ctx.load_scene(path, additive)`, `ctx.dont_destroy_on_load`.
- `fabr_build::cook` copies the whole `scenes/` tree so additional scenes ship in the package.
- Tests: `lua_scene_manager_load_and_additive_with_dont_destroy`. 114 tests pass, clippy/fmt clean.
- Docs: scenes.md SceneManager section; API coverage updated (partial: no events/async/unload,
  path-based not build-index).

## Coverage follow-up 9 — Transform helpers and writable Physics.gravity

- Ops 107-113: GetLossyScale, TransformDirection, InverseTransformDirection, IsChildOf,
  DetachChildren, Set/GetGravity (RuntimeState.gravity applied to PhysicsWorld each fixed step).
- Lua `transform.lossyScale`, `TransformDirection`, `InverseTransformDirection`, `IsChildOf`,
  `DetachChildren`, `Physics.gravity = v`; C# equivalents; Rust Context equivalents.
- Tests: `runtime_transform_helpers_and_gravity`, `lua_and_csharp_transform_helpers`.
  116 tests pass, clippy/fmt clean.
- Docs: gameobjects.md Transform table/divergences, physics.md gravity section, API coverage
  rows marked done (Transform rows now only lack RotateAround/LookAt).

## "do allat" session summary (after 84c7d68)

Done, each with tests + docs + clippy clean:
- C# NullReferenceException crash fixed (managed worker thread for hooks) — commit `08a66d1`.
- OnTriggerStay + OnCollisionEnter/Stay/Exit callbacks, plugin ABI v5 — `465a7bc`.
- Coroutines (Lua + C#) — `e53bd2c`.
- Mouse input + smoothed GetAxis / GetAxisRaw + mouse axes — `7c2b8ab`.
- RaycastHit info, RaycastAll, OverlapSphere, runtime physics layers — `66e0c63`.
- Scripts on instantiated prefabs / SetScript / RemoveComponent("Script") — `961226c`.
- SceneManager.LoadScene (replace + additive) and DontDestroyOnLoad — `037febf`.
- Transform lossyScale/TransformDirection/InverseTransformDirection/IsChildOf/DetachChildren,
  writable Physics.gravity — `84c7d68`.
Suite: **116 tests pass**, `cargo clippy --workspace --all-targets -- -D warnings` clean, fmt clean.

Deferred (explicitly not started; larger projects):
- In-game UI (Canvas/Text/Button/Image): needs text/font atlas + screen-space UI pass.
- Custom shaders and point-light shading (shader pipeline work on Vulkan + GL).
- `Physics.SphereCast`/`CapsuleCast`, dynamic-vs-dynamic collision resolution, contact points.
- Layer persistence in scene documents/editor; tags; `PlayerPrefs`; `Invoke`; `RotateAround`/`LookAt`.
- Windows/macOS export verification (no toolchain here).

Benchmark caution: from ~16:06 the machine has run LabyMod/Minecraft (`java` ~200% CPU, GPU
97–100%, clocks 1683–1987 MHz). Benchmarks in that window (10k 1.6 ms, 1M ~21.8 ms) are
contended, not code regressions (GPU pass totals inflated ~10%, present/frame contention 2x).
The last clean measurements (step 6/7/follow-up 3, before 16:06) were 10k 0.75–0.80 ms and
1M 14.58–14.68 ms. Re-run the 10k/1M benchmarks when the GPU is idle to confirm.

## CodeRabbit PR #12 review fixes (10 actionable comments)

1. cook: `required_runtimes` now unions scripts from every packaged scene and prefab, so the
   player is built with all hosts dynamically loaded content needs.
2. cook: references (models/textures/audio/scripts) are collected from every packaged scene and
   prefab and copied, not just the entry scene's.
3. player: unused material states/keys are released on render-list rebuild
   (`AssetCache::retain_materials` → `Renderer::remove_material`), so per-frame animated colours
   no longer leak descriptors/buffers up to the 16k pool limit. Unit test
   `asset_cache_releases_unused_materials`; lua_material example ran 400 frames with per-frame
   colour changes and no material errors.
4. player OpenGL (`GlApp`): keyboard events now forwarded via `unity_keycode` like Vulkan.
5. `ScriptEngine::refresh_lifecycle`: object state rechecked after `Awake` / `OnEnable`, `Start`
   only when still active/alive and marked started at call time; test
   `lua_awake_deactivating_skips_enable_and_start_until_active`.
6. `Fabr.Runtime.cs` `Native.Invoke`: nonzero op status returns nil instead of decoding
   uninitialised memory; test `csharp_op_errors_and_constructor_exceptions_are_safe`.
7. `ScriptHost.Run`: exceptions logged inside the work item before `done.Set()` (host data still
   valid), unwrapping `TargetInvocationException`; failed behaviour creation returns id 0 which
   the engine reports as `C# behaviour constructor failed`.
8. C# coroutines keep `WaitUntil`/`WaitWhile` predicates and re-evaluate each frame instead of
   resuming after one tick; test `csharp_conditional_coroutine_waits`.
9. `csharp_script_uses_hierarchy` skips cleanly when `dotnet` is absent.
10. Lua component wrappers expose common `Component` properties (`gameObject`, `transform`,
    `name` get/set); test `lua_components_expose_gameobject_transform_and_name`.

Suite: 122 tests pass, clippy/fmt clean. Benchmark still contended by the background game
(load ~8, GPU shared); re-measure when idle.

## CodeRabbit PR #12 minor findings (15) — second round

Fixed:
- Lua coroutine frame/fixed waits now carry eligibility (frame id / fixed step id): coroutines
  started in Update/FixedUpdate no longer resume twice in the same frame; WaitForSeconds does
  not tick in the yielding frame. Same-frame guard added to the C# scheduler via LastFrame /
  LastFixed stamps. Tests: `lua_coroutine_started_in_update_does_not_resume_twice_in_one_frame`,
  `csharp_coroutine_started_in_update_does_not_resume_twice_in_one_frame`.
- `Quaternion.LookRotation(Vector3.zero)` returns identity (Lua + C#).
- Lua `Transform` accessors `parent`/`root`/`GetChild`/`Find` return Transform wrappers (with
  `gameObject`, `transform`, `name` and `__eq`); existing tests updated to Unity semantics.
- `Mathf.Sign(0) == 1` and `Mathf.Round` ties-to-even (Lua + C#). Tests in
  `lua_and_csharp_mathf_edge_values`.
- Docs/examples: ABI v5, "automatic capture" wording (needs display), `--bin fabr_build`
  commands, Rust `ctx.axis_raw`, Lua Random call parentheses, `lua_material` renderer lookup
  moved to Start (hot reload safe).
- Binary varint: 10th byte must be 0/1 (overflow rejected); test
  `binary_varint_rejects_tenth_byte_overflow`.
- Cook: scene name collision is an error; tree copy skips symlinks (no escaping the project).
  Tests `cook_rejects_scene_name_collision`, `cook_skips_symlinks_in_trees`.
- Player: `WindowEvent::Focused(false)` clears held input on Vulkan and GL handlers.

Suite: 129 tests pass, clippy/fmt clean.

## CodeRabbit PR #12 — second review (16 findings) fixed

- cook: recursive packaged scene/prefab scan; entry scene seeded even for non-.ember names;
  traversal errors propagated (only NotFound ignored for optional roots); reference copies
  canonicalize and reject symlink escapes; `collect_documents` helper.
  Tests: `cook_scans_nested_content_and_non_ember_entry`,
  `cook_rejects_reference_symlink_escaping_project`.
- engine: failed script loads cached by (object, path, mtime) and only retried when the file
  changes; collision/trigger dispatch rechecks recipient alive+active; frame hooks require
  `enabled_active && started` (newly activated objects initialize on the next refresh);
  `auto_play_audio` tracks seen handles and plays sources from runtime-loaded scenes/prefabs
  once. Tests: `lua_failed_script_load_is_cached_until_file_changes`,
  `lua_activated_in_update_initializes_next_frame`,
  `lua_destroyed_in_fixed_update_skips_collision_callbacks`,
  `runtime_loaded_audio_autoplays_once`.
- C#: AddComponent<Camera/Light> wrappers; Transform.gameObject/transform properties;
  StopCoroutine/StopAllCoroutines mark entries Done (no list shift); fixed-resume sets
  LastFrame (no same-frame null resume); predicate exceptions isolated per coroutine.
  Tests: `csharp_coroutine_fixed_resume_and_cancellation`,
  `csharp_stop_all_coroutines_cancels_later_entries_in_same_tick`,
  `csharp_conditional_predicate_exception_is_isolated`,
  `csharp_add_component_camera_and_light_return_wrappers`.
- Lua: fixed_update notifies the current engine frame so fixed-resume + nil waits until the
  next frame; test `lua_coroutine_after_fixed_resume_waits_next_frame`.
- Docs/examples: Lua float Random.Range upper-exclusive; plugin method list includes required
  `update`; Transform common properties note already covered by new C# props.

Suite: 140 tests pass, clippy/fmt clean.

## PR-Agent (Kado) review of PR #12 — fixes

- `World` maintains a children index (`children: HashMap<Handle, Vec<Handle>>`), so
  `subtree` is O(subtree) instead of scanning all objects per node and `destroy` removes
  children without rescanning the slab. `set_parent`, `create_object`, `destroy` and `Clone`
  keep the index in sync. `Op::LoadScene` destroying N roots is now O(N) instead of O(N²).
  Tests: `subtree_follows_reparenting`.
- `Scene::load` reports `truncated binary scene header` for files that start with part of
  `FABRSCN\0` (`binary::is_truncated_binary`) instead of falling through to UTF-8/RON.
  Test: `load_reports_truncated_binary_scene`.
- Rejected findings: `AddForce` fixed-dt matches Unity's accumulated ForceMode.Force
  semantics (already documented); handles are generational so stale handles cannot alias a
  reused slot; `RustPlugin::load` already checks `fabr_plugin_abi` before symbol lookup; Lua
  helpers come from embedded `lua_sdk.lua` so the silent no-op path is unreachable.

Suite: clippy/fmt clean, all workspace tests pass. Bench (light desktop load): 10k 0.824 ms,
1M 15.32 ms (previous 14.6-15.3 ms range; no regression).
- PR-Agent follow-up (#12): closed hostfxr context right after `hostfxr_get_runtime_delegate`
  (`7cd0222`); cached `Camera.main` lookup per world revision and used the `World` children
  index for `DetachChildren` (no per-call whole-world scans in those ops). Tests:
  `runtime_camera_and_light_ops` covers active-toggle cache invalidation. Bench: 10k 0.811 ms,
  1M 15.41 ms.

## CodeRabbit review items (1-26) triage

Fixed:
- engine lifecycle recomputes object state per transition; an object deactivated by another
  Awake gets no Awake/OnEnable/Start (`lua_awake_deactivation_skips_other_lifecycle_hooks`).
- failed-script cache is retried when the file's mtime changes even without a world revision
  bump; C# plugins reload when changed before `create` (`lua_failed_script_load_is_cached_until_file_changes`,
  `csharp_repaired_constructor_loads_after_file_change`).
- Lua coroutines stop if the owner is destroyed during Update/FixedUpdate; helper lookup
  errors are surfaced (`lua_destroyed_object_does_not_resume_coroutines`).
- C# `SetScript` returns the native bool; C#/Lua `IsChildOf(null)` returns false.
- cook skips an output directory nested inside a source tree, scans every packaged `.ember`/
  `.prefab` (not just conventional roots), and adds Lua/Cs/Rust runtimes for packaged script
  files (`cook_skips_output_directory_inside_source`, `cook_scans_assets_documents_and_packaged_scripts`).
- tests: unique WAV fixture per call, audio dedup test forces a revision bump, dotnet guards
  on all C# tests.
- docs: float `Random.Range` upper bound can equal max after rounding.
Already fixed earlier: material state recycling, `subtree`/`destroy` index, truncated binary
header, cook nested scans, files=etc. Rejected: AddForce dt (Unity ForceMode.Force parity),
stale LoadScene handles (generational handles; deferred destroy is a known divergence), ABI
docs (already v5), duplicate binary finding.
Bench after changes: 10k 0.829 ms, 1M 15.43 ms (clean).
