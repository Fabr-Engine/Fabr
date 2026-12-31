# Fabr

A 3D game engine with an integrated editor. Own engine, written in Rust — no fork.

- Scene documents are plain `.ember` text files.
- Gameplay in C# (Unity-shaped API), Lua and Rust.
- Native player export for Linux and Windows.
- MIT OR Apache-2.0.

Documentation: `docs/README.md` (Unity API coverage, SDK reference, getting started) and `examples/`.

## Build

```sh
cargo run -p fabr_editor
```

Requires Rust 1.96 or newer and a Vulkan or DX12 capable GPU.

## Status

Milestone 7 (in progress): OpenGL backend, renderer instancing/culling, directional shadows and
basic post-processing.

- Vulkan renderer: 4096² directional shadow map (depth-only pipeline, 3×3 PCF, bias), HDR
  scene target (`R16G16B16A16_SFLOAT`) and a fullscreen ACES tonemap + gamma post pass into
  the output target; editor and player viewport show the post-processed image
- player: per-object material key cache, cached render list rebuilt only when the world's
  structure changes (`World::revision`), cached camera/light handles, and a direct-to-swapchain
  render path (no egui/UI pass in the player, post pass straight to the swapchain image);
  player binary ~6.9 MB (no scripts) / 7.5 MB (Lua)
- 2D: orthographic `Camera` (`orthographic`, `orthographic_size`), `SpriteRenderer`
  (`texture`, `color`, `size`), `ShaderKind::Sprite` pipeline (alpha-blended, depth-tested,
  no depth write) on Vulkan, `quad()` primitive, sprites rendered in player and editor;
  OpenGL has full parity for these scenes: textures, sprite blending, 4096 PCF shadows,
  ACES tonemap, mesh-keyed asset uploads (`sync_mesh`)
- prefabs / Instantiate: `fabr_scene::Prefab` (capture a subtree, RON `.prefab` files,
  `Scene::instantiate` / `instantiate_at`), `World::instantiate` (clones object + children
  + components), `Object.Instantiate` / `Object.Destroy` in Lua, C# and Rust scripting

- `fabr_render_gl`: own OpenGL 3.3 core backend (glutin + glow, GLX/EGL context): instanced
  PBR/unlit/sprite shaders, PNG texture cache, alpha-blended sprites, 4096 directional shadow
  map (PCF), HDR + ACES tonemap post pass, `sync_mesh` custom mesh uploads; `GlRenderer` API,
  demo binary `gl_demo`; player selects it with `FABR_BACKEND=gl`
- Vulkan `fabr_render`: instanced draws (model matrix as per-instance attributes, grouped by
  mesh+material) and frustum culling; `Renderer::last_draw_calls()`
- player renders through the scene `Camera` component on both backends; material dedup by
  value; physics step skips empty worlds

Milestone 6: game export — cook a scene into a package and build a player with only the script
runtimes the game uses.

- `fabr_build`: scans a scene for referenced models, textures, audio clips and scripts,
  copies them with their relative paths, writes `game.fabr` (name, scene, files, runtimes),
  builds/copies `fabr_player` with `--no-default-features --features <used runtimes>`
  (`fabr_build <scene> <out_dir> [--no-player]`)
- `fabr_player`: standalone runtime (no editor crates): window + Vulkan renderer, loads
  `game.fabr` next to the executable (or `--package`), runs scripts on the fixed-timestep
  engine, renders the runtime world full-window, optional audio output, headless capture via
  `FABR_PLAYER_SHOT` / `FABR_PLAYER_SHOT_FRAME`, `FABR_PLAYER_FRAMES`
- `fabr_script` features: `lua` (mlua) and `rust` (cdylib host) are optional; C# needs no
  engine-side runtime (hostfxr/.NET is external). A scene without Lua scripts produces a
  player with Lua compiled out.
- sample scenes: `scenes/demo.ember` (physics cube + Lua spin + audio clip),
  `scenes/plain.ember` (no scripts)

Milestone 5: own physics and audio.

- `fabr_physics`: AABB box/sphere colliders, ray-AABB/ray-sphere (`Physics.Raycast`),
  gravity integration for `Rigidbody`, AABB collision push-out against static/kinematic
  colliders, trigger enter/exit events, fixed timestep (0.02 s, gravity -9.81)
- scene components: `Rigidbody`, `BoxCollider`, `SphereCollider` (inspector + Add Component)
- scripting: `Op::Raycast`; `Physics.Raycast` in Lua/C#/Rust; `FixedUpdate`,
  `OnTriggerEnter(other)`, `OnTriggerExit(other)` hooks in all three hosts; `ScriptEngine`
  steps physics at the fixed timestep and dispatches trigger events; Rust plugin ABI v2
- `fabr_audio`: WAV PCM16 decoding, software mixer (voices, volume, looping, resampling,
  per-owner stop), cpal output stream; `AudioSource` / `AudioListener` components;
  `AudioSource.Play()/Stop()` in Lua/C#/Rust via ops 17/18; `play_on_awake` starts voices
  with the play session; sample `assets/audio/tone.wav`
- sample scripts: `assets/scripts/phys_check.lua`, `assets/scripts/spin.lua/cs`

Milestone 4: scripting — one shared op table with Lua, C# and Rust hosts.

