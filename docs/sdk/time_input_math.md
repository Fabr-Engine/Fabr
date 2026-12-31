# Time, Input and Math

## Time

Runtime clock shared by every host (`RuntimeState` / ops 14–15, 43–50).

| Property | Lua | C# | Rust (`Context`) | Notes |
|---|---|---|---|---|
| `Time.deltaTime` | `Time.deltaTime` | `Time.deltaTime` | `ctx.delta_time()` | Frame delta × `timeScale`; inside `FixedUpdate` it is the fixed step. |
| `Time.time` | `Time.time` | `Time.time` | `ctx.time()` | Scaled time since start. |
| `Time.fixedDeltaTime` | `Time.fixedDeltaTime` | `Time.fixedDeltaTime` | `ctx.fixed_delta_time()` | 0.02 s (50 Hz). |
| `Time.fixedTime` | `Time.fixedTime` | `Time.fixedTime` | `ctx.fixed_time()` | Sum of fixed steps. |
| `Time.unscaledDeltaTime` | `Time.unscaledDeltaTime` | `Time.unscaledDeltaTime` | `ctx.unscaled_delta_time()` | Ignores `timeScale`. |
| `Time.unscaledTime` | `Time.unscaledTime` | `Time.unscaledTime` | `ctx.unscaled_time()` | Ignores `timeScale`. |
| `Time.timeScale` | `Time.timeScale = x` | `Time.timeScale = x` | `ctx.set_time_scale(x)` | Scales `deltaTime`, physics accumulator and fixed steps. Non-negative numbers only. |
| `Time.frameCount` | `Time.frameCount` | `Time.frameCount` | `ctx.frame_count()` | Frames advanced (`0` in `Awake`/`Start`). |
| `Time.realtimeSinceStartup` | `Time.realtimeSinceStartup` | `Time.realtimeSinceStartup` | `ctx.realtime_since_startup()` | Wall-clock seconds since the runtime was created. |
| `Time.maximumDeltaTime` | `Time.maximumDeltaTime = x` | `Time.maximumDeltaTime = x` | `ctx.maximum_delta_time()` / `ctx.set_maximum_delta_time(x)` | Clamp for the unscaled frame delta (default 0.3333 s). Must be positive. |

The unscaled frame delta is clamped to `maximumDeltaTime` (default 0.3333 s) before scaling.
`Awake`/`Start` run with `deltaTime = 0`; the first `Update` sees the first frame's delta.
Divergence: there is no `Time.smoothDeltaTime`.

## Input

The player feeds physical key events into `RuntimeState.input`; scripts read the state
through ops 51–57. Key codes use Unity `KeyCode` numbers (`KeyCode.A` = 97, `Alpha0` = 48,
arrows 273–276, `LeftShift` = 304, `F1` = 282, `Space` = 32, `Escape` = 27, …).

| Unity | Lua | C# | Rust |
|---|---|---|---|
| `Input.GetKey(k)` | `Input.GetKey(KeyCode.W)` | `Input.GetKey(KeyCode.W)` | `ctx.key(119)` |
| `Input.GetKeyDown(k)` | `Input.GetKeyDown(KeyCode.W)` | `Input.GetKeyDown(KeyCode.W)` | `ctx.key_down(119)` |
| `Input.GetKeyUp(k)` | `Input.GetKeyUp(KeyCode.W)` | `Input.GetKeyUp(KeyCode.W)` | `ctx.key_up(119)` |
| `Input.GetAxis("Horizontal")` | `Input.GetAxis("Horizontal")` | `Input.GetAxis("Horizontal")` | `ctx.axis("Horizontal")` |
| `Input.GetAxisRaw("Vertical")` | `Input.GetAxisRaw("Vertical")` | `Input.GetAxisRaw("Vertical")` | `ctx.axis_raw("Vertical")` |
| `Input.anyKey` | `Input.anyKey()` | `Input.anyKey` | `ctx.any_key()` |
| `Input.anyKeyDown` | `Input.anyKeyDown()` | `Input.anyKeyDown` | `ctx.any_key_down()` |
| `Input.GetMouseButton(b)` | `Input.GetMouseButton(b)` | `Input.GetMouseButton(b)` | `ctx.mouse_button(b)` |
| `Input.GetMouseButtonDown/Up(b)` | `Input.GetMouseButtonDown(b)` / `Up` | same | `ctx.mouse_button_down/up(b)` |
| `Input.mousePosition` | `Input.mousePosition` (`Vector3`) | `Input.mousePosition` | `ctx.mouse_position()` |

- Built-in axes: `"Horizontal"` = D/Right − A/Left, `"Vertical"` = W/Up − S/Down,
  `"Mouse X"` / `"Mouse Y"` = pointer movement in window pixels since the last frame. Unknown
  axis names return an error (Lua raises a script error; C#/Rust see 0).
- `GetAxisRaw` returns the immediate value (−1/0/1 for keys, pixel delta for the mouse).
  `GetAxis` smooths the key axes toward the raw value at rate 10/s of scaled time (≈0.1 s to
  full speed / back to rest); mouse deltas are already per-frame and are returned unsmoothed.
- `GetKeyDown` / `GetMouseButtonDown` are true for the whole frame the input happened and reset
  after `Update`; `GetKeyUp` / `GetMouseButtonUp` similarly after release.
- Mouse buttons: 0 = left, 1 = right, 2 = middle. `mousePosition` is in window pixels with
  y measured from the top, `z = 0`. The player forwards cursor-move and mouse-button window
  events on both backends.
- Rust plugins use the same numeric key codes through `Context` helpers.
- Divergences: no `GetButton`, joystick/touch layout or new Input System; the editor Play mode
  does not forward window input yet; run the player for keyboard/mouse input.

```lua
function Update()
  local h = Input.GetAxis("Horizontal")
  local v = Input.GetAxis("Vertical")
  transform.position = transform.position + Vector3(h, 0, v) * 5 * Time.deltaTime
  if Input.GetKeyDown(KeyCode.Space) then
    Debug.Log("jump")
  end
end
```

## Math

Available in Lua and C# (Rust plugins use `fabr_math` / glam directly: `Vec3`, `Quat`,
`Mat4`).

