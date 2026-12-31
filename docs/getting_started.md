# Getting started

Fabr is a Rust 3D game engine with an egui editor, a cooked player and Unity-shaped scripting
in Lua, C# and Rust plugins.

## Requirements

- Rust 1.96+ (`cargo`).
- Vulkan (primary) or OpenGL 3.3 (`FABR_BACKEND=gl`) GPU driver.
- Optional: .NET SDK (`dotnet` on `PATH`) for C# gameplay scripts.

## Build and test

```sh
cargo build --release            # workspace
cargo test --workspace           # 90+ tests, includes Lua/C#/Rust SDK checks
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p fabr_editor         # editor (opens scenes/main.ember; FABR_EDITOR_SCENE=path)
```

## Scene documents

Scenes are `.ember` files. Source scenes are RON text; `Scene::load` also reads the compact
binary encoding (`FABRSCN\0` header) that `fabr_build` writes. See [sdk/scenes.md](sdk/scenes.md).

## Scripting

Attach a `Script` component with a path to a `.lua`, `.cs` or cdylib (`.so`/`.dylib`/`.dll`)
file. All hosts execute the same op table (`crates/fabr_script/src/runtime.rs`) against the
runtime `World`:

- `Awake`, `Start`, `FixedUpdate`, `Update`, `OnDestroy`, `OnTriggerEnter`, `OnTriggerExit`
  ([lifecycle](sdk/lifecycle.md)).
- `GameObject`, `Transform`, components ([gameobjects](sdk/gameobjects.md)).
- `Time`, `Input`, `Vector3`/`Vector2`/`Quaternion`/`Mathf`/`Random`
  ([time_input_math](sdk/time_input_math.md)).
- `Object.Instantiate`, `Object.InstantiatePrefab`, `Object.Destroy` ([prefabs](sdk/prefabs.md)).
- `MeshRenderer` / `SpriteRenderer` material access ([assets](sdk/assets.md)).
- `Physics.Raycast`, `AudioSource.Play/Stop` (see API coverage).

Example (Lua):

```lua
function Awake()
  Debug.Log("awake " .. gameObject.name)
end

function Update()
  local h = Input.GetAxis("Horizontal")
  transform.position = transform.position + Vector3(h, 0, 0) * 6 * Time.deltaTime
end
```

## Cook and run a game

```sh
cargo run --release -p fabr_build --bin fabr_build -- examples/collect/scene.ember /tmp/opencode/collect
cd /tmp/opencode/collect && ./fabr_player
```

`fabr_build` parses the scene, writes `scenes/<name>.ember` in binary form, copies the scene's
referenced files plus the `assets/`, `prefabs/` and `scenes/` trees, writes `game.fabr` (name, scene,
files, runtimes) and builds/copies a `fabr_player` that only includes the script runtimes the
scene uses (Lua and Rust are cargo features; C# is driven by the external .NET runtime).

Player options (environment variables):

- `FABR_BACKEND=gl` — OpenGL backend instead of Vulkan.
- `FABR_AUDIO=0` — no audio device.
- `FABR_PLAYER_SHOT=out.png FABR_PLAYER_SHOT_FRAME=60` — render a frame to a PNG and exit (still opens a window, so it needs a display or virtual display).
- `FABR_PLAYER_FRAMES=n` — exit after `n` frames.
- `FABR_PLAYER_BENCH=1 FABR_PLAYER_BENCH_FRAMES=200 FABR_PLAYER_BENCH_NOSYNC=1` — benchmark
  reporter (`BENCH`, `BENCH_PHASES`, `BENCH_PASSES` lines).
- `--package <dir>` or `FABR_PACKAGE=<dir>` — run a package from another directory.

## Examples

See [../examples/README.md](../examples/README.md). Each example is a scene + script project
root; cook with `fabr_build examples/<name>/scene.ember <out>` and run the player.

## Repository layout

- `crates/fabr_math` — vectors, quaternions, matrices (glam), camera helpers.
- `crates/fabr_core` — generational handles and object slab.
- `crates/fabr_scene` — scene document, components, prefabs, binary encoding, undo.
- `crates/fabr_world` — runtime SoA world, hierarchy, snapshots, prefab instantiation.
- `crates/fabr_asset` — glTF/GLB meshes, PNG textures, materials, WAV audio.
- `crates/fabr_physics` — AABB/sphere colliders, raycasts, rigidbody step, triggers.
- `crates/fabr_audio` — WAV decoding, software mixer, cpal output.
- `crates/fabr_render` — Vulkan renderer (shadows, HDR/ACES, GPU culling).
- `crates/fabr_render_gl` — OpenGL 3.3 backend.
- `crates/fabr_script` — op table, Lua/C#/Rust hosts, `ScriptEngine`.
- `crates/fabr_editor` — egui editor.
- `crates/fabr_player` — standalone player binary.
- `crates/fabr_build` — cook + player build CLI.
- `crates/fabr_spin` — sample Rust gameplay cdylib.

Notes on the current build (benchmarks, open items, blockers) are in `NOTES.md`.
