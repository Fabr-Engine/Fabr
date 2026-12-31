# Examples

Each folder is a small project: a scene `.ember` file and its scripts. Paths inside scenes are
relative to the repository root, so cook from the repository root.

| Example | Shows | Host |
|---|---|---|
| `lua_material/` | `Awake`/`Start`/`Update`, `MeshRenderer` colour/metallic/roughness edits, `Vector3`, `Time`, `math.sin` | Lua |
| `csharp_rotator/` | C# `FabrBehaviour` with `Awake`/`Start`/`Update`, `Transform.Rotate`, `Mathf.Sin`, material edits | C# |
| `collect/` | complete mini game: move with WASD/arrows, collect pickups, HUD log, restart/win (see `collect/README.md`) | Lua |

Run an example:

```sh
cargo run --release -p fabr_build --bin fabr_build -- examples/lua_material/scene.ember /tmp/opencode/ex-lua
cd /tmp/opencode/ex-lua && ./fabr_player
```

Automatic capture (renders a window and writes one frame, then exits; needs a display or a configured virtual display such as Xvfb):

```sh
cd /tmp/opencode/ex-lua
FABR_PLAYER_SHOT=/tmp/opencode/ex-lua.png FABR_PLAYER_SHOT_FRAME=40 ./fabr_player
```

Expected logs:

- `lua_material`: `[log] lua_material: start on Cube`
- `csharp_rotator`: `[log] csharp_rotator: awake on Cube` (requires `dotnet` for the C# host)

A Rust gameplay plugin example lives in `crates/fabr_spin` (rotates its object and moves a
`Marker` object):

```sh
cargo build --release -p fabr_spin
mkdir -p assets/scripts && cp target/release/libfabr_spin.so assets/scripts/spin_rs.so
# attach Script(script: "assets/scripts/spin_rs.so") to an object in a scene, then cook
```

Rust plugins implement `fabr_script::plugin::Behaviour` (`new`, `awake`, `start`,
`fixed_update`, `update` (required), `late_update`, `on_destroy`, `on_trigger_*`, `on_collision_*`)
and export the ABI v5 entry
points with `export_behaviour!(Type)`.
