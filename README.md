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
- `crates/fabr_asset` — mesh data, primitives, glTF/PNG import, materials.
- `crates/fabr_scene` — scene document, components, RON, undo.
- `crates/fabr_world` — runtime world: component columns, snapshots.
- `crates/fabr_render` — Vulkan layer, swapchain, PBR/unlit mesh pass, egui painter.
- `crates/fabr_editor` — editor app (winit window, egui panels, frame loop).

## Licences

MIT OR Apache-2.0. Bundled font: Inter Regular, SIL Open Font License 1.1
(`assets/fonts/Inter-LICENSE.txt`). Sample assets `assets/models/crate.glb` and
`assets/textures/checker.png` are original works generated for this repo.
