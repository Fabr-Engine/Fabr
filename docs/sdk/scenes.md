# Scenes and serialization

A scene document (`fabr_scene::Scene`) is the single source of truth: a flat list of
`GameObject`s with stable `ObjectId`s, hierarchy (`parent`), `active` flag and typed components
(`Transform`, `MeshRenderer`, `Camera`, `Light`, `Script`, `Rigidbody`, `BoxCollider`,
`SphereCollider`, `AudioSource`, `AudioListener`, `SpriteRenderer`).

## Formats

| Format | API | Used by |
|---|---|---|
| RON text `.ember` | `Scene::to_ron_string` / `from_ron_str`, `Scene::save` | human editing, source scenes in `scenes/`, editor auto-save |
| Compact binary `.ember` (`FABRSCN\0` header) | `Scene::to_binary` / `from_binary`, `Scene::save_binary` | cooked game packages (`fabr_build`) |

`Scene::load` sniffs the first bytes: files starting with `FABRSCN\0` are decoded as binary,
everything else as RON text. The extension stays `.ember` so packages and tools do not need to
change paths.

### Binary layout (version 1)

1. `FABRSCN\0` (8 bytes), `u32` version (1), `u32` string count, then each string as
   `u32` length + UTF-8 bytes. The string table deduplicates names, script paths, asset paths
   and texture paths.
2. Scene name (string index), `next_id` (varint), object count (varint).
3. Per object: id (varint), name (string index), flags byte (`bit0` active, `bit1` has
   parent), parent id (varint, only when flagged), component count (varint), components.
4. Components: one tag byte (0 Transform, 1 MeshRenderer, 2 Camera, 3 Light, 4 Script,
   5 Rigidbody, 6 BoxCollider, 7 SphereCollider, 8 AudioSource, 9 AudioListener,
   10 SpriteRenderer) followed by little-endian `f32` fields, `u8` booleans/enums and varint
   string indices. Component order and every field round-trip exactly; object ids, hierarchy
   and inactive objects are preserved.

Decoding rejects a bad magic header, unsupported version, invalid tags, out-of-range string
indices, truncated input and trailing bytes.

### Size

The 1,000,000-cube benchmark scene shrinks from 289.7 MB (RON) to 94.7 MB (binary, 3.1×) and
loads in 1.26 s instead of 7.0 s (startup, GTX 1080 machine, 100 frames, vsync off).

## Example: load and save

```rust
let scene = Scene::load(Path::new("scenes/demo.ember"))?; // RON or binary
scene.save_binary(Path::new("out/demo.ember"))?;          // compact
assert_eq!(Scene::load(Path::new("out/demo.ember"))?, scene);
```

```sh
fabr_build scenes/demo.ember out/demo   # cooks out/demo/scenes/demo.ember as binary
```

## Not implemented (Unity `SceneManager`)

One scene per run; there is no `SceneManager.LoadScene`, additive loading, `DontDestroyOnLoad`
or `PlayerPrefs`. Scenes are loaded once by the player/editor from `game.fabr`.

Tests: `binary_round_trips_every_component`, `binary_round_trips_default_and_empty_scenes`,
`binary_scene_is_compact_and_auto_detected`, `binary_rejects_truncated_and_corrupt_input` in
`crates/fabr_scene/src/lib.rs`; `cooked_scene_is_compact_binary` in
`crates/fabr_build/src/lib.rs`.
