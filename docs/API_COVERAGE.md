# Unity API coverage

Legend: **done** = implemented, tested and documented; **partial** = some of the area works
(what is missing is listed); **missing** = not implemented.

Names and signatures follow Unity's Scripting API where they fit. Divergences are listed in
the Notes column.

## Core objects

| Area | Status | Notes |
|---|---|---|
| `Object` (name, Instantiate, Destroy) | done | `Object.Instantiate` / `Object.Destroy` in Lua, C#, Rust. Destroying a parent destroys its children. |
| `Object.FindObjectOfType` / `FindObjectsOfType` | missing | |
| `GameObject` (name, transform, activeSelf, SetActive, Find, AddComponent, GetComponent) | done | `Create` / `CreatePrimitive`, `SetActive`, `activeSelf`, `activeInHierarchy`, `AddComponent`, `RemoveComponent`, `HasComponent`, `GetComponent` for component classes; Find skips inactive objects. Docs: `docs/sdk/gameobjects.md`. |
| `GameObject` tags and layers | partial | Runtime `layer` 0..31 (`gameObject.layer`, physics query masks); no tags; layers are not persisted in scenes/prefabs. |
| `GameObject.CompareTag` | missing | |
| `Component` (`gameObject`, `transform`, `name`) | done | Component handles are the owning `GameObject` handle. |
| `Behaviour.enabled` / `isActiveAndEnabled` | missing | |
| `ScriptableObject` | missing | |

## Scripting lifecycle

| Area | Status | Notes |
|---|---|---|
| `Awake` | done | All `Awake` hooks run before any `Start`; inactive objects wake on first activation. Docs: `docs/sdk/lifecycle.md`. |
| `Start` | done | Runs after `Awake`, before the first frame hooks. |
| `Update` | done | `Time.deltaTime` is clamped to 0.3333 s; skipped while the object is inactive. |
| `FixedUpdate` | done | Fixed 0.02 s step, physics stepped before `FixedUpdate`; skipped while inactive. |
| `OnDestroy` | done | Called for scripts on objects removed by `Object.Destroy` (including children) and on scene unload. Lua, C#, Rust. |
| `OnEnable` / `OnDisable` | done | Activation transitions: Awake → OnEnable → Start; OnDisable on deactivation and before OnDestroy. Docs: `docs/sdk/lifecycle.md`. |
| `LateUpdate` | done | Runs after all `Update` hooks each frame. |
| `OnTriggerEnter` / `OnTriggerExit` | done | Argument is the other `GameObject`. |
| `OnTriggerStay` | done | Emitted every fixed step while overlapping. Docs: `docs/sdk/lifecycle.md`. |
| `OnCollisionEnter` / `Exit` / `Stay` | done | Emitted from AABB contacts during rigidbody push-out, to both objects; dynamic-vs-dynamic pairs not resolved (no callbacks); no `Collision` contact data. |
| Coroutines (`StartCoroutine`, `WaitForSeconds`, …) | partial | Lua and C#: `StartCoroutine`, `StopCoroutine`, `StopAllCoroutines`, `WaitForSeconds`, `WaitForFixedUpdate`, `WaitForEndOfFrame` (C# also `WaitUntil`/`WaitWhile`, nested `IEnumerator`). No name-based `StartCoroutine(string)`, no Rust host support. Docs: `docs/sdk/lifecycle.md`. |
| `Invoke` / `InvokeRepeating` / `CancelInvoke` | missing | |
| Script hosts | done | Lua 5.4, C# (Roslyn + hostfxr), Rust cdylib; hot reload in the editor. |

## Transform and hierarchy

