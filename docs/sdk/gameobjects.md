# GameObjects, components and transform hierarchy

Unity-shaped API in Lua, C# and Rust gameplay plugins. Everything below runs through the
shared op table (`crates/fabr_script/src/runtime.rs`).

## GameObject

| Unity | Lua | C# | Rust |
|---|---|---|---|
| `new GameObject("Name")` | `GameObject.Create("Name")` | — | `ctx.create_gameobject("Name")` |
| `GameObject.CreatePrimitive(type)` | `GameObject.CreatePrimitive("Cube")` | `GameObject.CreatePrimitive(PrimitiveType.Cube)` | `ctx.create_primitive("Cube")` |
| `GameObject.Find(name)` | `GameObject.Find(name)` | `GameObject.Find(name)` | `ctx.find(name)` |
| `gameObject.name` | `gameObject.name` | `gameObject.name` | `ctx.object_name()` / `ctx.name(h)` |
| `gameObject.SetActive(bool)` | `gameObject:SetActive(bool)` | `gameObject.SetActive(bool)` | `ctx.set_active(h, bool)` |
| `gameObject.activeSelf` | `gameObject.activeSelf` | `gameObject.activeSelf` | `ctx.active_self(h)` |
| `gameObject.activeInHierarchy` | `gameObject.activeInHierarchy` | `gameObject.activeInHierarchy` | `ctx.active_in_hierarchy(h)` |
| `gameObject.transform` | `gameObject.transform` | `gameObject.transform` | `ctx.transform()` |
| `gameObject.AddComponent<T>()` | `gameObject:AddComponent("Rigidbody")` | `gameObject.AddComponent<Rigidbody>()` | `ctx.add_component(h, "Rigidbody")` |
| `gameObject.GetComponent<T>()` | `gameObject:GetComponent("AudioSource")` | `gameObject.GetComponent<AudioSource>()` | — |
| `gameObject.RemoveComponent<T>()` | `gameObject:RemoveComponent("Rigidbody")` | `gameObject.RemoveComponent("Rigidbody")` | `ctx.remove_component(h, "Rigidbody")` |

`CreatePrimitive` accepts `"Cube"`, `"Sphere"` and `"Plane"` and adds the default collider the
way Unity does (`BoxCollider` for Cube, `SphereCollider` for Sphere; Unity's Plane uses a
MeshCollider, Fabr has none so a Plane gets no collider).

`GameObject.Find` returns the first **active** object with that name (`activeSelf` true and
every ancestor active), like Unity. `AddComponent` accepts `MeshRenderer`, `Camera`, `Light`,
`Rigidbody`, `BoxCollider`, `SphereCollider`, `AudioSource`, `AudioListener`,
`SpriteRenderer` and `Script` (empty script path; use `SetScript(path)` to attach a script
that runs). `RemoveComponent("Script")` stops the script (`OnDisable`/`OnDestroy`) on the next
frame. `Transform` cannot be added or removed at runtime.

`gameObject:SetScript(path)` / `gameObject.SetScript(path)` / `ctx.set_script(handle, path)`
attaches a `.lua`, `.cs` or cdylib script to an object created at runtime; the script engine
discovers it on the next frame and runs `Awake`, `OnEnable`, `Start`, then `Update`.

```lua
local cube = GameObject.CreatePrimitive("Cube")
cube.transform.position = Vector3(2, 1, 0)
cube:AddComponent("Rigidbody")
```

```csharp
GameObject cube = GameObject.CreatePrimitive(PrimitiveType.Cube);
cube.transform.position = new Vector3(2f, 1f, 0f);
cube.AddComponent<Rigidbody>();
```

```rust
if let Some(cube) = ctx.create_primitive("Cube") {
    ctx.transform_of(cube).set_position(Vec3::new(2.0, 1.0, 0.0));
    ctx.add_component(cube, "Rigidbody");
}
```

Component objects returned by `GetComponent` (audio source, camera, light, rigidbody,
mesh renderer, sprite renderer) and the `Transform` wrapper (returned by `transform`,
`transform.parent`, `transform.root`, `GetChild` and `Find`) expose the common `Component`
properties: `gameObject` (the owning GameObject wrapper), `transform` and `name` (writable,
proxies the GameObject name), in Lua and C#.

