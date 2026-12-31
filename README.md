# Fabr

A 3D game engine with an integrated editor. Own engine, written in Rust — no fork.

- Scene documents are plain `.ember` text files.
- Gameplay in C# (Unity-shaped API), Lua and Rust.
- Native player export for Linux and Windows.
- MIT OR Apache-2.0.

## Build

```sh
cargo run -p fabr_editor
```

Requires Rust 1.96 or newer and a Vulkan or DX12 capable GPU.

## Status

Milestone 2: scenes, GameObjects and components, edited live in the editor.

- `fabr_scene`: scene document (`GameObject`, `Transform`, `MeshRenderer`, `Camera`,
  `Light`), RON save/load (`scenes/*.ember`), snapshot undo/redo, hierarchical transforms
- `fabr_world`: runtime instantiation of a scene — object handles over type-erased SoA
  component columns, snapshot/restore
- editor: Hierarchy (create/select/delete), Inspector (edit Transform, mesh, colour, light,
  camera; add/remove components), Ctrl+S save, Ctrl+Z/Y undo/redo, Delete; viewport renders
  every active `MeshRenderer` from the document with the scene's directional light
- renderer: raw Vulkan (ash) — swapchain, offscreen viewport target with depth, lit mesh
  pass (Cube, Sphere, Plane), egui painter on the same Vulkan device
- headless capture: `FABR_EDITOR_SHOT=out.png FABR_EDITOR_SHOT_FRAME=30 cargo run -p fabr_editor`
  under `xvfb-run` writes the final frame to PNG; `FABR_EDITOR_SCENE=path` opens a scene

## Layout

- `crates/fabr_math` — vectors, quaternions, matrices (glam), camera helpers.
- `crates/fabr_core` — generational handles, object slab.
- `crates/fabr_scene` — scene document, components, RON, undo.
- `crates/fabr_world` — runtime world: component columns, snapshots.
- `crates/fabr_render` — Vulkan layer, swapchain, lit mesh pass, egui painter.
- `crates/fabr_editor` — editor app (winit window, egui panels, frame loop).

## Licences

MIT OR Apache-2.0. Bundled font: Inter Regular, SIL Open Font License 1.1
(`assets/fonts/Inter-LICENSE.txt`).
