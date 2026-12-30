# Repository agent instructions

Fabr is a from-scratch 3D game engine with an editor. No engine framework code is vendored;
crates.io dependencies (wgpu, winit, glam, mlua, …) are fine.

- 3D first; the editor is built alongside every engine milestone, not after it.
- The scene document is the single source of truth: runtime instantiates it, play mode is a
  second world, undo edits the document.
- Performance and development iteration speed are priority 1; build speed (Rust, C#, Lua) is
  priority 2. Measure before/after; keep `tools/bench_builds.sh` numbers.
- SDK additions: check Unity's Scripting API first and mirror its name/signature/behaviour
  where it fits; state divergences. Do not copy Unity source.
- No TODO/FIXME, no placeholder APIs, tests prove behaviour, clippy clean with `-D warnings`.
- Plans and notes live outside the repo in `~/notes/fabr/`.
- Keep build output out of `/tmp` (16 GiB tmpfs); the target dir is in-repo.