| Area | Status | Notes |
|---|---|---|
| `Transform.position` / `localPosition` | done | `position` is world space; `localPosition` is parent-relative. Docs: `docs/sdk/gameobjects.md`. |
| `Transform.rotation` / `localRotation` | done | Euler degrees (inspector order Z-X-Y); `rotation` is world, `localRotation` parent-relative. No quaternion script type yet. |
| `Transform.eulerAngles` / `localEulerAngles` | done | Same as `rotation` / `localRotation` (degrees). |
| `Transform.localScale` / `scale` / `lossyScale` | done | `localScale` (alias `scale`), `lossyScale` (product of local scales down the hierarchy). |
| `Transform.forward` / `right` / `up` | done | World-space unit vectors. |
| `Transform.parent` / `SetParent` / `root` | done | `SetParent` keeps the world position/rotation by default; cycles rejected. World scale not preserved for non-uniform parents (documented). |
| `Transform.childCount` / `GetChild` | done | |
| `Transform.Find` | done | Direct child by name. |
| `Transform.Translate` / `Rotate` | done | `Translate` moves in local space; `Rotate` takes Euler degrees. |
| `Transform.RotateAround` / `LookAt` | missing | |
| `Transform.TransformPoint` / `InverseTransformPoint` | done | |
| `Transform.TransformDirection` / `InverseTransformDirection` | done | Lua/C#/Rust. |
| `Transform.IsChildOf` / `DetachChildren` | done | Lua/C#/Rust. |

## Time

| Area | Status | Notes |
|---|---|---|
| `Time.deltaTime` / `Time.time` | done | |
| `Time.fixedDeltaTime` / `Time.fixedTime` | done | 0.02 s step; `fixedTime` sums fixed steps. |
| `Time.unscaledTime` / `Time.unscaledDeltaTime` | done | Ignore `timeScale`. |
| `Time.timeScale` | done | Scales `deltaTime`, physics and `FixedUpdate` cadence; non-negative. |
| `Time.frameCount` | done | |
| `Time.realtimeSinceStartup` | done | Seconds since the runtime started. |
| `Time.maximumDeltaTime` | done | Clamps the unscaled frame delta (default 0.3333 s); writable in Lua/C#/Rust. |

## Input

| Area | Status | Notes |
|---|---|---|
| `Input.GetKey` / `GetKeyDown` / `GetKeyUp` | done | Unity `KeyCode` numeric values (letters, digits, space, arrows, modifiers, F1–F12). Player window input; editor Play mode not wired yet. |
| `Input.GetAxis` / `GetAxisRaw` | done | `"Horizontal"`/`"Vertical"` (arrows + WASD, `GetAxis` smoothed 10/s, `GetAxisRaw` immediate) and `"Mouse X"`/`"Mouse Y"` pixel deltas. |
| `Input.anyKey` / `anyKeyDown` | done | |
| `Input.GetMouseButton` / `mousePosition` | done | Left/right/middle button get/down/up and window-pixel `mousePosition` in Lua/C#/Rust; forwarded by the player on both backends. |
| `Input.GetButton` / joystick axes | missing | |
| Touch input | missing | |
| New Input System (`InputAction`, …) | missing | |

## Math

| Area | Status | Notes |
|---|---|---|
| `Vector3` | done | Operators, constants, `magnitude`/`normalized`, `Dot`, `Cross`, `Distance`, `Lerp`, `MoveTowards`, `Min`/`Max`, `Scale`, `ClampMagnitude`, `Angle`, `Project`, `Reflect`. Docs: `docs/sdk/time_input_math.md`. |
| `Vector2` | partial | Lua (`Vector2`) and C# (`Vector2`): arithmetic, `magnitude`/`normalized`, `Dot`, `Distance`, `Lerp`. No per-component helpers (`Min`/`Max`/`Scale`). |
| `Quaternion` | partial | Lua and C#: `identity`, `Euler`, `AngleAxis`, `*` (composition and vector rotation), `Inverse`, `Normalize`, `Slerp`, `LookRotation`. Transform setters still take Euler degrees; no Euler getter on Quaternion. |
| `Mathf` | done | `Abs`..`SmoothStep` as listed in `docs/sdk/time_input_math.md`. |
| `Matrix4x4` | missing | No script-facing matrix type. |
| `Ray` / `RaycastHit` | partial | `RaycastHit` with object, point, normal, distance in Lua/C#/Rust; no script `Ray` struct. |
| `Bounds` | missing | |
| `Color` | done | Lua and C# `Color` value type (constants, `Lerp`); material/sprite colour setters still take `Vector3` RGB. |
| `Random` | partial | `value`, `Range` (int/float), `InitState`, `insideUnitCircle`, `onUnitSphere`, `insideUnitSphere`; no `rotation`. |

