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