- `fabr_script`: one op table (`Op` codes + `Value`) executed against the runtime `World`
  (`FindObject`, transform get/set/translate/rotate, name, destroy, `Time`, `Debug.Log`);
  Lua 5.4 host (mlua) with a Unity-shaped SDK (`GameObject.Find`, `transform.position`,
  `transform:Rotate`, `Time.deltaTime`, `Debug.Log`, `Start`/`Update` hooks); Rust cdylib
  host (`libloading`, C ABI `FabrHost` vtable, `Behaviour`/`Context`/`export_behaviour!`,
  hot reload via mtime + reload copy); C# host: compiles `.cs` + embedded `Fabr.Runtime.cs`
  with Roslyn (`csc.dll`, no MSBuild), loads through `hostfxr` (`HostFxr` runtimeconfig,
  `UnmanagedCallersOnly` entry points), Unity-shaped `FabrBehaviour`/`GameObject`/`Transform`/
  `Vector3`/`Time`/`Debug`, hot reload on `.cs` change
- editor: Script component inspector, Play / Pause / Resume / Stop; play mode runs the
  scripts on a runtime `World` copy and renders it (scene document untouched)
- sample: `assets/scripts/spin.lua`, `assets/scripts/spin.cs`, `crates/fabr_spin` (Rust cdylib)

Previous milestones:

Milestone 3: model import, materials and default shaders.

- `fabr_asset`: `MeshData` + primitives (cube, sphere, plane), glTF/GLB import (bakes node
  transforms, merges primitives, generates normals when missing), PNG → RGBA8, `Material`
  (`ShaderKind::Pbr` / `Unlit`, base colour, metallic, roughness, base-colour texture)
- `fabr_scene`: scene document (`GameObject`, `Transform`, `MeshRenderer {mesh, material}`,
  `Camera`, `Light`), RON save/load (`scenes/*.ember`), snapshot undo/redo, hierarchy
- `fabr_world`: runtime instantiation over type-erased SoA columns, snapshot/restore
- `fabr_render`: raw Vulkan (ash) — swapchain, offscreen viewport target with depth; PBR
  (Cook-Torrance GGX + hemispheric ambient) and Unlit pipelines; per-mesh GPU buffers,
  per-material UBO + sampler descriptors, frame UBO (light dir/colour, ambient, camera),
  push-constant MVP + model; egui painter on the same device
- editor: Hierarchy, Inspector (Transform, mesh primitive/asset, shader, colour, metallic,
  roughness, texture path, light, camera, add/remove component), Project panel lists
  `assets/` models and textures (`+` adds a model object), Ctrl+S save, Ctrl+Z/Y undo,
  Delete; viewport renders active `MeshRenderer`s with the first directional light
- headless capture: `FABR_EDITOR_SHOT=out.png FABR_EDITOR_SHOT_FRAME=30 cargo run -p fabr_editor`
  under `xvfb-run`; `FABR_EDITOR_SCENE=path` opens a scene

## Layout

- `crates/fabr_math` — vectors, quaternions, matrices (glam), camera helpers.
- `crates/fabr_core` — generational handles, object slab.
- `crates/fabr_physics` — AABB/sphere colliders, raycasts, rigidbody step, triggers.
- `crates/fabr_audio` — WAV decode, software mixer, cpal output.
- `crates/fabr_build` — cook + package + player build CLI.
- `crates/fabr_player` — exported game runtime binary (Vulkan; `FABR_BACKEND=gl` for OpenGL).
- `crates/fabr_render_gl` — OpenGL 3.3 core backend.
- `crates/fabr_asset` — mesh data, primitives, glTF/PNG import, materials.
- `crates/fabr_script` — shared script op table, Lua host, Rust plugin ABI + loader.
- `crates/fabr_spin` — sample Rust gameplay plugin (cdylib).
- `crates/fabr_scene` — scene document, components, RON, undo.
- `crates/fabr_world` — runtime world: component columns, snapshots.
- `crates/fabr_render` — Vulkan layer, swapchain, PBR/unlit mesh pass, egui painter.
- `crates/fabr_editor` — editor app (winit window, egui panels, frame loop).

## Benchmark harness

Same test scene (grid of unit cubes, camera + directional light, 1280×720) across engines:

- `tools/bench_games.sh [grid] [frames]` — generates the cube grid with `fabr_scene_gen`,
  exports a Fabr player (`fabr_build`), runs it with `FABR_PLAYER_BENCH=1` (frame ms,
  percentiles, startup, RSS, engine-side ms) and exports/runs the Godot 4 Forward+ project in
  `tools/bench_godot/` (`GODOT=/path/to/godot`, `export_presets.cfg` Linux preset; falls back
  to the editor binary when export templates are missing).
- `tools/bench_unity/Bench.cs` — Unity URP counterpart (needs an activated Unity license).
- Results and caveats: `~/notes/fabr/bench/` (real display, Xvfb, 1M-cube runs, pass profiling).

## Licences

MIT OR Apache-2.0. Bundled font: Inter Regular, SIL Open Font License 1.1
(`assets/fonts/Inter-LICENSE.txt`). Sample assets `assets/models/crate.glb` and
`assets/textures/checker.png` are original works generated for this repo.