### Vector3

Fields `x, y, z`; constructors `Vector3(x, y, z)`; constants `zero`, `one`, `up`, `down`,
`left`, `right`, `forward`, `back`; instance `magnitude`, `sqrMagnitude`, `normalized`
(Lua property), `Normalize()` (Lua `v:Normalize()`), `Set(x, y, z)`. Operators: `+`, `-`,
`*` (scalar or component-wise), `/`, unary `-`, `==`.

Static: `Dot`, `Cross`, `Distance`, `Lerp`, `LerpUnclamped`, `MoveTowards`, `Min`, `Max`,
`Scale`, `ClampMagnitude`, `Angle`, `Project`, `Reflect`.

### Vector2

`Vector2(x, y)`; constants `zero`, `one`, `up`, `down`, `left`, `right`; `magnitude`,
`sqrMagnitude`, `normalized`; `Dot`, `Distance`, `Lerp`; operators `+ - * /`.

### Quaternion

Fields `x, y, z, w`; `Quaternion.identity`; `Quaternion.Euler(x, y, z)` / `Euler(Vector3)`
(Z, then X, then Y — same order as Transform Euler angles); `AngleAxis(angleDegrees, axis)`;
`Inverse(q)`, `Normalize(q)`, `Slerp(a, b, t)`, `LookRotation(forward)` (Lua and C#).
Operators: `q * q` composes rotations, `q * Vector3` rotates a vector.
C# `Quaternion` has `identity` and the same static methods.

### Mathf

`PI`, `Infinity`, `NegativeInfinity`, `Deg2Rad`, `Rad2Deg`, `Epsilon`, `Abs`, `Min`, `Max`,
`Clamp`, `Clamp01`, `Lerp`, `LerpUnclamped`, `InverseLerp`, `MoveTowards`, `Sin`, `Cos`,
`Tan`, `Asin`, `Acos`, `Atan`, `Atan2`, `Sqrt`, `Pow`, `Exp`, `Log`, `Log10`, `Floor`,
`Ceil`, `Round`, `Sign`, `Repeat`, `PingPong`, `Approximately`, `SmoothStep`. `Mathf.Sign(0)`
returns `1` and `Mathf.Round` rounds exact halves to the nearest even integer, matching Unity.

### Random

Lua: `Random.value()`, `Random.Range(min, max)` (integer arguments return an integer in
`[min, max)`; float arguments return a float nominally in `[min, max)`, though floating-point
rounding can produce `max`), `Random.InitState(seed)`,
`Random.insideUnitCircle()`, `Random.onUnitSphere()`, `Random.insideUnitSphere()`.
C#: the same names as properties/methods (`Random.value`, `Random.Range(...)`; float ranges
are nominally upper-exclusive but rounding can produce `max`, `Random.insideUnitCircle`,
`Random.onUnitSphere`, `Random.insideUnitSphere`, `Random.InitState`).
Lua uses a per-state LCG (deterministic across runs); C# uses `System.Random`. Not tied to the
engine (no `Random.rotation`).

### Color

`Color(r, g, b, a)` with `r/g/b/a` fields, constants `white`, `black`, `red`, `green`, `blue`,
`yellow`, `cyan`, `magenta`, `gray`/`grey`, `clear`, and `Color.Lerp`. Lua and C#.

### Debug

`Debug.Log`, `LogWarning`, `LogError`; `Debug.Assert(condition, message)` logs
`[assert] <message>` when the condition is false (Lua `Debug.Assert(cond, msg)`, C#
`Debug.Assert(cond, msg)`). No stack trace or editor break.

### Rigidbody velocity

`Rigidbody.velocity` get/set and `AddForce(force)` are exposed in Lua
(`gameObject:GetComponent("Rigidbody")`), C# (`GetComponent<Rigidbody>()`) and Rust
(`ctx.velocity`, `ctx.set_velocity`, `ctx.add_force`). `AddForce` adds
`force / mass * Time.fixedDeltaTime` to the velocity immediately (no continuous force
accumulation or torque; kinematic bodies ignore it).

Divergences from Unity: no `Matrix4x4`, `Bounds`, `Ray`/`RaycastHit` value types; no
`Vector3Int`; no `Mathf.SmoothDamp`, `AddTorque` or `AddExplosionForce`.

Tests: `runtime_time_and_input_ops`, `runtime_smoothed_axis_and_mouse_ops`,
`lua_script_uses_math_time_and_input`, `csharp_script_uses_math_time_and_input`,
`lua_and_csharp_mouse_input`, `runtime_max_delta_time_velocity_and_add_force`,
`lua_color_random_assert_and_rigidbody`, `csharp_misc_types_and_rigidbody` in
`crates/fabr_script/src/lib.rs`.
