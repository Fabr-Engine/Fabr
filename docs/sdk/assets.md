# Meshes, textures and materials

Assets live under the project root with their relative paths baked into scenes, prefabs and
scripts:

- **Models**: glTF / GLB (`assets/models/*.glb`), imported by `fabr_asset::load_model`
  (bakes node transforms, merges primitives, generates normals when missing). Built-in
  primitives: `Cube`, `Sphere`, `Plane`.
- **Textures**: PNG (`assets/textures/*.png`), decoded to RGBA8 by `fabr_asset::load_png`.
- **Audio**: WAV PCM16 (`assets/audio/*.wav`).
- **Materials**: `Material { shader, base_color (RGBA), metallic, roughness, texture }` with
  `ShaderKind::Pbr`, `Unlit` and `Sprite` (alpha-blended 2D sprite pipeline). Defaults follow
  Unity's Standard shader: white base colour, metallic 0, roughness 0.5.

The cook step copies the whole `assets/` and `prefabs/` trees into the game package, so any
asset a script names at runtime (`assets/models/crate.glb`, `assets/textures/checker.png`) is
present in the player. The player loads models/textures on first use (`AssetCache`), creates a
GPU material per unique `(Material, texture)` state, and rebuilds its render list whenever the
world revision changes – so script edits to meshes and materials show up immediately.

## Script API

`MeshRenderer` (requires the object to have one; add with `AddComponent("MeshRenderer")`):

| Unity | Lua (`GetComponent("MeshRenderer")`) | C# (`GetComponent<MeshRenderer>()`) | Rust (`Context`) |
|---|---|---|---|
| `MeshFilter.sharedMesh.name` | `mesh` get/set (`"Cube"`, `"Sphere"`, `"Plane"` or model path) | `mesh` | `mesh(h)` / `set_mesh(h, spec)` |
| `Material.color` | `color` (`Vector3` RGB) | `color` | `material_color(h)` / `set_material_color(h, v)` |
| `Material.SetFloat("_Metallic")` (simplified) | `metallic` 0..1 | `metallic` | `set_material_metallic(h, v)` |
| `Material.SetFloat("_Glossiness")` (simplified) | `roughness` 0..1 | `roughness` | `set_material_roughness(h, v)` |
| `Material.mainTexture` | `texture` (PNG path or `nil`/`""`) | `texture` | `material_texture(h)` / `set_material_texture(h, Option<&str>)` |
| `Material.shader` | `shader` (`"Pbr"`, `"Unlit"`, `"Sprite"`) | `shader` | `material_shader(h)` / `set_material_shader(h, name)` |

`SpriteRenderer` (2D quads on the XY plane, orthographic camera):

| Lua (`GetComponent("SpriteRenderer")`) | C# (`GetComponent<SpriteRenderer>()`) | Rust (`Context`) |
|---|---|---|
| `texture = path` | `texture = path` | `set_sprite_texture(h, Some(path))` |
| `color = Vector3(r,g,b)` | `color = Vector3` | `set_sprite_color(h, v)` |
| `size = Vector2(w,h)` | `SetSize(w, h)` | `set_sprite_size(h, w, h)` |

```lua
local renderer = gameObject:GetComponent("MeshRenderer")
renderer.mesh = "Sphere"
renderer.color = Vector3(0.9, 0.3, 0.2)
renderer.metallic = 0.6
renderer.roughness = 0.25
renderer.texture = "assets/textures/checker.png"
renderer.shader = "Pbr"
```

```csharp
MeshRenderer r = gameObject.GetComponent<MeshRenderer>();
r.mesh = "Sphere";
r.color = new Vector3(0.9f, 0.3f, 0.2f);
r.metallic = 0.6f;
r.texture = "assets/textures/checker.png";
```

```rust
ctx.set_mesh(obj, "Sphere");
ctx.set_material_color(obj, Vec3::new(0.9, 0.3, 0.2));
ctx.set_material_texture(obj, Some("assets/textures/checker.png"));
```

Values are validated: `SetMesh` rejects empty names, `SetMaterialShader` rejects unknown
shader names, metallic/roughness are clamped to 0..1, colours are clamped to non-negative,
and operating on an object without the component returns an error (Lua script error, C#
default value + logged exception-free no-op, Rust `()`).

## Camera and Light

| Unity | Lua | C# | Rust (`Context`) |
|---|---|---|---|
| `Camera.main` | `Camera.main` (component wrapper) | `Camera.main` | `ctx.camera_main()` (handle) |
| `Camera.fieldOfView` | `cam.fieldOfView` (1..179) | `cam.fieldOfView` | `ctx.camera_fov(h)` / `set_camera_fov` |
| `Camera.orthographic` | `cam.orthographic` | `cam.orthographic` | `ctx.camera_orthographic(h)` / `set_camera_orthographic` |
| `Light.color` | `light.color` (`Vector3` RGB) | `light.color` | `ctx.light_color(h)` / `set_light_color` |
| `Light.intensity` | `light.intensity` (≥ 0) | `light.intensity` | `ctx.light_intensity(h)` / `set_light_intensity` |

`Camera.main` returns the first active object with a `Camera` component. Cameras are fetched
with `GetComponent("Camera")` / `GetComponent<Camera>()`, lights with
`GetComponent("Light")` / `GetComponent<Light>()`. The player reads camera and directional
light state from the runtime world every frame, so script edits apply immediately. FOV must be
1..179 degrees, colours are clamped to non-negative, intensity to non-negative.

```lua
local cam = Camera.main
cam.fieldOfView = 75
local sun = GameObject.Find("Directional Light"):GetComponent("Light")
sun.intensity = 2.0
sun.color = Vector3(1.0, 0.85, 0.6)
```

```csharp
Camera.main.fieldOfView = 75f;
Light sun = GameObject.Find("Directional Light").GetComponent<Light>();
sun.intensity = 2f;
sun.color = new Vector3(1f, 0.85f, 0.6f);
```

Divergences: `Camera.main` only finds `Camera` components on `GameObject`s (no tag); near/far
clip, viewport rect, clear flags and point-light shading are not script-editable.

## Loading details

- `fabr_asset::load_model(path) -> Result<MeshData, String>` and
  `fabr_asset::load_png(path) -> Result<Image, String>` are the loaders used by the player;
  wrong format, missing file and truncated data return errors.
- The player prints `model: <path> (<n> tris)` and `texture: <path> (<w>x<h>)` when it loads
  an asset, and `model error:` / `texture error:` and skips the object on failure.
- Runtime script edits bump the world revision, so the cached render list rebuilds and the
  changed material/mesh is synced to the renderer (Vulkan and OpenGL backends).

## Not implemented

`Resources.Load` for unbundled files, script-visible `Mesh` / `Texture2D` / `Material` asset
objects, custom shaders (fixed built-in PBR/Unlit/Sprite shaders), mipmaps, normal maps,
emission and transparency modes beyond the sprite pipeline.

Tests: `fabr_asset` loader tests (`loads_repo_glb_with_normals_and_uvs`,
`loads_rgb_and_rgba_pngs_as_rgba`, primitives/materials); `runtime_mesh_material_and_sprite_ops`,
`lua_script_edits_meshrenderer_material`, `csharp_script_edits_meshrenderer_material`,
`runtime_camera_and_light_ops`, `lua_camera_main_and_light_access`,
`csharp_camera_main_and_light_access` in `crates/fabr_script/src/lib.rs`;
`cooks_prefab_directory` (unreferenced asset cooked) in `crates/fabr_build/src/lib.rs`.