## Transform

`position`, `rotation` and `eulerAngles` are **world space**: they include the parent chain.
`localPosition`, `localRotation` and `localEulerAngles` are relative to the parent. Rotation is
exposed as Euler degrees in Unity's inspector order (Z, then X, then Y); there is no separate
quaternion value type in Lua or Rust, and C# `Quaternion` is not implemented yet (see
`API_COVERAGE.md`).

| Unity | Lua | C# | Rust (`TransformAccess`) |
|---|---|---|---|
| `position` | `transform.position` | `transform.position` | `position()` / `set_position(v)` |
| `localPosition` | `transform.localPosition` | `transform.localPosition` | `local_position()` / `set_local_position(v)` |
| `rotation` / `eulerAngles` | `transform.rotation`, `.eulerAngles` | same | `rotation_euler()` / `set_rotation_euler(e)` |
| `localRotation` / `localEulerAngles` | `transform.localRotation`, `.localEulerAngles` | same | `local_euler()` / `set_local_euler(e)` |
| `localScale` | `transform.localScale` | `transform.localScale` | `scale()` / `set_scale(v)` |
| `lossyScale` | `transform.lossyScale` | `transform.lossyScale` | `lossy_scale(h)` |
| `forward` / `right` / `up` | `transform.forward` etc. | same | `forward()`, `right()`, `up()` |
| `parent` | `transform.parent` (Transform) | `transform.parent` | `ctx.parent(h)` / `ctx.set_parent(h, parent, stays)` |
| `root` | `transform.root` (Transform) | `transform.root` | `ctx.root(h)` |
| `childCount` | `transform.childCount` | `transform.childCount` | `ctx.child_count(h)` |
| `GetChild(i)` | `transform:GetChild(i)` (Transform) | `transform.GetChild(i)` | `ctx.child(h, i)` |
| `Find(name)` | `transform:Find(name)` (Transform) | `transform.Find(name)` | `ctx.find_child(h, name)` |
| `Translate(delta)` | `transform:Translate(x, y, z)` | `transform.Translate(v)` | `translate(v)` |
| `Rotate(euler)` | `transform:Rotate(x, y, z)` | `transform.Rotate(v)` | `rotate(e)` |
| `TransformPoint(p)` | `transform:TransformPoint(v)` | `transform.TransformPoint(v)` | `transform_point(p)` |
| `InverseTransformPoint(p)` | `transform:InverseTransformPoint(v)` | same | `inverse_transform_point(p)` |
| `TransformDirection(v)` | `transform:TransformDirection(v)` | `transform.TransformDirection(v)` | `transform_direction(h, v)` |
| `InverseTransformDirection(v)` | `transform:InverseTransformDirection(v)` | same | `inverse_transform_direction(h, v)` |
| `IsChildOf(parent)` | `transform:IsChildOf(parent)` | `transform.IsChildOf(parent)` | `is_child_of(h, parent)` |
| `DetachChildren()` | `transform:DetachChildren()` | `transform.DetachChildren()` | `detach_children(h)` |

Behaviour notes:

- `SetParent(parent)` / `parent = x` keeps the world position and rotation (Unity default
  `worldPositionStays = true`); `SetParent(parent, false)` keeps local values.
- Reparenting an object under itself or one of its descendants is rejected with an error.
- `Translate` moves in the object's local axes (world rotation applied), like Unity's
  `Space.Self` default.
- `Rotate` applies Euler degrees in local space (`transform.rotation *= delta`).
- Destroying an object destroys its children, and destroying a parent invalidates the child
  handles.
- `GameObject.Find` and transform lookups use stable generational handles, so destroyed
  objects fail lookups instead of aliasing reused slots.

Divergences from Unity: there is no `RotateAround` / `LookAt`, and no explicit `Transform`
component object separate from a `GameObject` handle. `lossyScale` is the product of local
scales down the hierarchy (ignores rotation skew). `SetParent(..., true)` preserves world
position and rotation but not non-uniform world scale (local scale is kept). C# `Transform.name`
proxies the owning GameObject's name like Unity's `Component.name`.
