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

Ground-up rebuild in progress (P0 — workspace, core types). See the plan outside the repo.

## Layout

- `crates/fabr_math` — vectors, quaternions, matrices (glam).
- `crates/fabr_core` — generational handles, object slab.
