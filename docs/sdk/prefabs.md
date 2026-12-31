# Prefabs

A prefab is a saved `GameObject` subtree (`fabr_scene::Prefab`): `objects[0]` is the root and
children reference prefab-local parent ids. Files are RON text under `prefabs/*.prefab`.

## Creating

- Editor: select an object, "Save as Prefab" writes `prefabs/<name>.prefab`.
- Code: `Prefab::from_scene(&scene, root_id)` captures the root and all descendants,
  `prefab.save(path)` / `Prefab::load(path)` read and write the file.
- Scene document: `scene.instantiate(&prefab)` adds a copy with fresh ids;
  `scene.instantiate_at(&prefab, position, rotation)` also sets the root transform.

The cook step copies the whole `prefabs/` directory into the game package, so scripts can load
prefabs by relative path (`prefabs/crate.prefab`) in the player as well as in the editor.

## Instantiating at runtime

| Unity | Lua | C# | Rust (`Context`) |
|---|---|---|---|
| `Object.Instantiate(prefab)` | `Object.Instantiate(existingGameObject)` | `Object.Instantiate(original)` | `ctx.instantiate(handle)` |
| `Object.Instantiate(prefab, pos, rot)` | `Object.InstantiatePrefab(path, pos, rot)` | `Object.InstantiatePrefab(path, pos, rot)` | `ctx.instantiate_prefab(path, Some(pos), Some(rot))` |

`Instantiate` (existing object) clones the object and its children under the same parent
(`World::instantiate`). `InstantiatePrefab` loads the `.prefab` file, creates the prefab
subtree in the runtime world (hierarchy, active flags, components) and returns the new root
`GameObject`; `position` is world space, `rotation` is Euler degrees. `World::instantiate_prefab`
also accepts an optional parent handle and returns the root handle.

```lua
local crate = Object.InstantiatePrefab("prefabs/crate.prefab", Vector3(4, 0, 0), Vector3(0, 90, 0))
local lid = crate.transform:GetChild(0)
```

```csharp
GameObject crate = Object.InstantiatePrefab("prefabs/crate.prefab", new Vector3(4f, 0f, 0f), new Vector3(0f, 90f, 0f));
```

```rust
let crate_handle = ctx.instantiate_prefab(
    "prefabs/crate.prefab",
    Some(Vec3::new(4.0, 0.0, 0.0)),
    Some(Vec3::new(0.0, 90.0, 0.0)),
);
```

## Limitations

- Prefab instances are plain copies: no override tracking, no nested prefab references, no
  prefab variants.
- `ScriptComponent`s on prefab roots/children are stored in the runtime world and started by
  the script engine on the frame after instantiation (`Awake`, `OnEnable`, `Start`, then
  `Update`), like scene scripts; destroying the instance runs `OnDisable`/`OnDestroy`.
- Prefab files are RON text (not the binary scene format); the binary scene encoder only
  covers `.ember` scenes.

Tests: prefab tests in `crates/fabr_scene/src/prefab.rs`; `instantiate_prefab_builds_runtime_subtree`
in `crates/fabr_world/src/lib.rs`; `lua_object_instantiate_prefab`,
`csharp_object_instantiate_prefab` in `crates/fabr_script/src/lib.rs`;
`cooks_prefab_directory` in `crates/fabr_build/src/lib.rs`.
