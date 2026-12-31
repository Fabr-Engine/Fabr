# Script lifecycle

Every behaviour — Lua (`function Awake() ... end`), C# (`override void Awake()` on
`FabrBehaviour`), Rust (`Behaviour::awake(&mut self, ctx)`) — gets the same hooks in the same
order. The engine (`fabr_script::ScriptEngine`) drives them.

| Hook | When | Notes |
|---|---|---|
| `Awake` | Once, as soon as the object is active for the first time | All `Awake` hooks of active scripts run before any `Start`. Objects that start inactive wait: they run `Awake` the first frame they are active. |
| `OnEnable` | After `Awake`, and each time the object becomes active | Activation transitions are processed at the start of the next frame. |
| `Start` | Once, after `Awake` and `OnEnable`, before the first `Update`/`FixedUpdate` | Runs in scene order. |
| `FixedUpdate` | Every fixed physics step (default 0.02 s) | Physics steps before `FixedUpdate`; `Time.deltaTime` is the fixed step inside the hook. |
| `Update` | Every frame | `Time.deltaTime` is the frame delta clamped to 0.3333 s (Unity `maximumDeltaTime`). |
| `LateUpdate` | Every frame after all `Update` hooks | Same active/dead filtering as `Update`. |
| `OnTriggerEnter(other)` / `OnTriggerStay(other)` / `OnTriggerExit(other)` | After each fixed physics step while a trigger overlap starts / persists / ends | `other` is the other `GameObject`. |
| `OnCollisionEnter(other)` / `OnCollisionStay(other)` / `OnCollisionExit(other)` | After each fixed physics step when a rigidbody starts / keeps / stops touching a non-trigger collider | Sent to both objects' scripts; `other` is the other `GameObject`. |
| `OnDisable` | When the object becomes inactive or is destroyed | Runs before `OnDestroy` when the object is destroyed. |
| `OnDestroy` | When the object is destroyed (`Object.Destroy` or an ancestor destroyed), and on scene unload | The destroyed object already left the world; other objects can still be accessed. |

## Activation

An instance whose object is inactive (`SetActive(false)`, or any ancestor inactive) does not
run `Awake`, `OnEnable`, `Start`, `FixedUpdate`, `Update`, `LateUpdate` or trigger hooks.
Activating runs `Awake` (first time only), `OnEnable`, `Start` (first time only); deactivating
runs `OnDisable` and pauses the frame hooks without losing state. Re-activating runs `OnEnable`
and `Update` again without repeating `Awake`/`Start`. Destroying runs `OnDisable` then
`OnDestroy`.

## Destroying

`Object.Destroy` removes the object and its descendants immediately from the world and queues
`OnDestroy` for every script attached to them; the engine flushes the queue at the end of the
current step (after `FixedUpdate`/trigger dispatch, and after `Update`). Remaining scripts in
the same frame skip dead objects. `ScriptEngine::shutdown` (also called from `Drop`) runs
`OnDestroy` for every remaining script, e.g. when the player exits.

## Example

```lua
function Awake()
  Debug.Log("awake")
end

function Start()
  Debug.Log("start")
end

function FixedUpdate()
  -- physics-step logic
end

function Update()
  Debug.Log("update " .. Time.deltaTime)
end

function OnDestroy()
  Debug.Log("bye")
end
```

```csharp
using Fabr;

public class Lifecycle : FabrBehaviour
{
    public override void Awake() { Debug.Log("awake"); }
    public override void Start() { Debug.Log("start"); }
    public override void FixedUpdate() { }
    public override void Update() { Debug.Log("update " + Time.deltaTime); }
    public override void OnDestroy() { Debug.Log("bye"); }
}
```

```rust
use fabr_script::plugin::{Behaviour, Context};
use fabr_script::export_behaviour;

struct Lifecycle;

impl Behaviour for Lifecycle {
    fn new(_ctx: &Context) -> Self { Self }
    fn awake(&mut self, ctx: &Context) { ctx.log("awake"); }
    fn start(&mut self, ctx: &Context) { ctx.log("start"); }
    fn fixed_update(&mut self, _ctx: &Context, _dt: f32) {}
    fn update(&mut self, ctx: &Context, _dt: f32) { ctx.log("update"); }
    fn on_destroy(&mut self, ctx: &Context) { ctx.log("bye"); }
}

export_behaviour!(Lifecycle);
```

Rust plugin ABI: version 5 (`fabr_plugin_trigger` / `fabr_plugin_collision` take a kind code:
0 = Enter, 1 = Exit, 2 = Stay; `Behaviour` has `on_trigger_*` and `on_collision_*` hooks).

Tests: `lua_lifecycle_awake_start_fixed_update_update_ondestroy`,
`lua_on_enable_disable_and_late_update`, `lua_inactive_object_awakes_when_activated`,
`lua_trigger_stay_and_collision_callbacks`, `csharp_lifecycle_awake_update_ondestroy`,
`csharp_on_enable_disable_and_late_update`, `csharp_collision_callbacks` in
`crates/fabr_script/src/lib.rs`; `step_events_reports_trigger_stay`,
`collisions_report_enter_stay_and_exit` in `crates/fabr_physics/src/lib.rs`.

Divergences from Unity: activation/deactivation hooks are processed at the start of the next
frame rather than instantaneously; collisions are approximated by AABB overlap during the
push-out resolution (dynamic-vs-dynamic pairs are not resolved, so they do not emit collision
callbacks) and there is no contact point/normal data (`other` is the only argument, not a
`Collision` object). Coroutines and `Invoke` are not implemented. `Object.Destroy` removes
the object immediately instead of end-of-frame; `OnDisable`/`OnDestroy` still run at the end
of the step. Hot reload restarts the behaviour (`Awake` is not re-run, `Start` is called on
the fresh instance).