## Scenes and serialization

| Area | Status | Notes |
|---|---|---|
| Scene document save/load | done | `.ember` RON text format. |
| Compact binary scene format | done | `FABRSCN\0` header, `Scene::to_binary`/`from_binary`/`save_binary`; `Scene::load` auto-detects; cooked packages store binary (1M scene 289.7 MB → 94.7 MB, load 7.0 s → 1.26 s). Docs: `docs/sdk/scenes.md`. |
| `SceneManager` (`LoadScene`, additive, events) | partial | `LoadScene(path)`, `LoadSceneAdditive(path)` (path-based, not build index), `DontDestroyOnLoad`; no scene events, async loading or `UnloadScene`. Docs: `docs/sdk/scenes.md`. |
| `DontDestroyOnLoad` | done | Root objects marked persist across `LoadScene` with their children and script state. |
| `PlayerPrefs` | missing | |
| Undo/redo in editor | done | Snapshot undo stack. |

## Prefabs

| Area | Status | Notes |
|---|---|---|
| Prefab asset (capture, `.prefab` save/load) | done | `fabr_scene::Prefab`, editor "Save as Prefab". |
| `Object.Instantiate(prefab)` at runtime | done | `Object.Instantiate` of an existing object and `Object.InstantiatePrefab(path, position, rotation)` for `.prefab` files in Lua/C#/Rust; `World::instantiate_prefab`; cook copies `prefabs/`. Docs: `docs/sdk/prefabs.md`. |
| Prefab overrides and nested prefabs | partial | Instances are plain copies; no override tracking; prefab scripts start on the next frame. |
| Prefab variants | missing | |

## Assets: mesh, texture, material, audio

| Area | Status | Notes |
|---|---|---|
| glTF/GLB mesh import and built-in primitives | done | Cube, sphere, plane; `.glb`/`.gltf` imported at cook/load. |
| PNG texture import | done | |
| WAV audio import | done | PCM16. |
| PBR and unlit materials | done | `Material`: base colour, metallic, roughness, texture, `ShaderKind::{Pbr, Unlit}`. |
| Script access to renderer/material | done | `MeshRenderer` (mesh, color, metallic, roughness, texture, shader) and `SpriteRenderer` (texture, color, size) in Lua/C#/Rust; edits rebuild the player render list and sync GPU materials. Docs: `docs/sdk/assets.md`. |
| `Resources.Load` / runtime path loading of new files | partial | Cook copies `assets/` and `prefabs/`; the player loads models/textures on first use from any cooked path. No `Resources.Load` API for unbundled files. |
| `Mesh` / `Texture2D` / `Material` script classes | missing | Components are addressed through ops instead of asset objects. |
| Shader authoring / custom shaders | missing | Fixed built-in shaders. |
| Fonts | partial | Fonts are editor UI only; no `Text` component. |

## Rendering

