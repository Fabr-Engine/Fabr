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

Milestone 1: window, editor shell and a Vulkan-rendered 3D cube in the viewport.

- editor: winit + egui panels (Hierarchy, Inspector, Project, Scene viewport)
- renderer: raw Vulkan (ash) — swapchain, offscreen viewport target, depth, lit cube pass,
  egui painter on the same Vulkan device (no egui backend crates)
- headless capture: `FABR_EDITOR_SHOT=out.png FABR_EDITOR_SHOT_FRAME=30 cargo run -p fabr_editor`
  under `xvfb-run` writes the final frame to PNG

## Layout

- `crates/fabr_math` — vectors, quaternions, matrices (glam), camera helpers.
- `crates/fabr_core` — generational handles, object slab.
- `crates/fabr_render` — Vulkan layer, swapchain, scene pass, egui painter.
- `crates/fabr_editor` — editor app (winit window, egui panels, frame loop).

## Licences

MIT OR Apache-2.0. Bundled font: Inter Regular, SIL Open Font License 1.1
(`assets/fonts/Inter-LICENSE.txt`).
