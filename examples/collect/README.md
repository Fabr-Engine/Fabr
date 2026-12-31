# Collect — sample game

A small complete game built with the Fabr SDK. One Lua script moves the player and another
spawns, animates and counts the pickups.

- **Goal**: collect all 8 glowing orbs.
- **Controls**: move with WASD or the arrow keys. `R` starts a new round after you win.
- **What it shows**: `Awake`/`Start`/`Update` lifecycle, `Input.GetAxis` and
  `Input.GetKeyDown`, `Time.deltaTime`, `Vector3` math, `GameObject.CreatePrimitive`,
  `GameObject.Find`, `Object.Destroy`, `Transform` position/rotation/scale, `MeshRenderer`
  colour/metal/roughness edits, `AudioSource.Play` and `Debug.Log` HUD messages.

Scene layout: a ground plane, a player cube at the origin, a downward-angled camera and a
`Game` object holding the spawner script and the pickup tone.

## Build and run

```sh
cargo run --release -p fabr_build --bin fabr_build -- examples/collect/scene.ember /tmp/opencode/collect
cd /tmp/opencode/collect && ./fabr_player
```

Automatic capture (needs a display or a configured virtual display; the player opens a window):

```sh
cd /tmp/opencode/collect
FABR_PLAYER_SHOT=/tmp/opencode/collect.png FABR_PLAYER_SHOT_FRAME=30 ./fabr_player
```

Expected startup logs:

```
[log] collect: player ready (WASD or arrows to move)
[log] collect: pick up 8 orbs with WASD or arrows
```

Driving the player over an orb logs `collect: score 1/8`, then `2/8`, … and after the last
one `collect: you win! Press R to play again`.

## Automated check

`crates/fabr_script/src/lib.rs` has `collect_sample_game_moves_and_collects`: it loads this
scene, drives the real scripts with synthetic key presses (`D` held for 0.4 s) and asserts the
player moves, collects the nearest orb and logs the score. `crates/fabr_script` tests also
cover the general SDK behaviour the game relies on.