| Area | Status | Notes |
|---|---|---|
| `Camera` (perspective, orthographic, FOV, clip planes) | done | Scene component; first active camera in the world is used. Script access: `Camera.main`, `fieldOfView`, `orthographic` (Lua/C#/Rust). Docs: `docs/sdk/assets.md`. |
| `MeshRenderer` / `MeshFilter` | done | `MeshRenderer.mesh` is a primitive or asset path. |
| `SpriteRenderer` | done | Texture, colour, size; orthographic camera. |
| `Light` (Directional, Point) | partial | Directional lights render with a 4096² shadow map; point lights are stored but not shaded. Script access: `color`, `intensity`. Shadows have a fixed 80×80 m footprint. |
| Shadows | done | Directional shadow map, PCF, GPU culling of casters. |
| Post-processing | partial | Built-in ACES tonemap + gamma HDR pipeline; no volume framework or user post effects. |
| `Camera.main` / `Camera.current` | partial | `Camera.main` returns the first active camera; no `Camera.current` and no tag lookup. |
| `RenderSettings` (skybox, fog, ambient) | missing | Fixed clear colour and ambient. |
| `LineRenderer` / `TrailRenderer` | missing | |
| `SkinnedMeshRenderer` | missing | |
| Backends | partial | Vulkan (primary) and OpenGL 3.3; DX12 and Metal not implemented. |

## Physics

| Area | Status | Notes |
|---|---|---|
| `Rigidbody` (velocity, kinematic, gravity, mass) | partial | `velocity` get/set and `AddForce` in Lua/C#/Rust (immediate `force/mass*fixedDeltaTime`); kinematic/gravity/mass from scene/editor; no continuous force accumulation, torque or inertia. |
| `BoxCollider` / `SphereCollider` | done | Static push-out, triggers. |
| `Physics.Raycast` | partial | `Raycast`, `RaycastAll`, `OverlapSphere` with layer masks and hit info in Lua/C#/Rust; no `SphereCast`/`CapsuleCast`/`CheckSphere`, no layer persistence. Docs: `docs/sdk/physics.md`. |
| `Physics.gravity` | done | Read/write in Lua/C#/Rust; applied every fixed step. |
| `OnTriggerEnter` / `OnTriggerExit` | done | |
| Collisions / `OnCollisionEnter` | partial | `OnCollisionEnter/Stay/Exit` callbacks exist; contact solver is AABB push-out only (no dynamic-vs-dynamic, friction, restitution, contact points). |
| `CharacterController` | missing | |
| Joints, `MeshCollider`, `CapsuleCollider` | missing | |
| 2D physics | missing | |

## Audio

| Area | Status | Notes |
|---|---|---|
| `AudioSource` (clip, volume, loop, playOnAwake, Play, Stop) | done | |
| `AudioSource` pause, pitch, time, isPlaying, spatial blend | missing | |
| `AudioListener` | partial | Marker component; mixing is stereo, no spatialisation. |
| `AudioClip` / `AudioMixer` | missing | WAV PCM16 clips only. |

## Gameplay subsystems

| Area | Status | Notes |
|---|---|---|
| Animation / `Animator` | missing | |
| UI (`Canvas`, `RectTransform`, `Button`, `Text`, `Image`) | missing | Editor UI is egui; no in-game UI toolkit. |
| IMGUI (`OnGUI`) | missing | |
| Navigation / AI | missing | |
| Particle systems | missing | |
| Tilemap / 2D tooling | missing | |
| Video | missing | |
| Networking | missing | |
| Events (`UnityEvent`) | missing | |

## Editor

| Area | Status | Notes |
|---|---|---|
| Hierarchy / Inspector / Project panel | done | egui editor. |
| Play / Pause / Resume / Stop | done | Runs scripts on a runtime world copy. |
| Scene editing with undo/redo | done | |
| Prefab creation | done | "Save as Prefab". |
| Gizmos / scene tools / terrain / animation/UI editors | missing | |
| Build settings UI | partial | `fabr_build` CLI cooks and builds the player; no editor build window. |
| Profiling tools | partial | `BENCH` / `BENCH_PASSES` player output and renderer skip switches. |

## Build and platforms

| Area | Status | Notes |
|---|---|---|
| Cook + export player | done | `fabr_build <scene> <out_dir>`; runtime-only player binary with only used script hosts. |
| Linux player | done | Verified. |
| Windows player | partial | Cross-build path exists; not verified on this machine. |
| macOS player | missing | Not verified (no toolchain). |
| Web / mobile / consoles | missing | |

## Diagnostics

| Area | Status | Notes |
|---|---|---|
| `Debug.Log` / `LogWarning` / `LogError` | done | All three record to the log list; no severity levels. |
| `Debug.Assert` | done | Logs `[assert] <message>` when the condition is false. |
| `Debug.DrawLine` / Gizmos | missing | |
| Script error reporting | done | Errors are captured per script instance and surfaced in the editor/player. |
