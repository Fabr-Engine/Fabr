//! Fabr scripting: one shared op table executed by the Lua, C# and Rust (cdylib) hosts.

pub mod csharp_host;
pub mod engine;
pub(crate) mod host_bridge;
#[cfg(feature = "lua")]
pub mod lua;
pub mod plugin;
pub mod runtime;
#[cfg(feature = "rust")]
pub mod rust_host;
pub mod value;

pub use engine::ScriptEngine;
pub use runtime::{Op, Runtime, RuntimeState};
pub use value::Value;

#[cfg(test)]
mod tests {
    use super::*;
    use fabr_math::Vec3;
    use fabr_scene::{Component, MeshRenderer, Scene, ScriptComponent, ShaderKind, Transform};
    use fabr_world::World;
    use std::path::PathBuf;

    fn cube_world() -> (World, u64) {
        let mut world = World::new();
        let cube = world.create_object("Cube", None);
        (world, cube.bits())
    }

    #[test]
    fn runtime_ops_read_and_write_transforms() {
        let (world, cube) = cube_world();
        let rt = Runtime::new(world);
        assert_eq!(
            rt.execute(Op::FindObject, &[Value::Str("Cube".into())])
                .unwrap(),
            Value::Handle(cube)
        );
        assert_eq!(
            rt.execute(Op::FindObject, &[Value::Str("Nope".into())])
                .unwrap(),
            Value::Nil
        );
        rt.execute(
            Op::SetPosition,
            &[Value::Handle(cube), Value::Vec3([1.0, 2.0, 3.0])],
        )
        .unwrap();
        rt.execute(
            Op::Translate,
            &[Value::Handle(cube), Value::Vec3([0.5, -1.0, 0.0])],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetPosition, &[Value::Handle(cube)]).unwrap(),
            Value::Vec3([1.5, 1.0, 3.0])
        );

        rt.execute(
            Op::SetRotationEuler,
            &[Value::Handle(cube), Value::Vec3([0.0, 90.0, 0.0])],
        )
        .unwrap();
        rt.execute(
            Op::Rotate,
            &[Value::Handle(cube), Value::Vec3([0.0, 45.0, 0.0])],
        )
        .unwrap();
        let Value::Vec3(euler) = rt
            .execute(Op::GetRotationEuler, &[Value::Handle(cube)])
            .unwrap()
        else {
            panic!("expected euler vec3");
        };
        assert!((euler[1] - 135.0).abs() < 1e-3, "euler y was {euler:?}");

        rt.execute(
            Op::SetScale,
            &[Value::Handle(cube), Value::Vec3([2.0, 2.0, 2.0])],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetScale, &[Value::Handle(cube)]).unwrap(),
            Value::Vec3([2.0, 2.0, 2.0])
        );

        rt.execute(
            Op::SetName,
            &[Value::Handle(cube), Value::Str("Box".into())],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetName, &[Value::Handle(cube)]).unwrap(),
            Value::Str("Box".into())
        );

        rt.step(0.25);
        assert_eq!(rt.execute(Op::DeltaTime, &[]).unwrap(), Value::Num(0.25));
        assert_eq!(rt.execute(Op::Time, &[]).unwrap(), Value::Num(0.25));

        rt.execute(Op::Destroy, &[Value::Handle(cube)]).unwrap();
        assert!(rt.execute(Op::GetPosition, &[Value::Handle(cube)]).is_err());
    }

    fn temp_script(name: &str, source: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fabr-script-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, source).unwrap();
        path
    }

    fn scripted_scene(path: &std::path::Path) -> Scene {
        let mut scene = Scene::new("test");
        let cube = scene.create_object("Cube", None);
        scene
            .object_mut(cube)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        scene
    }

    #[test]
    fn lua_script_runs_start_and_update() {
        let path = temp_script(
            "spin.lua",
            r#"
            function Start()
                Debug.Log("started " .. gameObject.name)
            end
            function Update()
                transform:Rotate(0, 90 * Time.deltaTime, 0)
                transform.position = Vector3(1, 2, 3)
                local other = GameObject.Find("Cube")
                if other then other.name = "SpinCube" end
            end
            "#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        assert_eq!(engine.script_count(), 1);
        engine.update(0.2);
        assert_eq!(engine.logs(), vec!["started Cube".to_owned()]);

        let world = engine.world();
        let (cube, _) = world
            .objects()
            .find(|(_, o)| o.name == "SpinCube")
            .expect("renamed by script");
        let t = world.get::<Transform>(cube).unwrap();
        assert!((t.position - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-5);
        let euler = t.euler_degrees();
        assert!((euler.y - 18.0).abs() < 1e-2, "euler was {euler:?}");
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn lua_script_reloads_when_file_changes() {
        let path = temp_script(
            "reload.lua",
            "function Update() transform.position = Vector3(1, 0, 0) end",
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        engine.update(0.1);
        {
            let world = engine.world();
            let (cube, _) = world.objects().next().unwrap();
            assert_eq!(
                world.get::<Transform>(cube).unwrap().position,
                Vec3::new(1.0, 0.0, 0.0)
            );
        }

        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(
            &path,
            "function Start() Debug.Log('reloaded') end\nfunction Update() transform.position = Vector3(5, 0, 0) end",
        )
        .unwrap();
        engine.update(0.1);
        assert_eq!(engine.logs(), vec!["reloaded".to_owned()]);
        let world = engine.world();
        let (cube, _) = world.objects().next().unwrap();
        assert_eq!(
            world.get::<Transform>(cube).unwrap().position,
            Vec3::new(5.0, 0.0, 0.0)
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn lua_physics_fixed_step_raycast_and_triggers() {
        use fabr_scene::{BoxCollider, Rigidbody};
        let path = temp_script(
            "phys.lua",
            r#"
            local ticks = 0
            function Start()
                Debug.Log("phys start")
            end
            function FixedUpdate()
                ticks = ticks + 1
            end
            function Update()
                local hit = Physics.Raycast(Vector3(0, 6, 0), Vector3(0, -1, 0), 100)
                if hit then Debug.Log("ray " .. hit.name) else Debug.Log("ray none") end
            end
            function OnTriggerEnter(other)
                Debug.Log("trigger enter " .. other.name)
            end
            function OnTriggerExit(other)
                Debug.Log("trigger exit " .. other.name)
            end
            "#,
        );
        let mut scene = Scene::new("phys");
        let ground = scene.create_object("Ground", None);
        {
            let obj = scene.object_mut(ground).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider {
                size: Vec3::new(20.0, 1.0, 20.0),
                is_trigger: false,
            }));
            obj.transform_mut().position = Vec3::new(0.0, -0.5, 0.0);
        }
        let zone = scene.create_object("Zone", None);
        {
            let obj = scene.object_mut(zone).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider {
                size: Vec3::new(1.0, 1.0, 1.0),
                is_trigger: true,
            }));
            obj.transform_mut().position = Vec3::new(0.0, 2.0, 0.0);
        }
        let cube = scene.create_object("Cube", None);
        {
            let obj = scene.object_mut(cube).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider::default()));
            obj.add_component(Component::Rigidbody(Rigidbody::default()));
            obj.add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
            obj.transform_mut().position = Vec3::new(0.0, 4.0, 0.0);
        }

        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        for _ in 0..60 {
            engine.update(1.0 / 60.0);
        }
        let world = engine.world();
        let (cube_h, _) = world.objects().find(|(_, o)| o.name == "Cube").unwrap();
        let y = world.get::<Transform>(cube_h).unwrap().position.y;
        assert!(
            (y - 0.5).abs() < 0.05,
            "cube rests on ground via scripted physics: {y}"
        );
        let logs = engine.logs();
        assert!(logs.iter().any(|l| l == "trigger enter Zone"), "{logs:?}");
        assert!(logs.iter().any(|l| l == "trigger exit Zone"), "{logs:?}");
        assert!(logs.iter().any(|l| l == "ray Cube"), "{logs:?}");
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&path);
    }

    fn write_test_wav() -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("fabr-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("tone-{n}.wav"));
        let sr = 44100u32;
        let frames = 4410usize;
        let mut data = Vec::new();
        for i in 0..frames {
            let v = ((i as f32 / 20.0).sin() * 0.5 * 32767.0) as i16;
            data.extend_from_slice(&v.to_le_bytes());
            data.extend_from_slice(&v.to_le_bytes());
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&sr.to_le_bytes());
        out.extend_from_slice(&(sr * 4).to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        std::fs::write(&path, out).unwrap();
        path
    }

    #[test]
    fn lua_audio_source_play_stop_and_awake() {
        use fabr_scene::AudioSource;
        let wav = write_test_wav();
        let clip = wav.to_string_lossy().into_owned();

        let mut scene = Scene::new("audio");
        let speaker = scene.create_object("Speaker", None);
        {
            let obj = scene.object_mut(speaker).unwrap();
            obj.add_component(Component::AudioSource(AudioSource {
                clip: Some(clip.clone()),
                volume: 0.8,
                looping: true,
                play_on_awake: true,
            }));
        }
        let engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        assert_eq!(engine.audio().lock().unwrap().active_voices(), 1);
        let rendered = engine.render_audio(256);
        let rms = (rendered.iter().map(|s| s * s).sum::<f32>() / rendered.len() as f32).sqrt();
        assert!(rms > 0.01, "play_on_awake renders audio: rms {rms}");
        drop(engine);

        let path = temp_script(
            "sound.lua",
            r#"
            function Update()
                local src = gameObject:GetComponent("AudioSource")
                if Time.time < 0.05 then
                    src:Play()
                else
                    src:Stop()
                end
            end
            "#,
        );
        let mut scene = Scene::new("audio_script");
        let speaker = scene.create_object("Speaker", None);
        {
            let obj = scene.object_mut(speaker).unwrap();
            obj.add_component(Component::AudioSource(AudioSource {
                clip: Some(clip),
                volume: 1.0,
                looping: true,
                play_on_awake: false,
            }));
            obj.add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        }
        let mut engine = ScriptEngine::new(&scene);
        assert_eq!(engine.audio().lock().unwrap().active_voices(), 0);
        engine.update(0.016);
        assert_eq!(engine.audio().lock().unwrap().active_voices(), 1);
        let rendered = engine.render_audio(64);
        assert!(
            rendered.iter().any(|s| s.abs() > 0.001),
            "script Play produces samples"
        );
        engine.update(0.1);
        assert_eq!(engine.audio().lock().unwrap().active_voices(), 0);
        let rendered = engine.render_audio(64);
        assert!(
            rendered.iter().all(|s| *s == 0.0),
            "script Stop silences the voice"
        );
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn lua_instantiate_and_destroy() {
        use fabr_scene::MeshRenderer;
        let path = temp_script(
            "spawn.lua",
            r#"
            local copy = nil
            local done = false
            function Update()
                if not done and copy == nil then
                    copy = Instantiate(gameObject, Vector3(2, 0, 0), Vector3(0, 45, 0))
                    copy.name = "Clone"
                    Debug.Log("spawned " .. copy.name)
                elseif copy ~= nil and Time.time > 0.1 then
                    Destroy(copy)
                    copy = nil
                    done = true
                    Debug.Log("destroyed")
                end
            end
            "#,
        );
        let mut scene = Scene::new("spawn");
        let cube = scene.create_object("Cube", None);
        {
            let obj = scene.object_mut(cube).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer::default()));
            obj.add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        }
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.05);
        {
            let world = engine.world();
            assert_eq!(world.len(), 2, "clone created");
            let (clone, _) = world
                .objects()
                .find(|(_, o)| o.name == "Clone")
                .expect("clone named");
            assert!(world.has::<MeshRenderer>(clone), "components cloned");
            let t = world.get::<Transform>(clone).unwrap();
            assert_eq!(t.position, Vec3::new(2.0, 0.0, 0.0));
            assert!((t.euler_degrees().y - 45.0).abs() < 1e-2);
        }
        engine.update(0.1);
        assert_eq!(engine.world().len(), 1, "clone destroyed");
        let logs = engine.logs();
        assert!(logs.contains(&"spawned Clone".to_owned()), "{logs:?}");
        assert!(logs.contains(&"destroyed".to_owned()), "{logs:?}");
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn lua_errors_are_reported_not_panicked() {
        let path = temp_script("broken.lua", "function Update( transform:nope() end");
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        assert_eq!(engine.script_count(), 0);
        assert_eq!(engine.errors().len(), 1);
        engine.update(0.1);
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn runtime_hierarchy_world_space_and_components() {
        let rt = Runtime::new(World::new());
        let root = rt
            .execute(
                Op::CreateGameObject,
                &[Value::Str("Root".into()), Value::Nil],
            )
            .unwrap();
        let Value::Handle(root_h) = root else {
            panic!("root handle");
        };
        let child = rt
            .execute(
                Op::CreateGameObject,
                &[Value::Str("Child".into()), Value::Handle(root_h)],
            )
            .unwrap();
        let Value::Handle(child_h) = child else {
            panic!("child handle");
        };
        rt.execute(
            Op::SetLocalPosition,
            &[Value::Handle(child_h), Value::Vec3([1.0, 2.0, 3.0])],
        )
        .unwrap();
        rt.execute(
            Op::SetPosition,
            &[Value::Handle(root_h), Value::Vec3([10.0, 0.0, 0.0])],
        )
        .unwrap();
        rt.execute(
            Op::SetRotationEuler,
            &[Value::Handle(root_h), Value::Vec3([0.0, 90.0, 0.0])],
        )
        .unwrap();
        let Value::Vec3(pos) = rt
            .execute(Op::GetPosition, &[Value::Handle(child_h)])
            .unwrap()
        else {
            panic!("world position");
        };
        for (got, want) in pos.iter().zip([13.0, 2.0, -1.0]) {
            assert!((got - want).abs() < 1e-3, "world position {pos:?}");
        }
        let Value::Vec3(local) = rt
            .execute(Op::GetLocalPosition, &[Value::Handle(child_h)])
            .unwrap()
        else {
            panic!("local position");
        };
        assert_eq!(local, [1.0, 2.0, 3.0]);
        let Value::Vec3(forward) = rt
            .execute(Op::GetForward, &[Value::Handle(child_h)])
            .unwrap()
        else {
            panic!("forward");
        };
        assert!(
            (forward[0] - 1.0).abs() < 1e-3 && forward[1].abs() < 1e-3,
            "{forward:?}"
        );
        let Value::Vec3(euler) = rt
            .execute(Op::GetRotationEuler, &[Value::Handle(child_h)])
            .unwrap()
        else {
            panic!("world rotation");
        };
        assert!((euler[1] - 90.0).abs() < 1e-3, "{euler:?}");
        assert_eq!(
            rt.execute(Op::GetParent, &[Value::Handle(child_h)])
                .unwrap(),
            Value::Handle(root_h)
        );
        assert_eq!(
            rt.execute(Op::GetChildCount, &[Value::Handle(root_h)])
                .unwrap(),
            Value::Num(1.0)
        );
        assert_eq!(
            rt.execute(Op::GetChild, &[Value::Handle(root_h), Value::Num(0.0)])
                .unwrap(),
            Value::Handle(child_h)
        );
        assert_eq!(
            rt.execute(
                Op::FindChild,
                &[Value::Handle(root_h), Value::Str("Child".into())]
            )
            .unwrap(),
            Value::Handle(child_h)
        );
        assert_eq!(
            rt.execute(Op::GetRoot, &[Value::Handle(child_h)]).unwrap(),
            Value::Handle(root_h)
        );
        let Value::Vec3(world_point) = rt
            .execute(
                Op::TransformPoint,
                &[Value::Handle(root_h), Value::Vec3([1.0, 0.0, 0.0])],
            )
            .unwrap()
        else {
            panic!("transform point");
        };
        assert!(
            (world_point[0] - 10.0).abs() < 1e-3 && (world_point[2] + 1.0).abs() < 1e-3,
            "{world_point:?}"
        );

        // Detaching keeps world position and rotation.
        rt.execute(
            Op::SetParent,
            &[Value::Handle(child_h), Value::Nil, Value::Bool(true)],
        )
        .unwrap();
        let Value::Vec3(detached) = rt
            .execute(Op::GetPosition, &[Value::Handle(child_h)])
            .unwrap()
        else {
            panic!("detached position");
        };
        assert!((detached[0] - 13.0).abs() < 1e-3, "{detached:?}");
        assert_eq!(
            rt.execute(Op::GetParent, &[Value::Handle(child_h)])
                .unwrap(),
            Value::Nil
        );

        // Reparenting into a descendant is rejected.
        rt.execute(
            Op::SetParent,
            &[
                Value::Handle(child_h),
                Value::Handle(root_h),
                Value::Bool(false),
            ],
        )
        .unwrap();
        assert!(
            rt.execute(
                Op::SetParent,
                &[
                    Value::Handle(root_h),
                    Value::Handle(child_h),
                    Value::Bool(true)
                ],
            )
            .is_err()
        );

        // Components: CreatePrimitive adds a mesh + collider; Add/Remove/Has round-trip.
        let cube = rt
            .execute(
                Op::CreatePrimitive,
                &[Value::Str("Cube".into()), Value::Nil],
            )
            .unwrap();
        let Value::Handle(cube_h) = cube else {
            panic!("cube handle");
        };
        for kind in ["MeshRenderer", "BoxCollider", "Transform"] {
            assert_eq!(
                rt.execute(
                    Op::HasComponent,
                    &[Value::Handle(cube_h), Value::Str(kind.into())]
                )
                .unwrap(),
                Value::Bool(true),
                "{kind}"
            );
        }
        assert_eq!(
            rt.execute(
                Op::AddComponent,
                &[Value::Handle(cube_h), Value::Str("Rigidbody".into())]
            )
            .unwrap(),
            Value::Bool(true)
        );
        assert_eq!(
            rt.execute(
                Op::RemoveComponent,
                &[Value::Handle(cube_h), Value::Str("Rigidbody".into())]
            )
            .unwrap(),
            Value::Bool(true)
        );
        assert_eq!(
            rt.execute(
                Op::HasComponent,
                &[Value::Handle(cube_h), Value::Str("Rigidbody".into())]
            )
            .unwrap(),
            Value::Bool(false)
        );

        // Activation hides children and Find skips inactive objects.
        rt.execute(Op::SetActive, &[Value::Handle(root_h), Value::Bool(false)])
            .unwrap();
        let child = rt
            .execute(
                Op::CreateGameObject,
                &[Value::Str("Hidden".into()), Value::Handle(root_h)],
            )
            .unwrap();
        let Value::Handle(hidden_h) = child else {
            panic!("hidden handle");
        };
        assert_eq!(
            rt.execute(Op::GetActiveSelf, &[Value::Handle(root_h)])
                .unwrap(),
            Value::Bool(false)
        );
        assert_eq!(
            rt.execute(Op::GetActiveInHierarchy, &[Value::Handle(hidden_h)])
                .unwrap(),
            Value::Bool(false)
        );
        assert_eq!(
            rt.execute(Op::FindObject, &[Value::Str("Hidden".into())])
                .unwrap(),
            Value::Nil
        );
    }

    #[test]
    fn lua_script_uses_hierarchy_and_components() {
        let path = temp_script(
            "hierarchy.lua",
            r#"
function Start()
  local root = GameObject.Find("Root")
  local child = root.transform:Find("Child")
  Debug.Log("child local " .. child.transform.localPosition.x .. "," .. child.transform.localPosition.y .. "," .. child.transform.localPosition.z)
  child.transform.position = Vector3(5, 0, 0)
  Debug.Log("child world " .. child.transform.position.x .. " parent " .. child.transform.parent.name)
  local cube = GameObject.CreatePrimitive("Cube")
  cube.transform.parent = root.transform
  cube.transform.localPosition = Vector3(0, 2, 0)
  Debug.Log("cube world " .. cube.transform.position.x .. "," .. cube.transform.position.y)
  cube:AddComponent("Rigidbody")
  Debug.Log("has rigidbody " .. tostring(cube:HasComponent("Rigidbody")))
  root:SetActive(false)
  Debug.Log("active in hierarchy " .. tostring(child.gameObject.activeInHierarchy))
end
function Update() end
"#,
        );
        let mut scene = Scene::new("test");
        let root = scene.create_object("Root", None);
        scene.object_mut(root).unwrap().transform_mut().position = Vec3::new(0.0, 0.0, 0.0);
        let child = scene.create_object("Child", Some(root));
        scene.object_mut(child).unwrap().transform_mut().position = Vec3::new(0.0, 1.0, 0.0);
        scene
            .object_mut(root)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        let engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(
            logs.contains(&"child local 0.0,1.0,0.0".to_owned()),
            "{logs:?}"
        );
        assert!(
            logs.contains(&"child world 5.0 parent Root".to_owned()),
            "{logs:?}"
        );
        assert!(logs.contains(&"cube world 0.0,2.0".to_owned()), "{logs:?}");
        assert!(logs.contains(&"has rigidbody true".to_owned()), "{logs:?}");
        assert!(
            logs.contains(&"active in hierarchy false".to_owned()),
            "{logs:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_script_uses_hierarchy() {
        let path = temp_script(
            "Hierarchy.cs",
            r#"
using Fabr;

public class Hierarchy : FabrBehaviour
{
    public override void Start()
    {
        Transform child = transform.Find("Child");
        Debug.Log("cs find " + (child != null));
        Debug.Log("cs child local " + child.localPosition.x + "," + child.localPosition.y);
        child.position = new Vector3(5f, 0f, 0f);
        Debug.Log("cs child world " + child.position.x + " parent " + child.parent.name);
        GameObject cube = GameObject.CreatePrimitive(PrimitiveType.Cube);
        cube.transform.parent = transform;
        cube.transform.localPosition = new Vector3(0f, 2f, 0f);
        cube.AddComponent<Rigidbody>();
        Debug.Log("cs cube " + cube.transform.position.y + " rb " + cube.HasComponent("Rigidbody"));
        Debug.Log("cs child count " + transform.childCount + " root " + child.root.name);
        gameObject.SetActive(false);
        Debug.Log("cs active " + cube.activeInHierarchy);
    }

    public override void Update() { }
}
"#,
        );
        let mut scene = Scene::new("test");
        let root = scene.create_object("Root", None);
        let child = scene.create_object("Child", Some(root));
        scene.object_mut(child).unwrap().transform_mut().position = Vec3::new(0.0, 1.0, 0.0);
        scene
            .object_mut(root)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        let engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"cs find True".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs child local 0,1".to_owned()), "{logs:?}");
        assert!(
            logs.contains(&"cs child world 5 parent Root".to_owned()),
            "{logs:?}"
        );
        assert!(logs.contains(&"cs cube 2 rb True".to_owned()), "{logs:?}");
        assert!(
            logs.contains(&"cs child count 2 root Root".to_owned()),
            "{logs:?}"
        );
        assert!(logs.contains(&"cs active False".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn lua_lifecycle_awake_start_fixed_update_update_ondestroy() {
        let path = temp_script(
            "lifecycle.lua",
            r#"
local destroyed = false
function Awake() Debug.Log("awake") end
function Start() Debug.Log("start") end
function FixedUpdate() Debug.Log("fixed") end
function Update()
  Debug.Log("update")
  if not destroyed then
    destroyed = true
    Object.Destroy(gameObject)
  end
end
function OnDestroy() Debug.Log("ondestroy") end
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert_eq!(
            &logs[..2],
            &["awake".to_owned(), "start".to_owned()],
            "{logs:?}"
        );
        engine.update(0.05);
        let logs = engine.logs();
        assert!(
            logs.iter().filter(|l| *l == "fixed").count() >= 2,
            "{logs:?}"
        );
        let pos_update = logs.iter().position(|l| l == "update").unwrap();
        let pos_fixed = logs.iter().position(|l| l == "fixed").unwrap();
        assert!(
            pos_fixed < pos_update,
            "FixedUpdate runs before Update: {logs:?}"
        );
        assert_eq!(
            logs.last().map(String::as_str),
            Some("ondestroy"),
            "{logs:?}"
        );
        assert_eq!(engine.script_count(), 0, "destroyed script is dropped");
        let len = engine.logs().len();
        engine.update(0.05);
        assert_eq!(engine.logs().len(), len, "no Update after OnDestroy");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn lua_inactive_object_awakes_when_activated() {
        let path = temp_script(
            "inactive.lua",
            r#"
function Awake() Debug.Log("awake") end
function Start() Debug.Log("start") end
function Update() Debug.Log("update") end
"#,
        );
        let mut scene = scripted_scene(&path);
        let id = scene.objects[0].id;
        scene.object_mut(id).unwrap().active = false;
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.logs().is_empty(), "{:?}", engine.logs());
        engine.update(0.05);
        assert!(engine.logs().is_empty(), "inactive scripts do not run");
        let handle = engine
            .world()
            .objects()
            .find(|(_, o)| o.name == "Cube")
            .map(|(h, _)| h.bits())
            .unwrap();
        engine
            .runtime()
            .execute(Op::SetActive, &[Value::Handle(handle), Value::Bool(true)])
            .unwrap();
        engine.update(0.05);
        let logs = engine.logs();
        assert_eq!(
            &logs[..3],
            &["awake".to_owned(), "start".to_owned(), "update".to_owned()],
            "{logs:?}"
        );
        engine
            .runtime()
            .execute(Op::SetActive, &[Value::Handle(handle), Value::Bool(false)])
            .unwrap();
        let len = engine.logs().len();
        engine.update(0.05);
        assert_eq!(
            engine.logs().len(),
            len,
            "deactivated script stops updating"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_lifecycle_awake_update_ondestroy() {
        let path = temp_script(
            "Lifecycle.cs",
            r#"
using Fabr;

public class Lifecycle : FabrBehaviour
{
    private bool destroyed;

    public override void Awake() { Debug.Log("cs awake"); }

    public override void Start() { Debug.Log("cs start"); }

    public override void FixedUpdate() { }

    public override void Update()
    {
        Debug.Log("cs update");
        if (!destroyed)
        {
            destroyed = true;
            Object.Destroy(gameObject);
        }
    }

    public override void OnDestroy() { Debug.Log("cs ondestroy"); }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert_eq!(
            &logs[..2],
            &["cs awake".to_owned(), "cs start".to_owned()],
            "{logs:?}"
        );
        engine.update(0.05);
        let logs = engine.logs();
        assert!(logs.contains(&"cs update".to_owned()), "{logs:?}");
        assert_eq!(
            logs.last().map(String::as_str),
            Some("cs ondestroy"),
            "{logs:?}"
        );
        assert_eq!(engine.script_count(), 0);
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn runtime_time_and_input_ops() {
        let rt = Runtime::new(World::new());
        rt.step(0.05);
        assert_eq!(rt.execute(Op::GetFrameCount, &[]).unwrap(), Value::Num(1.0));
        assert!(
            (match rt.execute(Op::Time, &[]).unwrap() {
                Value::Num(n) => n,
                _ => panic!(),
            } - 0.05)
                .abs()
                < 1e-6
        );
        rt.execute(Op::SetTimeScale, &[Value::Num(0.5)]).unwrap();
        rt.step(0.05);
        let Value::Num(delta) = rt.execute(Op::DeltaTime, &[]).unwrap() else {
            panic!();
        };
        assert!((delta - 0.025).abs() < 1e-6, "scaled delta {delta}");
        let Value::Num(unscaled) = rt.execute(Op::GetUnscaledDeltaTime, &[]).unwrap() else {
            panic!();
        };
        assert!((unscaled - 0.05).abs() < 1e-6, "unscaled delta {unscaled}");
        let Value::Num(fixed) = rt.execute(Op::GetFixedDeltaTime, &[]).unwrap() else {
            panic!();
        };
        assert!((fixed - 0.02).abs() < 1e-6);
        assert!(rt.execute(Op::SetTimeScale, &[Value::Num(-1.0)]).is_err());

        rt.input_press(119);
        assert_eq!(
            rt.execute(Op::GetKey, &[Value::Num(119.0)]).unwrap(),
            Value::Bool(true)
        );
        assert_eq!(
            rt.execute(Op::GetKeyDown, &[Value::Num(119.0)]).unwrap(),
            Value::Bool(true)
        );
        assert_eq!(
            rt.execute(Op::GetAxisRaw, &[Value::Str("Vertical".into())])
                .unwrap(),
            Value::Num(1.0)
        );
        assert_eq!(
            rt.execute(Op::GetMouseButton, &[Value::Num(0.0)]).unwrap(),
            Value::Bool(false)
        );
        assert_eq!(rt.execute(Op::AnyKey, &[]).unwrap(), Value::Bool(true));
        rt.input_end_frame();
        assert_eq!(rt.execute(Op::AnyKey, &[]).unwrap(), Value::Bool(true));
        assert_eq!(
            rt.execute(Op::GetKeyDown, &[Value::Num(119.0)]).unwrap(),
            Value::Bool(false)
        );
        rt.input_release(119);
        assert_eq!(
            rt.execute(Op::GetKeyUp, &[Value::Num(119.0)]).unwrap(),
            Value::Bool(true)
        );
        assert_eq!(
            rt.execute(Op::GetKey, &[Value::Num(119.0)]).unwrap(),
            Value::Bool(false)
        );
        assert_eq!(rt.execute(Op::AnyKey, &[]).unwrap(), Value::Bool(false));
        assert!(
            rt.execute(Op::GetAxis, &[Value::Str("No Such Axis".into())])
                .is_err()
        );
    }

    #[test]
    fn lua_script_uses_math_time_and_input() {
        let path = temp_script(
            "math_input.lua",
            r#"
function Start()
  local a = Vector3(1, 2, 3)
  local b = Vector3(4, 5, 6)
  local s = a + b
  Debug.Log(string.format("sum %.1f %.1f %.1f", s.x, s.y, s.z))
  Debug.Log(string.format("dot %.1f", Vector3.Dot(a, b)))
  local c = Vector3.Cross(Vector3.right, Vector3.up)
  Debug.Log(string.format("cross %.1f %.1f %.1f", c.x, c.y, c.z))
  Debug.Log(string.format("mag %.1f len %.1f", Vector3(3, 4, 0).magnitude, Vector3(1, 1, 1).normalized.magnitude))
  Debug.Log(string.format("lerp %.1f", Vector3.Lerp(Vector3.zero, Vector3(10, 0, 0), 0.5).x))
  Debug.Log(string.format("mathf %.1f %.1f %.1f", Mathf.Clamp(15, 0, 10), Mathf.PingPong(3, 2), Mathf.Lerp(0, 10, 0.25)))
  local q = Quaternion.Euler(0, 90, 0)
  local v = q * Vector3.forward
  Debug.Log(string.format("rot %.2f %.2f %.2f", v.x, v.y, v.z))
  local v2 = Vector2(3, 4)
  Debug.Log(string.format("v2 %.1f", v2.magnitude))
  Debug.Log(string.format("fixed %.2f scale %.1f frame %d", Time.fixedDeltaTime, Time.timeScale, Time.frameCount))
  Time.timeScale = 0.5
  Debug.Log(string.format("scale %.1f", Time.timeScale))
end

function Update()
  if Input.GetKeyDown(KeyCode.W) then
    Debug.Log("w down " .. Input.GetAxisRaw("Vertical"))
  end
  if Input.GetKey(KeyCode.D) then
    Debug.Log("d held " .. Input.GetAxisRaw("Horizontal"))
  end
  Debug.Log(string.format("delta %.3f time %.3f", Time.deltaTime, Time.time))
end
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        let expect = [
            "sum 5.0 7.0 9.0",
            "dot 32.0",
            "cross 0.0 0.0 1.0",
            "mag 5.0 len 1.0",
            "lerp 5.0",
            "mathf 10.0 1.0 2.5",
            "rot 1.00 0.00 0.00",
            "v2 5.0",
            "fixed 0.02 scale 1.0 frame 0",
            "scale 0.5",
        ];
        for line in expect {
            assert!(
                logs.contains(&line.to_owned()),
                "missing {line:?} in {logs:?}"
            );
        }
        engine.runtime().input_press(119);
        engine.runtime().input_press(100);
        engine.update(0.05);
        let logs = engine.logs();
        assert!(logs.contains(&"w down 1.0".to_owned()), "{logs:?}");
        assert!(logs.contains(&"d held 1.0".to_owned()), "{logs:?}");
        assert!(
            logs.contains(&"delta 0.025 time 0.025".to_owned()),
            "{logs:?}"
        );
        engine.update(0.05);
        let logs = engine.logs();
        assert_eq!(
            logs.iter().filter(|l| *l == "w down 1.0").count(),
            1,
            "GetKeyDown fires once: {logs:?}"
        );
        assert!(
            logs.contains(&"delta 0.025 time 0.050".to_owned()),
            "{logs:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_script_uses_math_time_and_input() {
        let path = temp_script(
            "MathInput.cs",
            r#"
using System.Globalization;
using Fabr;

public class MathInput : FabrBehaviour
{
    public override void Awake()
    {
        Debug.Log("cs awake delta " + Time.deltaTime.ToString("0.###", CultureInfo.InvariantCulture));
    }

    public override void Start()
    {
        Vector3 a = new Vector3(1f, 2f, 3f);
        Vector3 b = new Vector3(4f, 5f, 6f);
        Vector3 s = a + b;
        Debug.Log("cs sum " + s.x + " " + s.y + " " + s.z);
        Debug.Log("cs dot " + Vector3.Dot(a, b));
        Vector3 c = Vector3.Cross(Vector3.right, Vector3.up);
        Debug.Log("cs cross " + c.x + " " + c.y + " " + c.z);
        Debug.Log("cs mag " + new Vector3(3f, 4f, 0f).magnitude);
        Quaternion q = Quaternion.Euler(0f, 90f, 0f);
        Vector3 v = q * Vector3.forward;
        Debug.Log("cs rot " + v.x.ToString("0.##", CultureInfo.InvariantCulture) + " " + v.z.ToString("0.##", CultureInfo.InvariantCulture));
        Debug.Log("cs mathf " + Mathf.Clamp(15f, 0f, 10f) + " " + Mathf.Lerp(0f, 10f, 0.25f));
        Debug.Log("cs fixed " + Time.fixedDeltaTime + " frame " + Time.frameCount);
        Time.timeScale = 0.5f;
        Debug.Log("cs scale " + Time.timeScale);
    }

    public override void Update()
    {
        if (Input.GetKeyDown(KeyCode.W))
        {
            Debug.Log("cs w down " + Input.GetAxisRaw("Vertical"));
        }
        Debug.Log("cs delta " + Time.deltaTime.ToString("0.###", CultureInfo.InvariantCulture));
    }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        for line in [
            "cs awake delta 0",
            "cs sum 5 7 9",
            "cs dot 32",
            "cs cross 0 0 1",
            "cs mag 5",
            "cs rot 1 0",
            "cs mathf 10 2.5",
            "cs fixed 0.02 frame 0",
            "cs scale 0.5",
        ] {
            assert!(
                logs.contains(&line.to_owned()),
                "missing {line:?} in {logs:?}"
            );
        }
        engine.runtime().input_press(119);
        engine.update(0.05);
        let logs = engine.logs();
        assert!(logs.contains(&"cs w down 1".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs delta 0.025".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }
    fn write_test_prefab(name: &str) -> PathBuf {
        use fabr_scene::{Material, MeshKind, MeshRenderer, MeshSource, Prefab, Transform};
        let mut scene = Scene::new("prefab");
        let root = scene.create_object("Crate", None);
        {
            let obj = scene.object_mut(root).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Primitive(MeshKind::Cube),
                material: Material::default(),
            }));
        }
        let lid = scene.create_object("Lid", Some(root));
        scene.object_mut(lid).unwrap().transform_mut().position = Vec3::new(0.0, 0.6, 0.0);
        let prefab = Prefab::from_scene(&scene, root).unwrap();
        let dir = std::env::temp_dir().join(format!(
            "fabr-script-prefab-{}-{}",
            std::process::id(),
            name
        ));
        let path = dir.join(name);
        prefab.save(&path).unwrap();
        let _ = Transform::default();
        path
    }

    #[test]
    fn lua_object_instantiate_prefab() {
        let prefab = write_test_prefab("crate.prefab");
        let path = temp_script(
            "prefab.lua",
            &format!(
                r#"
local spawned = false
function Update()
  if not spawned then
    spawned = true
    local crate = Object.InstantiatePrefab("{}", Vector3(4, 0, 0), Vector3(0, 90, 0))
    if crate then
      Debug.Log("prefab " .. crate.name .. " children " .. crate.transform.childCount .. " x " .. crate.transform.position.x)
      local lid = crate.transform:GetChild(0)
      Debug.Log("lid " .. lid.name .. " y " .. string.format("%.1f", lid.transform.localPosition.y))
    end
  end
end
"#,
                prefab.display()
            ),
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.05);
        let logs = engine.logs();
        assert!(
            logs.contains(&"prefab Crate children 1 x 4.0".to_owned()),
            "{logs:?}"
        );
        assert!(logs.contains(&"lid Lid y 0.6".to_owned()), "{logs:?}");
        let world = engine.world();
        let crate_handle = world
            .objects()
            .find(|(_, o)| o.name == "Crate")
            .map(|(h, _)| h)
            .unwrap();
        assert!(world.has::<fabr_scene::MeshRenderer>(crate_handle));
        assert_eq!(world.child_count(crate_handle), 1);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir_all(prefab.parent().unwrap());
    }

    #[test]
    fn csharp_object_instantiate_prefab() {
        let prefab = write_test_prefab("crate_cs.prefab");
        let path = temp_script(
            "PrefabSpawn.cs",
            &format!(
                r#"
using Fabr;

public class PrefabSpawn : FabrBehaviour
{{
    private bool spawned;

    public override void Update()
    {{
        if (spawned)
        {{
            return;
        }}
        spawned = true;
        GameObject crate = Object.InstantiatePrefab("{p}", new Vector3(2f, 0f, 0f), new Vector3(0f, 0f, 0f));
        Debug.Log("cs prefab " + crate.name + " children " + crate.transform.childCount + " x " + crate.transform.position.x);
    }}
}}
"#,
                p = prefab.display()
            ),
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.05);
        let logs = engine.logs();
        assert!(
            logs.contains(&"cs prefab Crate children 1 x 2".to_owned()),
            "{logs:?}"
        );
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir_all(prefab.parent().unwrap());
    }
    #[test]
    fn runtime_mesh_material_and_sprite_ops() {
        let rt = Runtime::new(World::new());
        let Value::Handle(cube) = rt
            .execute(
                Op::CreatePrimitive,
                &[Value::Str("Cube".into()), Value::Nil],
            )
            .unwrap()
        else {
            panic!("cube");
        };
        assert_eq!(
            rt.execute(Op::GetMesh, &[Value::Handle(cube)]).unwrap(),
            Value::Str("Cube".into())
        );
        rt.execute(
            Op::SetMesh,
            &[
                Value::Handle(cube),
                Value::Str("assets/models/crate.glb".into()),
            ],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetMesh, &[Value::Handle(cube)]).unwrap(),
            Value::Str("assets/models/crate.glb".into())
        );
        rt.execute(
            Op::SetMaterialColor,
            &[Value::Handle(cube), Value::Vec3([0.2, 0.4, 0.8])],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetMaterialColor, &[Value::Handle(cube)])
                .unwrap(),
            Value::Vec3([0.2, 0.4, 0.8])
        );
        rt.execute(
            Op::SetMaterialMetallic,
            &[Value::Handle(cube), Value::Num(0.75)],
        )
        .unwrap();
        rt.execute(
            Op::SetMaterialRoughness,
            &[Value::Handle(cube), Value::Num(0.25)],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetMaterialMetallic, &[Value::Handle(cube)])
                .unwrap(),
            Value::Num(0.75)
        );
        assert_eq!(
            rt.execute(Op::GetMaterialRoughness, &[Value::Handle(cube)])
                .unwrap(),
            Value::Num(0.25)
        );
        // Out-of-range values are clamped like Unity's 0..1 material sliders.
        rt.execute(
            Op::SetMaterialMetallic,
            &[Value::Handle(cube), Value::Num(5.0)],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetMaterialMetallic, &[Value::Handle(cube)])
                .unwrap(),
            Value::Num(1.0)
        );
        rt.execute(
            Op::SetMaterialTexture,
            &[
                Value::Handle(cube),
                Value::Str("assets/textures/checker.png".into()),
            ],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetMaterialTexture, &[Value::Handle(cube)])
                .unwrap(),
            Value::Str("assets/textures/checker.png".into())
        );
        rt.execute(
            Op::SetMaterialShader,
            &[Value::Handle(cube), Value::Str("Unlit".into())],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetMaterialShader, &[Value::Handle(cube)])
                .unwrap(),
            Value::Str("Unlit".into())
        );
        assert!(
            rt.execute(
                Op::SetMaterialShader,
                &[Value::Handle(cube), Value::Str("Nope".into())],
            )
            .is_err()
        );
        rt.execute(Op::SetMaterialTexture, &[Value::Handle(cube), Value::Nil])
            .unwrap();
        assert_eq!(
            rt.execute(Op::GetMaterialTexture, &[Value::Handle(cube)])
                .unwrap(),
            Value::Str(String::new())
        );

        // An object without a MeshRenderer reports a clear error.
        let Value::Handle(empty) = rt
            .execute(
                Op::CreateGameObject,
                &[Value::Str("Empty".into()), Value::Nil],
            )
            .unwrap()
        else {
            panic!("empty");
        };
        assert!(
            rt.execute(
                Op::SetMesh,
                &[Value::Handle(empty), Value::Str("Cube".into())]
            )
            .is_err()
        );

        // Sprite ops.
        rt.execute(
            Op::AddComponent,
            &[Value::Handle(empty), Value::Str("SpriteRenderer".into())],
        )
        .unwrap();
        rt.execute(
            Op::SetSpriteTexture,
            &[
                Value::Handle(empty),
                Value::Str("assets/textures/checker.png".into()),
            ],
        )
        .unwrap();
        rt.execute(
            Op::SetSpriteColor,
            &[Value::Handle(empty), Value::Vec3([1.0, 0.0, 0.5])],
        )
        .unwrap();
        rt.execute(
            Op::SetSpriteSize,
            &[Value::Handle(empty), Value::Num(2.0), Value::Num(3.0)],
        )
        .unwrap();
        let world = rt.with_state(|s| s.world.clone());
        let sprite = world
            .get::<fabr_scene::SpriteRenderer>(fabr_core::Handle::from_bits(empty))
            .unwrap();
        assert_eq!(sprite.texture, "assets/textures/checker.png");
        assert_eq!(sprite.color, [1.0, 0.0, 0.5, 1.0]);
        assert_eq!(sprite.size, fabr_math::Vec2::new(2.0, 3.0));
    }
    #[test]
    fn lua_script_edits_meshrenderer_material() {
        let path = temp_script(
            "material.lua",
            r#"
function Start()
  local r = gameObject:GetComponent("MeshRenderer")
  Debug.Log("mesh " .. r.mesh .. " shader " .. r.shader)
  r.mesh = "Sphere"
  r.color = Vector3(0.25, 0.5, 0.75)
  r.metallic = 0.8
  r.roughness = 0.3
  r.texture = "assets/textures/checker.png"
  r.shader = "Unlit"
  Debug.Log("after " .. r.mesh .. " " .. r.shader .. " " .. r.texture)
  Debug.Log(string.format("color %.2f %.2f %.2f metal %.1f rough %.1f", r.color.x, r.color.y, r.color.z, r.metallic, r.roughness))
end
function Update() end
"#,
        );
        let mut scene = Scene::new("t");
        let cube = scene.create_object("Cube", None);
        {
            let obj = scene.object_mut(cube).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer::default()));
            obj.add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        }
        let engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(
            logs.contains(&"mesh Cube shader Pbr".to_owned()),
            "{logs:?}"
        );
        assert!(
            logs.contains(&"after Sphere Unlit assets/textures/checker.png".to_owned()),
            "{logs:?}"
        );
        assert!(
            logs.contains(&"color 0.25 0.50 0.75 metal 0.8 rough 0.3".to_owned()),
            "{logs:?}"
        );
        let world = engine.world();
        let (handle, _) = world.objects().find(|(_, o)| o.name == "Cube").unwrap();
        let renderer = world.get::<fabr_scene::MeshRenderer>(handle).unwrap();
        assert_eq!(renderer.mesh.label(), "Sphere");
        assert_eq!(renderer.material.base_color, [0.25, 0.5, 0.75, 1.0]);
        assert_eq!(renderer.material.metallic, 0.8);
        assert_eq!(renderer.material.roughness, 0.3);
        assert_eq!(
            renderer.material.texture.as_deref(),
            Some("assets/textures/checker.png")
        );
        assert_eq!(renderer.material.shader, ShaderKind::Unlit);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_script_edits_meshrenderer_material() {
        let path = temp_script(
            "MaterialEdit.cs",
            r#"
using System.Globalization;
using Fabr;

public class MaterialEdit : FabrBehaviour
{
    public override void Start()
    {
        MeshRenderer r = gameObject.GetComponent<MeshRenderer>();
        Debug.Log("cs mesh " + r.mesh + " " + r.shader);
        r.mesh = "Sphere";
        r.color = new Vector3(0.25f, 0.5f, 0.75f);
        r.metallic = 0.8f;
        r.roughness = 0.3f;
        r.texture = "assets/textures/checker.png";
        r.shader = "Unlit";
        Debug.Log("cs after " + r.mesh + " " + r.shader + " " + r.texture + " " + r.metallic.ToString("0.0", CultureInfo.InvariantCulture) + " " + r.roughness.ToString("0.0", CultureInfo.InvariantCulture));
    }

    public override void Update() { }
}
"#,
        );
        let mut scene = Scene::new("t");
        let cube = scene.create_object("Cube", None);
        {
            let obj = scene.object_mut(cube).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer::default()));
            obj.add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        }
        let engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"cs mesh Cube Pbr".to_owned()), "{logs:?}");
        assert!(
            logs.contains(&"cs after Sphere Unlit assets/textures/checker.png 0.8 0.3".to_owned()),
            "{logs:?}"
        );
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn collect_sample_game_moves_and_collects() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut scene = Scene::load(&root.join("examples/collect/scene.ember")).unwrap();
        for obj in &mut scene.objects {
            for component in &mut obj.components {
                match component {
                    Component::Script(s) => {
                        s.script = root.join(&s.script).to_string_lossy().into_owned();
                    }
                    Component::AudioSource(a) => {
                        if let Some(clip) = &a.clip {
                            a.clip = Some(root.join(clip).to_string_lossy().into_owned());
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(
            logs.contains(&"collect: player ready (WASD or arrows to move)".to_owned()),
            "{logs:?}"
        );
        assert!(
            logs.contains(&"collect: pick up 8 orbs with WASD or arrows".to_owned()),
            "{logs:?}"
        );

        // Hold D (KeyCode.D = 100) for 70 frames: the player moves along +X into the orb at (6, 0).
        engine.runtime().input_press(100);
        for _ in 0..70 {
            engine.update(1.0 / 60.0);
        }
        let world = engine.world();
        let (player, _) = world.objects().find(|(_, o)| o.name == "Player").unwrap();
        let pos = world.world_position(player).unwrap();
        assert!(pos.x > 5.0, "player moved right: {pos:?}");
        assert!((pos.z).abs() < 1e-4, "player stayed on z: {pos:?}");
        let logs = engine.logs();
        assert!(logs.contains(&"collect: score 1/8".to_owned()), "{logs:?}");
        assert_eq!(
            world
                .objects()
                .filter(|(_, o)| o.name.starts_with("Orb"))
                .count(),
            7
        );
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
    }
    #[test]
    fn lua_on_enable_disable_and_late_update() {
        let path = temp_script(
            "enable_late.lua",
            r#"
function Awake() Debug.Log("awake") end
function OnEnable() Debug.Log("enable") end
function Start() Debug.Log("start") end
function Update() Debug.Log("update") end
function LateUpdate() Debug.Log("late") end
function OnDisable() Debug.Log("disable") end
function OnDestroy() Debug.Log("destroy") end
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert_eq!(
            logs,
            ["awake", "enable", "start"],
            "Awake then OnEnable then Start: {logs:?}"
        );
        engine.update(0.05);
        let logs = engine.logs();
        assert_eq!(
            &logs[3..],
            &["update".to_owned(), "late".to_owned()],
            "{logs:?}"
        );
        let handle = engine
            .world()
            .objects()
            .find(|(_, o)| o.name == "Cube")
            .map(|(h, _)| h.bits())
            .unwrap();
        engine
            .runtime()
            .execute(Op::SetActive, &[Value::Handle(handle), Value::Bool(false)])
            .unwrap();
        engine.update(0.05);
        let logs = engine.logs();
        assert_eq!(logs.last().map(String::as_str), Some("disable"), "{logs:?}");
        let count = logs.len();
        engine.update(0.05);
        assert_eq!(
            engine.logs().len(),
            count,
            "inactive: no update or late update"
        );
        engine
            .runtime()
            .execute(Op::SetActive, &[Value::Handle(handle), Value::Bool(true)])
            .unwrap();
        engine.update(0.05);
        let logs = engine.logs();
        assert_eq!(
            &logs[count..],
            &["enable".to_owned(), "update".to_owned(), "late".to_owned()],
            "re-enable runs OnEnable without Awake/Start again: {logs:?}"
        );
        engine
            .runtime()
            .execute(Op::Destroy, &[Value::Handle(handle)])
            .unwrap();
        engine.update(0.05);
        let logs = engine.logs();
        assert_eq!(
            &logs[logs.len() - 2..],
            &["disable".to_owned(), "destroy".to_owned()],
            "OnDisable before OnDestroy: {logs:?}"
        );
        assert_eq!(engine.script_count(), 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_on_enable_disable_and_late_update() {
        let path = temp_script(
            "EnableLate.cs",
            r#"
using Fabr;

public class EnableLate : FabrBehaviour
{
    public override void Awake() { Debug.Log("cs awake"); }
    public override void OnEnable() { Debug.Log("cs enable"); }
    public override void Start() { Debug.Log("cs start"); }
    public override void Update() { Debug.Log("cs update"); }
    public override void LateUpdate() { Debug.Log("cs late"); }
    public override void OnDisable() { Debug.Log("cs disable"); }
    public override void OnDestroy() { Debug.Log("cs destroy"); }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert_eq!(logs, ["cs awake", "cs enable", "cs start"], "{logs:?}");
        engine.update(0.05);
        let logs = engine.logs();
        assert_eq!(
            &logs[3..],
            &["cs update".to_owned(), "cs late".to_owned()],
            "{logs:?}"
        );
        let handle = engine
            .world()
            .objects()
            .find(|(_, o)| o.name == "Cube")
            .map(|(h, _)| h.bits())
            .unwrap();
        engine
            .runtime()
            .execute(Op::SetActive, &[Value::Handle(handle), Value::Bool(false)])
            .unwrap();
        engine.update(0.05);
        let logs = engine.logs();
        assert_eq!(
            logs.last().map(String::as_str),
            Some("cs disable"),
            "{logs:?}"
        );
        engine
            .runtime()
            .execute(Op::Destroy, &[Value::Handle(handle)])
            .unwrap();
        engine.update(0.05);
        let logs = engine.logs();
        assert_eq!(
            logs.last().map(String::as_str),
            Some("cs destroy"),
            "{logs:?}"
        );
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn runtime_max_delta_time_velocity_and_add_force() {
        let mut world = World::new();
        let obj = world.create_object("Body", None);
        world.add_component(obj, fabr_scene::Rigidbody::default());
        let rt = Runtime::new(world);
        rt.execute(Op::SetMaximumDeltaTime, &[Value::Num(0.05)])
            .unwrap();
        let Value::Num(max_dt) = rt.execute(Op::GetMaximumDeltaTime, &[]).unwrap() else {
            panic!("max dt");
        };
        assert!((max_dt - 0.05).abs() < 1e-6);
        assert!(
            rt.execute(Op::SetMaximumDeltaTime, &[Value::Num(0.0)])
                .is_err()
        );
        assert_eq!(
            rt.execute(Op::GetVelocity, &[Value::Handle(obj.bits())])
                .unwrap(),
            Value::Vec3([0.0, 0.0, 0.0])
        );
        rt.execute(
            Op::AddForce,
            &[Value::Handle(obj.bits()), Value::Vec3([10.0, 0.0, 0.0])],
        )
        .unwrap();
        let Value::Vec3(v) = rt
            .execute(Op::GetVelocity, &[Value::Handle(obj.bits())])
            .unwrap()
        else {
            panic!("velocity");
        };
        assert!((v[0] - 0.2).abs() < 1e-5, "force * dt / mass: {v:?}");
        rt.execute(
            Op::SetVelocity,
            &[Value::Handle(obj.bits()), Value::Vec3([0.0, 3.0, 0.0])],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetVelocity, &[Value::Handle(obj.bits())])
                .unwrap(),
            Value::Vec3([0.0, 3.0, 0.0])
        );
        let _ = rt;
    }

    #[test]
    fn lua_color_random_assert_and_rigidbody() {
        let path = temp_script(
            "misc.lua",
            r#"
function Start()
  local c = Color.Lerp(Color.black, Color.white, 0.5)
  Debug.Log(string.format("color %.2f %.2f %.2f %.1f", c.r, c.g, c.b, c.a))
  Random.InitState(42)
  local v = Random.insideUnitSphere()
  Debug.Log("sphere " .. tostring(v.magnitude <= 1.0))
  local r = Random.Range(1, 10)
  Debug.Log("range " .. tostring(r >= 1 and r < 10))
  Debug.Assert(1 == 1, "ok")
  Debug.Assert(false, "bad thing")
  Time.maximumDeltaTime = 0.05
  Debug.Log(string.format("maxdt %.2f", Time.maximumDeltaTime))
  gameObject:AddComponent("Rigidbody")
  local body = gameObject:GetComponent("Rigidbody")
  body.velocity = Vector3(1, 0, 0)
  body:AddForce(Vector3(10, 0, 0))
  Debug.Log(string.format("vel %.2f", body.velocity.x))
end
function Update()
  Debug.Log(string.format("delta %.2f", Time.deltaTime))
end
"#,
        );
        let mut scene = scripted_scene(&path);
        let id = scene.objects[0].id;
        scene.object_mut(id).unwrap().transform_mut().position = Vec3::ZERO;
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(
            logs.contains(&"color 0.50 0.50 0.50 1.0".to_owned()),
            "{logs:?}"
        );
        assert!(logs.contains(&"sphere true".to_owned()), "{logs:?}");
        assert!(logs.contains(&"range true".to_owned()), "{logs:?}");
        assert!(logs.contains(&"[assert] bad thing".to_owned()), "{logs:?}");
        assert!(logs.contains(&"maxdt 0.05".to_owned()), "{logs:?}");
        assert!(logs.contains(&"vel 1.20".to_owned()), "{logs:?}");
        engine.update(0.5);
        let logs = engine.logs();
        assert!(
            logs.contains(&"delta 0.05".to_owned()),
            "maximumDeltaTime clamps delta: {logs:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_misc_types_and_rigidbody() {
        let path = temp_script(
            "Misc.cs",
            r#"
using System.Globalization;
using Fabr;

public class Misc : FabrBehaviour
{
    public override void Start()
    {
        Color c = Color.Lerp(Color.black, Color.white, 0.5f);
        Debug.Log("cs color " + c.r.ToString("0.00", CultureInfo.InvariantCulture));
        Random.InitState(7);
        Vector3 v = Random.insideUnitSphere;
        Debug.Log("cs sphere " + (v.magnitude <= 1.0001f));
        Debug.Assert(false, "cs assert");
        Time.maximumDeltaTime = 0.05f;
        Debug.Log("cs maxdt " + Time.maximumDeltaTime.ToString("0.00", CultureInfo.InvariantCulture));
        gameObject.AddComponent<Rigidbody>();
        Rigidbody body = gameObject.GetComponent<Rigidbody>();
        body.velocity = new Vector3(1f, 0f, 0f);
        body.AddForce(new Vector3(10f, 0f, 0f));
        Debug.Log("cs vel " + body.velocity.x.ToString("0.00", CultureInfo.InvariantCulture));
    }

    public override void Update() { }
}
"#,
        );
        let scene = scripted_scene(&path);
        let engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"cs color 0.50".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs sphere True".to_owned()), "{logs:?}");
        assert!(logs.contains(&"[assert] cs assert".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs maxdt 0.05".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs vel 1.20".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn runtime_camera_and_light_ops() {
        let mut world = World::new();
        let cam = world.create_object("Main Camera", None);
        world.add_component(cam, fabr_scene::Camera::default());
        let sun = world.create_object("Sun", None);
        world.add_component(sun, fabr_scene::Light::default());
        let rt = Runtime::new(world);
        assert_eq!(
            rt.execute(Op::FindCamera, &[]).unwrap(),
            Value::Handle(cam.bits())
        );
        rt.execute(
            Op::SetActive,
            &[Value::Handle(cam.bits()), Value::Bool(false)],
        )
        .unwrap();
        assert_eq!(rt.execute(Op::FindCamera, &[]).unwrap(), Value::Nil);
        rt.execute(
            Op::SetActive,
            &[Value::Handle(cam.bits()), Value::Bool(true)],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::FindCamera, &[]).unwrap(),
            Value::Handle(cam.bits())
        );
        rt.execute(
            Op::SetCameraFieldOfView,
            &[Value::Handle(cam.bits()), Value::Num(75.0)],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetCameraFieldOfView, &[Value::Handle(cam.bits())])
                .unwrap(),
            Value::Num(75.0)
        );
        assert!(
            rt.execute(
                Op::SetCameraFieldOfView,
                &[Value::Handle(cam.bits()), Value::Num(200.0)],
            )
            .is_err()
        );
        rt.execute(
            Op::SetCameraOrthographic,
            &[Value::Handle(cam.bits()), Value::Bool(true)],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetCameraOrthographic, &[Value::Handle(cam.bits())])
                .unwrap(),
            Value::Bool(true)
        );
        rt.execute(
            Op::SetLightColor,
            &[Value::Handle(sun.bits()), Value::Vec3([0.5, 0.6, 0.7])],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetLightColor, &[Value::Handle(sun.bits())])
                .unwrap(),
            Value::Vec3([0.5, 0.6, 0.7])
        );
        rt.execute(
            Op::SetLightIntensity,
            &[Value::Handle(sun.bits()), Value::Num(2.5)],
        )
        .unwrap();
        assert_eq!(
            rt.execute(Op::GetLightIntensity, &[Value::Handle(sun.bits())])
                .unwrap(),
            Value::Num(2.5)
        );
        assert!(
            rt.execute(
                Op::SetLightIntensity,
                &[Value::Handle(sun.bits()), Value::Num(-1.0)],
            )
            .is_err()
        );
    }

    #[test]
    fn lua_camera_main_and_light_access() {
        let path = temp_script(
            "camlight.lua",
            r#"
function Start()
  local cam = Camera.main
  Debug.Log(string.format("cam %.0f", cam.fieldOfView))
  cam.fieldOfView = 75
  cam.orthographic = true
  local light = GameObject.Find("Sun"):GetComponent("Light")
  light.intensity = 2
  light.color = Vector3(0.5, 0.6, 0.7)
  Debug.Log(string.format("light %.1f", light.intensity))
end
function Update() end
"#,
        );
        let mut scene = Scene::new("t");
        let cam = scene.create_object("Main Camera", None);
        scene
            .object_mut(cam)
            .unwrap()
            .add_component(Component::Camera(fabr_scene::Camera::default()));
        let sun = scene.create_object("Sun", None);
        scene
            .object_mut(sun)
            .unwrap()
            .add_component(Component::Light(fabr_scene::Light::default()));
        let runner = scene.create_object("Runner", None);
        scene
            .object_mut(runner)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        let engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"cam 60".to_owned()), "{logs:?}");
        assert!(logs.contains(&"light 2.0".to_owned()), "{logs:?}");
        let world = engine.world();
        let (handle, _) = world
            .objects()
            .find(|(_, o)| o.name == "Main Camera")
            .unwrap();
        let camera = world.get::<fabr_scene::Camera>(handle).unwrap();
        assert_eq!(camera.field_of_view, 75.0);
        assert!(camera.orthographic);
        let (sun_handle, _) = world.objects().find(|(_, o)| o.name == "Sun").unwrap();
        let light = world.get::<fabr_scene::Light>(sun_handle).unwrap();
        assert_eq!(light.intensity, 2.0);
        assert_eq!(light.color, [0.5, 0.6, 0.7]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_camera_main_and_light_access() {
        let path = temp_script(
            "CamLight.cs",
            r#"
using Fabr;

public class CamLight : FabrBehaviour
{
    public override void Start()
    {
        Camera cam = Camera.main;
        Debug.Log("cs cam " + cam.fieldOfView);
        cam.fieldOfView = 75f;
        cam.orthographic = true;
        Light sun = GameObject.Find("Sun").GetComponent<Light>();
        sun.intensity = 2f;
        sun.color = new Vector3(0.5f, 0.6f, 0.7f);
        Debug.Log("cs light " + sun.intensity);
    }

    public override void Update() { }
}
"#,
        );
        let mut scene = Scene::new("t");
        let cam = scene.create_object("Main Camera", None);
        scene
            .object_mut(cam)
            .unwrap()
            .add_component(Component::Camera(fabr_scene::Camera::default()));
        let sun = scene.create_object("Sun", None);
        scene
            .object_mut(sun)
            .unwrap()
            .add_component(Component::Light(fabr_scene::Light::default()));
        let runner = scene.create_object("Runner", None);
        scene
            .object_mut(runner)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        let engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"cs cam 60".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs light 2".to_owned()), "{logs:?}");
        let world = engine.world();
        let (handle, _) = world
            .objects()
            .find(|(_, o)| o.name == "Main Camera")
            .unwrap();
        assert_eq!(
            world
                .get::<fabr_scene::Camera>(handle)
                .unwrap()
                .field_of_view,
            75.0
        );
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn csharp_null_reference_is_logged_not_fatal() {
        let path = temp_script(
            "NreProbe.cs",
            r#"
using Fabr;

public class NreProbe : FabrBehaviour
{
    public override void Update()
    {
        GameObject missing = null;
        Debug.Log("before " + missing.name);
    }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.05);
        let logs = engine.logs();
        assert!(
            logs.iter()
                .any(|l| l.contains("[csharp exception] NullReferenceException")),
            "{logs:?}"
        );
        engine.update(0.05);
        assert_eq!(
            engine.script_count(),
            1,
            "behaviour stays alive after an exception"
        );
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn lua_trigger_stay_and_collision_callbacks() {
        use fabr_scene::{BoxCollider, Rigidbody};
        let path = temp_script(
            "callbacks.lua",
            r#"
function OnTriggerEnter(other) Debug.Log("trigger enter " .. other.name) end
function OnTriggerStay(other) Debug.Log("trigger stay " .. other.name) end
function OnCollisionEnter(other) Debug.Log("collision enter " .. other.name) end
function OnCollisionStay(other) Debug.Log("collision stay " .. other.name) end
function OnCollisionExit(other) Debug.Log("collision exit " .. other.name) end
"#,
        );
        let mut scene = Scene::new("phys");
        let ground = scene.create_object("Ground", None);
        {
            let obj = scene.object_mut(ground).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider {
                size: Vec3::new(20.0, 1.0, 20.0),
                is_trigger: false,
            }));
            obj.transform_mut().position = Vec3::new(0.0, -0.5, 0.0);
        }
        let zone = scene.create_object("Zone", None);
        {
            let obj = scene.object_mut(zone).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider {
                size: Vec3::new(1.2, 1.2, 20.0),
                is_trigger: true,
            }));
            obj.transform_mut().position = Vec3::new(0.0, 2.0, 0.0);
        }
        let cube = scene.create_object("Cube", None);
        {
            let obj = scene.object_mut(cube).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider::default()));
            obj.add_component(Component::Rigidbody(Rigidbody::default()));
            obj.add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
            obj.transform_mut().position = Vec3::new(0.0, 4.0, 0.0);
        }
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        for _ in 0..90 {
            engine.update(1.0 / 60.0);
        }
        let logs = engine.logs();
        assert!(logs.contains(&"trigger enter Zone".to_owned()), "{logs:?}");
        assert!(logs.contains(&"trigger stay Zone".to_owned()), "{logs:?}");
        assert!(
            logs.contains(&"collision enter Ground".to_owned()),
            "{logs:?}"
        );
        assert!(
            logs.contains(&"collision stay Ground".to_owned()),
            "{logs:?}"
        );
        assert!(
            !logs.iter().any(|l| l == "collision exit Ground"),
            "still resting: {logs:?}"
        );
        // Teleport away: the resting contact ends with OnCollisionExit.
        let handle = engine
            .world()
            .objects()
            .find(|(_, o)| o.name == "Cube")
            .map(|(h, _)| h.bits())
            .unwrap();
        engine
            .runtime()
            .execute(
                Op::SetPosition,
                &[Value::Handle(handle), Value::Vec3([0.0, 12.0, 0.0])],
            )
            .unwrap();
        engine
            .runtime()
            .execute(
                Op::SetVelocity,
                &[Value::Handle(handle), Value::Vec3([0.0, 0.0, 0.0])],
            )
            .unwrap();
        engine.update(0.04);
        let logs = engine.logs();
        assert!(
            logs.contains(&"collision exit Ground".to_owned()),
            "{logs:?}"
        );
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_collision_callbacks() {
        use fabr_scene::{BoxCollider, Rigidbody};
        let path = temp_script(
            "Callbacks.cs",
            r#"
using Fabr;

public class Callbacks : FabrBehaviour
{
    public override void OnCollisionEnter(GameObject other) { Debug.Log("cs collision enter " + other.name); }
    public override void OnCollisionStay(GameObject other) { Debug.Log("cs collision stay " + other.name); }
    public override void OnCollisionExit(GameObject other) { Debug.Log("cs collision exit " + other.name); }
}
"#,
        );
        let mut scene = Scene::new("phys");
        let ground = scene.create_object("Ground", None);
        {
            let obj = scene.object_mut(ground).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider {
                size: Vec3::new(20.0, 1.0, 20.0),
                is_trigger: false,
            }));
            obj.transform_mut().position = Vec3::new(0.0, -0.5, 0.0);
        }
        let cube = scene.create_object("Cube", None);
        {
            let obj = scene.object_mut(cube).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider::default()));
            obj.add_component(Component::Rigidbody(Rigidbody::default()));
            obj.add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
            obj.transform_mut().position = Vec3::new(0.0, 3.0, 0.0);
        }
        let mut engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        for _ in 0..90 {
            engine.update(1.0 / 60.0);
        }
        let logs = engine.logs();
        assert!(
            logs.contains(&"cs collision enter Ground".to_owned()),
            "{logs:?}"
        );
        assert!(
            logs.contains(&"cs collision stay Ground".to_owned()),
            "{logs:?}"
        );
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn lua_coroutines_wait_and_stop() {
        let path = temp_script(
            "coro.lua",
            r#"
local loops = 0
function Start()
  StartCoroutine(sequence, "arg")
  StartCoroutine(loop)
  StartCoroutine(fixed_wait)
end
function sequence(tag)
  Debug.Log("co start " .. tag)
  coroutine.yield(WaitForSeconds(0.1))
  Debug.Log("co after wait")
  coroutine.yield(nil)
  Debug.Log("co frame done")
end
function loop()
  while true do
    loops = loops + 1
    Debug.Log("co loop " .. loops)
    coroutine.yield(nil)
  end
end
function fixed_wait()
  coroutine.yield(WaitForFixedUpdate())
  coroutine.yield(WaitForFixedUpdate())
  Debug.Log("co fixed tick")
end
function Update() end
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"co start arg".to_owned()), "{logs:?}");
        assert!(logs.contains(&"co loop 1".to_owned()), "{logs:?}");
        engine.update(0.05);
        let logs = engine.logs();
        assert!(
            !logs.contains(&"co after wait".to_owned()),
            "0.1s wait not elapsed: {logs:?}"
        );
        assert!(logs.contains(&"co loop 2".to_owned()), "{logs:?}");
        engine.update(0.05);
        let logs = engine.logs();
        assert!(logs.contains(&"co after wait".to_owned()), "{logs:?}");
        engine.update(0.05);
        let logs = engine.logs();
        assert!(logs.contains(&"co frame done".to_owned()), "{logs:?}");
        // 0.1s of updates is 5 fixed steps of 0.02s, so the two fixed waits finished.
        assert!(logs.contains(&"co fixed tick".to_owned()), "{logs:?}");
        // Deactivating stops coroutines.
        let handle = engine
            .world()
            .objects()
            .find(|(_, o)| o.name == "Cube")
            .map(|(h, _)| h.bits())
            .unwrap();
        engine
            .runtime()
            .execute(Op::SetActive, &[Value::Handle(handle), Value::Bool(false)])
            .unwrap();
        engine.update(0.05);
        let count = engine.logs().len();
        engine.update(0.05);
        engine.update(0.05);
        assert_eq!(
            engine.logs().len(),
            count,
            "stopped coroutines do not resume"
        );
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_coroutines_wait_and_stop() {
        let path = temp_script(
            "Coroutines.cs",
            r#"
using System.Collections;
using Fabr;

public class Coroutines : FabrBehaviour
{
    public override void Start()
    {
        StartCoroutine(Sequence());
        StartCoroutine(Loop());
        StartCoroutine(FixedWait());
    }

    private IEnumerator Sequence()
    {
        Debug.Log("cs co start");
        yield return new WaitForSeconds(0.1f);
        Debug.Log("cs co after wait");
        yield return null;
        Debug.Log("cs co frame done");
    }

    private IEnumerator Loop()
    {
        int i = 0;
        while (true)
        {
            i++;
            Debug.Log("cs co loop " + i);
            yield return null;
        }
    }

    private IEnumerator FixedWait()
    {
        yield return new WaitForFixedUpdate();
        yield return new WaitForFixedUpdate();
        Debug.Log("cs fixed tick");
    }

    public override void Update() { }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"cs co start".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs co loop 1".to_owned()), "{logs:?}");
        engine.update(0.05);
        let logs = engine.logs();
        assert!(!logs.contains(&"cs co after wait".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs co loop 2".to_owned()), "{logs:?}");
        engine.update(0.05);
        let logs = engine.logs();
        assert!(logs.contains(&"cs co after wait".to_owned()), "{logs:?}");
        engine.update(0.05);
        let logs = engine.logs();
        assert!(logs.contains(&"cs co frame done".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs fixed tick".to_owned()), "{logs:?}");
        let handle = engine
            .world()
            .objects()
            .find(|(_, o)| o.name == "Cube")
            .map(|(h, _)| h.bits())
            .unwrap();
        engine
            .runtime()
            .execute(Op::SetActive, &[Value::Handle(handle), Value::Bool(false)])
            .unwrap();
        engine.update(0.05);
        let count = engine.logs().len();
        engine.update(0.05);
        engine.update(0.05);
        assert_eq!(
            engine.logs().len(),
            count,
            "stopped coroutines do not resume"
        );
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn runtime_smoothed_axis_and_mouse_ops() {
        let rt = Runtime::new(World::new());
        rt.input_press(100);
        assert_eq!(
            rt.execute(Op::GetAxisRaw, &[Value::Str("Horizontal".into())])
                .unwrap(),
            Value::Num(1.0)
        );
        let Value::Num(zero) = rt
            .execute(Op::GetAxis, &[Value::Str("Horizontal".into())])
            .unwrap()
        else {
            panic!();
        };
        assert_eq!(zero, 0.0, "GetAxis starts smoothed at 0");
        rt.step(0.05);
        let Value::Num(half) = rt
            .execute(Op::GetAxis, &[Value::Str("Horizontal".into())])
            .unwrap()
        else {
            panic!();
        };
        assert!(
            (half - 0.5).abs() < 1e-6,
            "smoothing reaches 0.5 after 0.05 s: {half}"
        );
        rt.step(0.05);
        assert_eq!(
            rt.execute(Op::GetAxis, &[Value::Str("Horizontal".into())])
                .unwrap(),
            Value::Num(1.0)
        );
        rt.input_release(100);
        rt.step(0.05);
        let Value::Num(back) = rt
            .execute(Op::GetAxis, &[Value::Str("Horizontal".into())])
            .unwrap()
        else {
            panic!();
        };
        assert!((back - 0.5).abs() < 1e-6, "returns toward 0: {back}");

        // Mouse: buttons, position and per-frame deltas.
        rt.input_mouse_position(10.0, 20.0);
        rt.input_mouse_position(15.0, 18.0);
        assert_eq!(
            rt.execute(Op::GetMousePosition, &[]).unwrap(),
            Value::Vec3([15.0, 18.0, 0.0])
        );
        let Value::Num(dx) = rt
            .execute(Op::GetAxis, &[Value::Str("Mouse X".into())])
            .unwrap()
        else {
            panic!();
        };
        assert!((dx - 5.0).abs() < 1e-6, "mouse delta x: {dx}");
        let Value::Num(dy) = rt
            .execute(Op::GetAxisRaw, &[Value::Str("Mouse Y".into())])
            .unwrap()
        else {
            panic!();
        };
        assert!((dy + 2.0).abs() < 1e-6, "mouse delta y: {dy}");
        rt.input_mouse_press(1);
        assert_eq!(
            rt.execute(Op::GetMouseButton, &[Value::Num(1.0)]).unwrap(),
            Value::Bool(true)
        );
        assert_eq!(
            rt.execute(Op::GetMouseButtonDown, &[Value::Num(1.0)])
                .unwrap(),
            Value::Bool(true)
        );
        rt.input_end_frame();
        assert_eq!(
            rt.execute(Op::GetMouseButtonDown, &[Value::Num(1.0)])
                .unwrap(),
            Value::Bool(false)
        );
        assert_eq!(
            rt.execute(Op::GetAxis, &[Value::Str("Mouse X".into())])
                .unwrap(),
            Value::Num(0.0)
        );
        rt.input_mouse_release(1);
        assert_eq!(
            rt.execute(Op::GetMouseButtonUp, &[Value::Num(1.0)])
                .unwrap(),
            Value::Bool(true)
        );
        assert!(
            rt.execute(Op::GetMouseButton, &[Value::Num(3.0)]).is_err(),
            "only buttons 0..2 exist"
        );
        rt.input_press(119);
        rt.input_mouse_press(0);
        rt.input_clear();
        assert_eq!(
            rt.execute(Op::GetKey, &[Value::Num(119.0)]).unwrap(),
            Value::Bool(false)
        );
        assert_eq!(
            rt.execute(Op::GetMouseButton, &[Value::Num(0.0)]).unwrap(),
            Value::Bool(false)
        );
        assert_eq!(
            rt.execute(Op::GetAxis, &[Value::Str("Vertical".into())])
                .unwrap(),
            Value::Num(0.0)
        );
    }

    #[test]
    fn lua_and_csharp_mouse_input() {
        let lua_path = temp_script(
            "mouse.lua",
            r#"
function Update()
  if Input.GetMouseButtonDown(0) then
    Debug.Log(string.format("lua click %.0f,%.0f", Input.mousePosition.x, Input.mousePosition.y))
  end
  local md = Input.GetAxis("Mouse X")
  if md ~= 0 then
    Debug.Log("lua mouse x " .. md)
  end
end
"#,
        );
        let scene = scripted_scene(&lua_path);
        let mut engine = ScriptEngine::new(&scene);

        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        engine.runtime().input_mouse_position(100.0, 50.0);
        engine.runtime().input_mouse_position(120.0, 50.0);
        engine.runtime().input_mouse_press(0);
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"lua click 120,50".to_owned()), "{logs:?}");
        assert!(logs.contains(&"lua mouse x 20.0".to_owned()), "{logs:?}");
        engine.update(0.02);
        assert_eq!(
            engine
                .logs()
                .iter()
                .filter(|l| *l == "lua mouse x 20.0")
                .count(),
            1,
            "mouse delta clears after the frame"
        );
        let _ = std::fs::remove_file(&lua_path);

        let cs_path = temp_script(
            "Mouse.cs",
            r#"
using Fabr;

public class Mouse : FabrBehaviour
{
    public override void Update()
    {
        if (Input.GetMouseButtonDown(1))
        {
            Debug.Log("cs right click " + Input.mousePosition.x);
        }
        if (Input.GetMouseButton(0))
        {
            Debug.Log("cs left held");
        }
    }
}
"#,
        );
        let scene = scripted_scene(&cs_path);
        let mut engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&cs_path);
            return;
        }
        engine.runtime().input_mouse_position(42.0, 10.0);
        engine.runtime().input_mouse_press(0);
        engine.runtime().input_mouse_press(1);
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"cs right click 42".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs left held".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&cs_path);
    }
    #[test]
    fn runtime_raycast_hit_all_overlap_and_layers() {
        use fabr_scene::BoxCollider;
        let mut world = World::new();
        let near = world.create_object("Near", None);
        world.add_component(near, BoxCollider::default());
        let far = world.create_object("Far", None);
        world.add_component(far, BoxCollider::default());
        world.get_mut::<Transform>(far).unwrap().position = Vec3::new(0.0, 0.0, -5.0);
        world.set_layer(far, 2);
        let rt = Runtime::new(world);
        let origin = Value::Vec3([0.0, 0.0, 5.0]);
        let dir = Value::Vec3([0.0, 0.0, -1.0]);

        rt.execute(
            Op::Raycast,
            &[origin.clone(), dir.clone(), Value::Num(100.0)],
        )
        .unwrap();
        let Value::Vec3(point) = rt.execute(Op::GetLastHitPoint, &[]).unwrap() else {
            panic!("point");
        };
        assert!((point[2] - 0.5).abs() < 1e-4, "{point:?}");
        let Value::Vec3(normal) = rt.execute(Op::GetLastHitNormal, &[]).unwrap() else {
            panic!("normal");
        };
        assert!((normal[2] - 1.0).abs() < 1e-4, "{normal:?}");
        let Value::Num(distance) = rt.execute(Op::GetLastHitDistance, &[]).unwrap() else {
            panic!("distance");
        };
        assert!((distance - 4.5).abs() < 1e-4, "{distance}");

        let Value::Num(count) = rt
            .execute(
                Op::RaycastAllCount,
                &[origin.clone(), dir.clone(), Value::Num(100.0)],
            )
            .unwrap()
        else {
            panic!("count");
        };
        assert_eq!(count, 2.0);
        assert_eq!(
            rt.execute(Op::RaycastAllGet, &[Value::Num(0.0)]).unwrap(),
            Value::Handle(near.bits())
        );
        let Value::Num(d2) = rt
            .execute(Op::GetQueryHitDistance, &[Value::Num(1.0)])
            .unwrap()
        else {
            panic!();
        };
        assert!((d2 - 9.5).abs() < 1e-4, "{d2}");

        // Layer mask 1 << 2 only sees "Far".
        let Value::Num(filtered) = rt
            .execute(
                Op::Raycast,
                &[
                    origin.clone(),
                    dir.clone(),
                    Value::Num(100.0),
                    Value::Num(4.0),
                ],
            )
            .map(|v| match v {
                Value::Handle(h) => Value::Num(h as f64),
                _ => Value::Num(-1.0),
            })
            .unwrap()
        else {
            panic!();
        };
        assert_eq!(filtered as u64, far.bits());

        let Value::Num(overlap) = rt
            .execute(
                Op::OverlapSphereCount,
                &[Value::Vec3([0.0, 0.0, 0.0]), Value::Num(1.0)],
            )
            .unwrap()
        else {
            panic!();
        };
        assert_eq!(overlap, 1.0);
        assert_eq!(
            rt.execute(Op::OverlapSphereGet, &[Value::Num(0.0)])
                .unwrap(),
            Value::Handle(near.bits())
        );
        rt.execute(Op::SetLayer, &[Value::Handle(near.bits()), Value::Num(5.0)])
            .unwrap();
        assert_eq!(
            rt.execute(Op::GetLayer, &[Value::Handle(near.bits())])
                .unwrap(),
            Value::Num(5.0)
        );
        assert!(
            rt.execute(
                Op::SetLayer,
                &[Value::Handle(near.bits()), Value::Num(40.0)]
            )
            .is_err()
        );
    }

    #[test]
    fn lua_and_csharp_raycast_hit_queries() {
        use fabr_scene::BoxCollider;
        let lua_path = temp_script(
            "queries.lua",
            r#"
function Start()
  local far = GameObject.Find("Far")
  far.layer = 2
  local hit = Physics.RaycastHit(Vector3(0, 0, 5), Vector3(0, 0, -1), 100)
  Debug.Log(string.format("lua hit %s %.1f %.1f", hit.object.name, hit.distance, hit.point.z))
  local all = Physics.RaycastAll(Vector3(0, 0, 5), Vector3(0, 0, -1), 100)
  Debug.Log("lua all " .. #all .. " " .. all[1].object.name .. " " .. all[2].object.name)
  local masked = Physics.RaycastAll(Vector3(0, 0, 5), Vector3(0, 0, -1), 100, 4)
  Debug.Log("lua masked " .. #masked .. " " .. masked[1].object.name)
  local near = GameObject.Find("Near")
  local inside = Physics.OverlapSphere(Vector3(0, 0, 0), 1.0)
  Debug.Log("lua overlap " .. #inside .. " " .. inside[1].name)
  near.layer = 7
  Debug.Log("lua layers " .. near.layer .. " " .. far.layer)
end
function Update() end
"#,
        );
        let mut scene = Scene::new("q");
        let near = scene.create_object("Near", None);
        scene
            .object_mut(near)
            .unwrap()
            .add_component(Component::BoxCollider(BoxCollider::default()));
        let far = scene.create_object("Far", None);
        {
            let obj = scene.object_mut(far).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider::default()));
            obj.transform_mut().position = Vec3::new(0.0, 0.0, -5.0);
        }
        let runner = scene.create_object("Runner", None);
        scene
            .object_mut(runner)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: lua_path.to_string_lossy().into_owned(),
            }));
        let engine = ScriptEngine::new(&scene);

        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(
            logs.contains(&"lua hit Near 4.5 0.5".to_owned()),
            "{logs:?}"
        );
        assert!(logs.contains(&"lua all 2 Near Far".to_owned()), "{logs:?}");
        assert!(logs.contains(&"lua masked 1 Far".to_owned()), "{logs:?}");
        assert!(logs.contains(&"lua overlap 1 Near".to_owned()), "{logs:?}");
        assert!(logs.contains(&"lua layers 7.0 2.0".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&lua_path);

        let cs_path = temp_script(
            "Queries.cs",
            r#"
using System.Globalization;
using Fabr;

public class Queries : FabrBehaviour
{
    public override void Start()
    {
        RaycastHit hit;
        bool ok = Physics.Raycast(new Vector3(0f, 0f, 5f), new Vector3(0f, 0f, -1f), out hit, 100f);
        Debug.Log("cs hit " + ok + " " + hit.gameObject.name + " " + hit.distance.ToString("0.0", CultureInfo.InvariantCulture) + " " + hit.point.z.ToString("0.0", CultureInfo.InvariantCulture));
        RaycastHit[] all = Physics.RaycastAll(new Vector3(0f, 0f, 5f), new Vector3(0f, 0f, -1f), 100f);
        Debug.Log("cs all " + all.Length + " " + all[0].gameObject.name + " " + all[1].gameObject.name);
        GameObject[] inside = Physics.OverlapSphere(Vector3.zero, 1f);
        Debug.Log("cs overlap " + inside.Length + " " + inside[0].name);
    }

    public override void Update() { }
}
"#,
        );
        let mut scene = Scene::new("q");
        let near = scene.create_object("Near", None);
        scene
            .object_mut(near)
            .unwrap()
            .add_component(Component::BoxCollider(BoxCollider::default()));
        let far = scene.create_object("Far", None);
        {
            let obj = scene.object_mut(far).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider::default()));
            obj.transform_mut().position = Vec3::new(0.0, 0.0, -5.0);
        }
        let runner = scene.create_object("Runner", None);
        scene
            .object_mut(runner)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: cs_path.to_string_lossy().into_owned(),
            }));
        let engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&cs_path);
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(
            logs.contains(&"cs hit True Near 4.5 0.5".to_owned()),
            "{logs:?}"
        );
        assert!(logs.contains(&"cs all 2 Near Far".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs overlap 1 Near".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&cs_path);
    }
    #[test]
    fn lua_scripts_start_on_instantiated_prefabs_and_added_components() {
        use fabr_scene::{Material, MeshKind, MeshRenderer, MeshSource, Prefab};
        let dir = std::env::temp_dir().join(format!("fabr-script-dyn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let crate_lua = dir.join("crate.lua");
        std::fs::write(
            &crate_lua,
            r#"
function Awake() Debug.Log("crate awake") end
function Start() Debug.Log("crate start") end
function Update() Debug.Log("crate update") end
function OnDestroy() Debug.Log("crate destroy") end
"#,
        )
        .unwrap();
        let dyn_lua = dir.join("dyn.lua");
        std::fs::write(
            &dyn_lua,
            r#"
function Awake() Debug.Log("dyn awake") end
function Update() Debug.Log("dyn update") end
function OnDestroy() Debug.Log("dyn destroy") end
"#,
        )
        .unwrap();
        let mut prefab_scene = Scene::new("p");
        let root = prefab_scene.create_object("Crate", None);
        {
            let obj = prefab_scene.object_mut(root).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Primitive(MeshKind::Cube),
                material: Material::default(),
            }));
            obj.add_component(Component::Script(ScriptComponent {
                script: crate_lua.to_string_lossy().into_owned(),
            }));
        }
        let prefab = Prefab::from_scene(&prefab_scene, root).unwrap();
        let prefab_path = dir.join("crate.prefab");
        prefab.save(&prefab_path).unwrap();

        let spawner = temp_script(
            "spawner.lua",
            &format!(
                r#"
local spawned = false
function Update()
  if not spawned then
    spawned = true
    local crate = Object.InstantiatePrefab("{prefab}", Vector3(2, 0, 0), Vector3(0, 0, 0))
    Debug.Log("spawner crate " .. crate.name)
    local cube = GameObject.CreatePrimitive("Cube")
    cube.name = "Dynamic"
    cube:SetScript("{dyn}")
  end
  if Input.GetKeyDown(KeyCode.X) then
    local crate = GameObject.Find("Crate")
    if crate then Object.Destroy(crate) end
  end
  if Input.GetKeyDown(KeyCode.Y) then
    local cube = GameObject.Find("Dynamic")
    if cube then cube:RemoveComponent("Script") end
  end
end
"#,
                prefab = prefab_path.display(),
                dyn = dyn_lua.display(),
            ),
        );
        let scene = scripted_scene(&spawner);
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"spawner crate Crate".to_owned()), "{logs:?}");
        assert!(
            !logs.contains(&"crate awake".to_owned()),
            "starts on the next frame: {logs:?}"
        );
        engine.update(0.02);
        let logs = engine.logs();
        for line in [
            "crate awake",
            "crate start",
            "crate update",
            "dyn awake",
            "dyn update",
        ] {
            assert!(
                logs.contains(&line.to_owned()),
                "missing {line:?} in {logs:?}"
            );
        }
        assert_eq!(engine.script_count(), 3, "spawner + crate + dynamic");
        // Destroying the prefab instance runs OnDestroy.
        engine.runtime().input_press(120);
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"crate destroy".to_owned()), "{logs:?}");
        assert_eq!(engine.script_count(), 2);
        engine.runtime().input_release(120);
        // Removing the Script component runs OnDestroy and drops the instance.
        engine.runtime().input_press(121);
        engine.update(0.02);
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"dyn destroy".to_owned()), "{logs:?}");
        assert_eq!(engine.script_count(), 1);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&spawner);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn lua_scene_manager_load_and_additive_with_dont_destroy() {
        let dir = std::env::temp_dir().join(format!("fabr-script-scenes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script_b = dir.join("b.lua");
        std::fs::write(
            &script_b,
            r#"
function Awake() Debug.Log("b awake") end
function Update() Debug.Log("b update") end
"#,
        )
        .unwrap();
        let mut scene_b = Scene::new("b");
        let b = scene_b.create_object("B", None);
        scene_b
            .object_mut(b)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: script_b.to_string_lossy().into_owned(),
            }));
        let path_b = dir.join("scene_b.ember");
        scene_b.save(&path_b).unwrap();

        let mut scene_c = Scene::new("c");
        scene_c.create_object("C", None);
        let path_c = dir.join("scene_c.ember");
        scene_c.save(&path_c).unwrap();

        let persist_lua = dir.join("persist.lua");
        std::fs::write(
            &persist_lua,
            format!(
                r#"
function Start()
  Object.DontDestroyOnLoad(gameObject)
  Debug.Log("persist start")
end
function Update()
  Debug.Log("persist update")
  if Input.GetKeyDown(KeyCode.P) then
    SceneManager.LoadSceneAdditive("{}")
  end
end
"#,
                path_c.display()
            ),
        )
        .unwrap();
        let switcher_lua = dir.join("switcher.lua");
        std::fs::write(
            &switcher_lua,
            format!(
                r#"
function Update()
  if Input.GetKeyDown(KeyCode.X) then
    SceneManager.LoadScene("{}")
  end
end
function OnDestroy() Debug.Log("switcher destroy") end
"#,
                path_b.display()
            ),
        )
        .unwrap();

        let mut scene_a = Scene::new("a");
        let persistent = scene_a.create_object("Persistent", None);
        scene_a
            .object_mut(persistent)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: persist_lua.to_string_lossy().into_owned(),
            }));
        let switcher = scene_a.create_object("Switcher", None);
        scene_a
            .object_mut(switcher)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: switcher_lua.to_string_lossy().into_owned(),
            }));

        let mut engine = ScriptEngine::new(&scene_a);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        assert!(engine.logs().contains(&"persist start".to_owned()));
        engine.update(0.02);

        // SceneManager.LoadScene: non-persistent objects are removed, scene B is added.
        engine.runtime().input_press(120);
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"switcher destroy".to_owned()), "{logs:?}");
        engine.runtime().input_release(120);
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"b awake".to_owned()), "{logs:?}");
        assert!(logs.contains(&"b update".to_owned()), "{logs:?}");
        let world = engine.world();
        assert!(world.objects().any(|(_, o)| o.name == "Persistent"));
        assert!(world.objects().any(|(_, o)| o.name == "B"));
        assert!(
            !world.objects().any(|(_, o)| o.name == "Switcher"),
            "non-persistent scene A objects are gone"
        );

        // SceneManager.LoadSceneAdditive: scene C joins without removing B or Persistent.
        engine.runtime().input_press(112);
        engine.update(0.02);
        engine.update(0.02);
        let world = engine.world();
        for name in ["Persistent", "B", "C"] {
            assert!(
                world.objects().any(|(_, o)| o.name == name),
                "missing {name} after additive load"
            );
        }
        let logs = engine.logs();
        assert!(logs.contains(&"persist update".to_owned()), "{logs:?}");
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn runtime_transform_helpers_and_gravity() {
        let mut world = World::new();
        let root = world.create_object("Root", None);
        {
            let t = world.get_mut::<Transform>(root).unwrap();
            t.scale = Vec3::new(2.0, 2.0, 2.0);
            t.set_euler_degrees(Vec3::new(0.0, 90.0, 0.0));
        }
        let child = world.create_object("Child", Some(root));
        let rt = Runtime::new(world);
        let Value::Vec3(scale) = rt
            .execute(Op::GetLossyScale, &[Value::Handle(child.bits())])
            .unwrap()
        else {
            panic!("scale");
        };
        assert!((scale[0] - 2.0).abs() < 1e-4, "{scale:?}");
        let Value::Vec3(dir) = rt
            .execute(
                Op::TransformDirection,
                &[Value::Handle(child.bits()), Value::Vec3([0.0, 0.0, 1.0])],
            )
            .unwrap()
        else {
            panic!("dir");
        };
        assert!((dir[0] - 1.0).abs() < 1e-4, "{dir:?}");
        let Value::Vec3(inv) = rt
            .execute(
                Op::InverseTransformDirection,
                &[Value::Handle(child.bits()), Value::Vec3([1.0, 0.0, 0.0])],
            )
            .unwrap()
        else {
            panic!("inv");
        };
        assert!(inv[2] > 0.999, "{inv:?}");
        assert_eq!(
            rt.execute(
                Op::IsChildOf,
                &[Value::Handle(child.bits()), Value::Handle(root.bits())]
            )
            .unwrap(),
            Value::Bool(true)
        );
        rt.execute(Op::SetGravity, &[Value::Vec3([0.0, -20.0, 0.0])])
            .unwrap();
        assert_eq!(
            rt.execute(Op::GetGravity, &[]).unwrap(),
            Value::Vec3([0.0, -20.0, 0.0])
        );
        rt.execute(Op::DetachChildren, &[Value::Handle(root.bits())])
            .unwrap();
        assert_eq!(
            rt.execute(Op::GetChildCount, &[Value::Handle(root.bits())])
                .unwrap(),
            Value::Num(0.0)
        );
        assert_eq!(
            rt.execute(
                Op::IsChildOf,
                &[Value::Handle(child.bits()), Value::Handle(root.bits())]
            )
            .unwrap(),
            Value::Bool(false)
        );
    }

    #[test]
    fn lua_and_csharp_transform_helpers() {
        let lua_path = temp_script(
            "helpers.lua",
            r#"
function Start()
  local root = GameObject.Find("Root")
  local child = root.transform:Find("Child")
  Debug.Log(string.format("lossy %.1f", child.transform.lossyScale.x))
  local d = child.transform:TransformDirection(Vector3.forward)
  Debug.Log(string.format("dir %.1f %.1f %.1f", d.x, d.y, d.z))
  Debug.Log("childof " .. tostring(child.transform:IsChildOf(root.transform)))
  Physics.gravity = Vector3(0, -20, 0)
  Debug.Log(string.format("gravity %.1f", Physics.gravity.y))
  root.transform:DetachChildren()
  Debug.Log("after detach " .. root.transform.childCount .. " " .. tostring(child.transform:IsChildOf(root.transform)))
end
function Update() end
"#,
        );
        let mut scene = Scene::new("h");
        let root = scene.create_object("Root", None);
        {
            let t = scene.object_mut(root).unwrap().transform_mut();
            t.scale = Vec3::new(2.0, 2.0, 2.0);
            t.set_euler_degrees(Vec3::new(0.0, 90.0, 0.0));
        }
        let child = scene.create_object("Child", Some(root));
        scene.object_mut(child).unwrap().transform_mut().scale = Vec3::new(1.0, 1.0, 1.0);
        let runner = scene.create_object("Runner", None);
        scene
            .object_mut(runner)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: lua_path.to_string_lossy().into_owned(),
            }));
        let engine = ScriptEngine::new(&scene);

        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"lossy 2.0".to_owned()), "{logs:?}");
        assert!(logs.contains(&"dir 1.0 0.0 0.0".to_owned()), "{logs:?}");
        assert!(logs.contains(&"childof true".to_owned()), "{logs:?}");
        assert!(logs.contains(&"gravity -20.0".to_owned()), "{logs:?}");
        assert!(
            logs.contains(&"after detach 0 false".to_owned()),
            "{logs:?}"
        );
        let _ = std::fs::remove_file(&lua_path);

        let cs_path = temp_script(
            "Helpers.cs",
            r#"
using System.Globalization;
using Fabr;

public class Helpers : FabrBehaviour
{
    public override void Start()
    {
        Transform root = GameObject.Find("Root").transform;
        Transform child = root.Find("Child");
        Debug.Log("cs lossy " + child.lossyScale.x.ToString("0.0", CultureInfo.InvariantCulture));
        Vector3 d = child.TransformDirection(Vector3.forward);
        Debug.Log("cs dir " + d.x.ToString("0.0", CultureInfo.InvariantCulture));
        Debug.Log("cs childof " + child.IsChildOf(root));
        Physics.gravity = new Vector3(0f, -15f, 0f);
        Debug.Log("cs gravity " + Physics.gravity.y.ToString("0.0", CultureInfo.InvariantCulture));
        root.DetachChildren();
        Debug.Log("cs after detach " + root.childCount + " " + child.IsChildOf(root));
    }

    public override void Update() { }
}
"#,
        );
        let mut scene = Scene::new("h");
        let root = scene.create_object("Root", None);
        {
            let t = scene.object_mut(root).unwrap().transform_mut();
            t.scale = Vec3::new(2.0, 2.0, 2.0);
            t.set_euler_degrees(Vec3::new(0.0, 90.0, 0.0));
        }
        let child = scene.create_object("Child", Some(root));
        scene.object_mut(child).unwrap().transform_mut().scale = Vec3::new(1.0, 1.0, 1.0);
        let runner = scene.create_object("Runner", None);
        scene
            .object_mut(runner)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: cs_path.to_string_lossy().into_owned(),
            }));
        let engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&cs_path);
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"cs lossy 2.0".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs dir 1.0".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs childof True".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs gravity -15.0".to_owned()), "{logs:?}");
        assert!(
            logs.contains(&"cs after detach 0 False".to_owned()),
            "{logs:?}"
        );
        let _ = std::fs::remove_file(&cs_path);
    }
    #[test]
    fn csharp_op_errors_and_constructor_exceptions_are_safe() {
        // Native op error: output stays uninitialised on the Rust side; C# must not read it.
        let path = temp_script(
            "OpError.cs",
            r#"
using Fabr;

public class OpError : FabrBehaviour
{
    public override void Start()
    {
        MeshRenderer r = gameObject.GetComponent<MeshRenderer>();
        gameObject.RemoveComponent("MeshRenderer");
        Debug.Log("cs gone '" + r.mesh + "'");
        Debug.Log("cs color " + r.color.x);
    }

    public override void Update() { }
}
"#,
        );
        let mut scene = Scene::new("t");
        let cube = scene.create_object("Cube", None);
        {
            let obj = scene.object_mut(cube).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer::default()));
            obj.add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        }
        let engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"cs gone ''".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs color 0".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);

        // A behaviour constructor that throws is logged while the host is still valid and
        // reported as an engine error instead of crashing the process.
        let bad = temp_script(
            "BadCtor.cs",
            r#"
using Fabr;

public class BadCtor : FabrBehaviour
{
    private string broken = ((object)null).ToString();

    public override void Update() { }
}
"#,
        );
        let scene = scripted_scene(&bad);
        let engine = ScriptEngine::new(&scene);
        assert!(
            engine
                .errors()
                .iter()
                .any(|e| e.contains("constructor failed")),
            "{:?}",
            engine.errors()
        );
        assert!(
            engine
                .logs()
                .iter()
                .any(|l| l.contains("[csharp exception] NullReferenceException")),
            "{:?}",
            engine.logs()
        );
        assert_eq!(engine.script_count(), 0);
        let _ = std::fs::remove_file(&bad);
    }

    #[test]
    fn csharp_conditional_coroutine_waits() {
        let path = temp_script(
            "ConditionalWaits.cs",
            r#"
using System.Collections;
using Fabr;

public class ConditionalWaits : FabrBehaviour
{
    public override void Start() { StartCoroutine(Run()); }

    private IEnumerator Run()
    {
        Debug.Log("wait start");
        yield return new WaitUntil(() => Time.frameCount >= 4);
        Debug.Log("until done " + Time.frameCount);
        yield return new WaitWhile(() => Time.frameCount < 7);
        Debug.Log("while done " + Time.frameCount);
    }

    public override void Update() { }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);

        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        for _ in 0..3 {
            engine.update(0.02);
        }
        let logs = engine.logs();
        assert!(logs.contains(&"wait start".to_owned()), "{logs:?}");
        assert!(
            !logs.iter().any(|l| l.starts_with("until done")),
            "WaitUntil must keep waiting while false: {logs:?}"
        );
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"until done 4".to_owned()), "{logs:?}");
        assert!(
            !logs.iter().any(|l| l.starts_with("while done")),
            "{logs:?}"
        );
        engine.update(0.02);
        engine.update(0.02);
        let logs = engine.logs();
        assert!(
            !logs.iter().any(|l| l.starts_with("while done")),
            "WaitWhile must keep waiting while true: {logs:?}"
        );
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"while done 7".to_owned()), "{logs:?}");
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn lua_awake_deactivating_skips_enable_and_start_until_active() {
        let path = temp_script(
            "awake_off.lua",
            r#"
function Awake()
  Debug.Log("awake")
  gameObject:SetActive(false)
end
function OnEnable() Debug.Log("enable") end
function Start() Debug.Log("start") end
function Update() Debug.Log("update") end
function OnDisable() Debug.Log("disable") end
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert_eq!(logs, ["awake"], "Awake deactivated the object: {logs:?}");
        engine.update(0.02);
        assert_eq!(engine.logs(), ["awake"], "nothing runs while inactive");
        let handle = engine
            .world()
            .objects()
            .find(|(_, o)| o.name == "Cube")
            .map(|(h, _)| h.bits())
            .unwrap();
        engine
            .runtime()
            .execute(Op::SetActive, &[Value::Handle(handle), Value::Bool(true)])
            .unwrap();
        engine.update(0.02);
        let logs = engine.logs();
        assert_eq!(&logs[1..], &["enable", "start", "update"], "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn lua_components_expose_gameobject_transform_and_name() {
        let path = temp_script(
            "component_props.lua",
            r#"
function Start()
  local cam = Camera.main
  Debug.Log("cam " .. cam.gameObject.name .. " " .. cam.transform.name .. " " .. cam.name)
  local r = gameObject:GetComponent("MeshRenderer")
  Debug.Log("mr " .. r.name .. " " .. r.gameObject.name .. " " .. r.transform.name)
  r.name = "Renamed"
  Debug.Log("renamed " .. gameObject.name .. " " .. r.name)
end
function Update() end
"#,
        );
        let mut scene = Scene::new("t");
        let cam = scene.create_object("Main Camera", None);
        scene
            .object_mut(cam)
            .unwrap()
            .add_component(Component::Camera(fabr_scene::Camera::default()));
        let cube = scene.create_object("Cube", None);
        {
            let obj = scene.object_mut(cube).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer::default()));
            obj.add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        }
        let engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(
            logs.contains(&"cam Main Camera Main Camera Main Camera".to_owned()),
            "{logs:?}"
        );
        assert!(logs.contains(&"mr Cube Cube Cube".to_owned()), "{logs:?}");
        assert!(
            logs.contains(&"renamed Renamed Renamed".to_owned()),
            "{logs:?}"
        );
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn lua_coroutine_started_in_update_does_not_resume_twice_in_one_frame() {
        let path = temp_script(
            "coro_frame.lua",
            r#"
local started = false
function Update()
  Debug.Log("u" .. Time.frameCount)
  if not started then
    started = true
    StartCoroutine(function()
      Debug.Log("c1 " .. Time.frameCount)
      coroutine.yield(nil)
      Debug.Log("c2 " .. Time.frameCount)
      coroutine.yield(WaitForSeconds(0.001))
      Debug.Log("c3 " .. Time.frameCount)
    end)
  end
end
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"c1 1.0".to_owned()), "{logs:?}");
        assert!(
            !logs.contains(&"c2 1.0".to_owned()),
            "no same-frame resume: {logs:?}"
        );
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"c2 2.0".to_owned()), "{logs:?}");
        assert!(
            !logs.contains(&"c3 2.0".to_owned()),
            "short WaitForSeconds waits a frame: {logs:?}"
        );
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"c3 3.0".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_coroutine_started_in_update_does_not_resume_twice_in_one_frame() {
        let path = temp_script(
            "CoroFrame.cs",
            r#"
using System.Collections;
using Fabr;

public class CoroFrame : FabrBehaviour
{
    private bool started;

    public override void Update()
    {
        if (!started)
        {
            started = true;
            StartCoroutine(Run());
        }
    }

    private IEnumerator Run()
    {
        Debug.Log("cs c1 " + Time.frameCount);
        yield return null;
        Debug.Log("cs c2 " + Time.frameCount);
        yield return new WaitForSeconds(0.001f);
        Debug.Log("cs c3 " + Time.frameCount);
    }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);

        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"cs c1 1".to_owned()), "{logs:?}");
        assert!(
            !logs.contains(&"cs c2 1".to_owned()),
            "no same-frame resume: {logs:?}"
        );
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"cs c2 2".to_owned()), "{logs:?}");
        assert!(!logs.contains(&"cs c3 2".to_owned()), "{logs:?}");
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"cs c3 3".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn lua_transform_hierarchy_returns_transform_wrappers() {
        let path = temp_script(
            "transform_wrap.lua",
            r#"
function Start()
  Debug.Log("p " .. transform.parent.name .. " pp " .. transform.parent.parent.name .. " root " .. transform.root.name)
  Debug.Log("gc " .. transform.parent:GetChild(0).name .. " find " .. string.format("%.1f", transform.parent:Find("Leaf").localPosition.z))
  Debug.Log("go " .. transform.gameObject.name .. " same " .. tostring(transform.parent:GetChild(0).transform == transform.parent:GetChild(0)))
end
function Update() end
"#,
        );
        let mut scene = Scene::new("t");
        let root = scene.create_object("Root", None);
        let mid = scene.create_object("Mid", Some(root));
        let leaf = scene.create_object("Leaf", Some(mid));
        scene.object_mut(leaf).unwrap().transform_mut().position = Vec3::new(0.0, 0.0, 1.5);
        scene
            .object_mut(leaf)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
        let engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(
            logs.contains(&"p Mid pp Root root Root".to_owned()),
            "{logs:?}"
        );
        assert!(logs.contains(&"gc Leaf find 1.5".to_owned()), "{logs:?}");
        assert!(logs.contains(&"go Leaf same true".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn lua_and_csharp_mathf_edge_values() {
        let lua_path = temp_script(
            "math_edge.lua",
            r#"
function Start()
  Debug.Log("sign " .. Mathf.Sign(0) .. " " .. Mathf.Sign(-2) .. " " .. Mathf.Sign(3))
  Debug.Log("round " .. Mathf.Round(0.5) .. " " .. Mathf.Round(1.5) .. " " .. Mathf.Round(-1.5) .. " " .. Mathf.Round(2.4))
  local q = Quaternion.LookRotation(Vector3.zero)
  local v = q * Vector3.right
  Debug.Log(string.format("look %.1f %.1f %.1f", v.x, v.y, v.z))
  Debug.Log("angle " .. Vector3.Angle(Vector3(0, 0, 0), Vector3(1, 0, 0)))
end
function Update() end
"#,
        );
        let scene = scripted_scene(&lua_path);
        let engine = ScriptEngine::new(&scene);

        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"sign 1 -1 1".to_owned()), "{logs:?}");
        assert!(logs.contains(&"round 0 2 -2 2".to_owned()), "{logs:?}");
        assert!(logs.contains(&"look 1.0 0.0 0.0".to_owned()), "{logs:?}");
        assert!(logs.contains(&"angle 0".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&lua_path);

        let cs_path = temp_script(
            "MathEdge.cs",
            r#"
using System.Globalization;
using Fabr;

public class MathEdge : FabrBehaviour
{
    public override void Start()
    {
        Debug.Log("cs sign " + Mathf.Sign(0f) + " " + Mathf.Sign(-2f) + " " + Mathf.Sign(3f));
        Debug.Log("cs round " + Mathf.Round(0.5f) + " " + Mathf.Round(1.5f) + " " + Mathf.Round(-1.5f) + " " + Mathf.Round(2.4f));
        Quaternion q = Quaternion.LookRotation(Vector3.zero);
        Vector3 v = q * Vector3.right;
        Debug.Log("cs look " + v.x.ToString("0.0", CultureInfo.InvariantCulture) + " " + v.y.ToString("0.0", CultureInfo.InvariantCulture) + " " + v.z.ToString("0.0", CultureInfo.InvariantCulture));
    }

    public override void Update() { }
}
"#,
        );
        let scene = scripted_scene(&cs_path);
        let engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&cs_path);
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"cs sign 1 -1 1".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs round 0 2 -2 2".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs look 1.0 0.0 0.0".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&cs_path);
    }
    #[test]
    fn lua_failed_script_load_is_cached_until_file_changes() {
        let dir = std::env::temp_dir().join(format!("fabr-script-fail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("late.lua");
        let _ = std::fs::remove_file(&missing);
        let mut scene = Scene::new("t");
        let cube = scene.create_object("Cube", None);
        scene
            .object_mut(cube)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: missing.to_string_lossy().into_owned(),
            }));
        let mut engine = ScriptEngine::new(&scene);
        assert_eq!(engine.errors().len(), 1, "{:?}", engine.errors());
        // An unrelated world revision must not retry (and re-report) the failed load.
        engine
            .runtime()
            .execute(
                Op::CreateGameObject,
                &[Value::Str("Other".into()), Value::Nil],
            )
            .unwrap();
        engine.update(0.02);
        assert_eq!(engine.errors().len(), 1, "{:?}", engine.errors());
        engine
            .runtime()
            .execute(
                Op::CreateGameObject,
                &[Value::Str("Other2".into()), Value::Nil],
            )
            .unwrap();
        engine.update(0.02);
        assert_eq!(engine.errors().len(), 1, "{:?}", engine.errors());
        // Creating the file changes its modification state and retries without a revision bump.
        std::fs::write(
            &missing,
            "function Start() Debug.Log(\"late started\") end\nfunction Update() end\n",
        )
        .unwrap();
        engine.update(0.02);
        assert!(
            engine.logs().contains(&"late started".to_owned()),
            "{:?}",
            engine.logs()
        );
        assert_eq!(engine.errors().len(), 1, "{:?}", engine.errors());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lua_awake_deactivation_skips_other_lifecycle_hooks() {
        let b_path = temp_script(
            "b_awake_skip.lua",
            r#"
function Awake() Debug.Log("b awake") end
function OnEnable() Debug.Log("b enable") end
function Start() Debug.Log("b start") end
function Update() end
"#,
        );
        let a_path = temp_script(
            "a_deactivate_b.lua",
            r#"
function Awake()
  Debug.Log("a awake")
  GameObject.Find("B"):SetActive(false)
end
function Update() end
"#,
        );
        let mut scene = Scene::new("t");
        let a = scene.create_object("A", None);
        scene
            .object_mut(a)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: a_path.to_string_lossy().into_owned(),
            }));
        let b = scene.create_object("B", None);
        scene
            .object_mut(b)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: b_path.to_string_lossy().into_owned(),
            }));
        let mut engine = ScriptEngine::new(&scene);
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"a awake".to_owned()), "{logs:?}");
        assert!(
            !logs.iter().any(|l| l.starts_with("b ")),
            "object deactivated by another Awake runs no hooks: {logs:?}"
        );
        let _ = std::fs::remove_file(&a_path);
        let _ = std::fs::remove_file(&b_path);
    }

    #[test]
    fn lua_destroyed_object_does_not_resume_coroutines() {
        let path = temp_script(
            "coro_destroy.lua",
            r#"
local killed = false
function Start()
  StartCoroutine(function()
    coroutine.yield(nil)
    Debug.Log("resumed")
  end)
end
function Update()
  if not killed then
    killed = true
    Destroy(gameObject)
  end
end
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        engine.update(0.02);
        engine.update(0.02);
        assert!(
            !engine.logs().contains(&"resumed".to_owned()),
            "coroutine must stop with its owner: {:?}",
            engine.logs()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_repaired_constructor_loads_after_file_change() {
        let path = temp_script(
            "RepairCtor.cs",
            r#"
using Fabr;

public class RepairCtor : FabrBehaviour
{
    private string broken = ((object)null).ToString();
    public override void Start() { Debug.Log("repaired start"); }
    public override void Update() { }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            return;
        }
        assert!(
            engine
                .errors()
                .iter()
                .any(|e| e.contains("constructor failed")),
            "{:?}",
            engine.errors()
        );
        assert_eq!(engine.script_count(), 0);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(
            &path,
            r#"
using Fabr;

public class RepairCtor : FabrBehaviour
{
    public override void Start() { Debug.Log("repaired start"); }
    public override void Update() { }
}
"#,
        )
        .unwrap();
        engine.update(0.02);
        assert_eq!(engine.script_count(), 1, "{:?}", engine.errors());
        assert!(
            engine.logs().contains(&"repaired start".to_owned()),
            "{:?}",
            engine.logs()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn lua_activated_in_update_initializes_next_frame() {
        let b_path = temp_script(
            "b_script.lua",
            r#"
function Awake() Debug.Log("b awake") end
function OnEnable() Debug.Log("b enable") end
function Start() Debug.Log("b start") end
function Update() Debug.Log("b update") end
function LateUpdate() Debug.Log("b late") end
"#,
        );
        let a_path = temp_script(
            "a_script.lua",
            r#"
local b
local done = false
function Start()
  b = GameObject.Find("B")
  b:SetActive(false)
  Debug.Log("a start")
end
function Update()
  if not done then
    done = true
    b:SetActive(true)
    Debug.Log("a update")
  end
end
"#,
        );
        let mut scene = Scene::new("t");
        let a = scene.create_object("A", None);
        scene
            .object_mut(a)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: a_path.to_string_lossy().into_owned(),
            }));
        let b = scene.create_object("B", None);
        scene
            .object_mut(b)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: b_path.to_string_lossy().into_owned(),
            }));
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(logs.contains(&"a start".to_owned()), "{logs:?}");
        for bad in ["b start", "b update", "b late"] {
            assert!(
                !logs.iter().any(|l| l == bad),
                "{bad} ran before B was active: {logs:?}"
            );
        }
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"a update".to_owned()), "{logs:?}");
        for bad in ["b start", "b update", "b late"] {
            assert!(
                !logs.iter().any(|l| l == bad),
                "{bad} ran in the frame B was activated: {logs:?}"
            );
        }
        engine.update(0.02);
        let logs = engine.logs();
        for expected in ["b start", "b update", "b late"] {
            assert!(
                logs.contains(&expected.to_owned()),
                "missing {expected}: {logs:?}"
            );
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&a_path);
        let _ = std::fs::remove_file(&b_path);
    }

    #[test]
    fn lua_destroyed_in_fixed_update_skips_collision_callbacks() {
        use fabr_scene::{BoxCollider, Rigidbody};
        let path = temp_script(
            "self_destruct.lua",
            r#"
local done = false
function FixedUpdate()
  if not done then
    done = true
    Object.Destroy(gameObject)
  end
end
function OnCollisionEnter(other) Debug.Log("collision " .. other.name) end
"#,
        );
        let mut scene = Scene::new("phys");
        let ground = scene.create_object("Ground", None);
        {
            let obj = scene.object_mut(ground).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider {
                size: Vec3::new(20.0, 1.0, 20.0),
                is_trigger: false,
            }));
            obj.transform_mut().position = Vec3::new(0.0, -0.5, 0.0);
        }
        let cube = scene.create_object("Cube", None);
        {
            let obj = scene.object_mut(cube).unwrap();
            obj.add_component(Component::BoxCollider(BoxCollider::default()));
            obj.add_component(Component::Rigidbody(Rigidbody::default()));
            obj.add_component(Component::Script(ScriptComponent {
                script: path.to_string_lossy().into_owned(),
            }));
            obj.transform_mut().position = Vec3::new(0.0, 0.5, 0.0);
        }
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.05);
        let logs = engine.logs();
        assert!(
            !logs.iter().any(|l| l.starts_with("collision ")),
            "destroyed object must not receive collision callbacks: {logs:?}"
        );
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn runtime_loaded_audio_autoplays_once() {
        let wav = write_test_wav();
        let dir =
            std::env::temp_dir().join(format!("fabr-script-audio-load-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut scene_b = Scene::new("b");
        let obj = scene_b.create_object("Speaker", None);
        scene_b
            .object_mut(obj)
            .unwrap()
            .add_component(Component::AudioSource(fabr_scene::AudioSource {
                clip: Some(wav.to_string_lossy().into_owned()),
                volume: 0.5,
                looping: false,
                play_on_awake: true,
            }));
        let path_b = dir.join("b.ember");
        scene_b.save(&path_b).unwrap();
        let engine = ScriptEngine::new(&Scene::new("a"));
        engine
            .runtime()
            .execute(
                Op::LoadScene,
                &[
                    Value::Str(path_b.to_string_lossy().into_owned()),
                    Value::Bool(false),
                ],
            )
            .unwrap();
        let mut engine = engine;
        engine.update(0.02);
        let voices = engine.audio().lock().unwrap().active_voices();
        assert_eq!(
            voices,
            1,
            "play_on_awake fires for scene-loaded audio: {:?}",
            engine.errors()
        );
        engine
            .runtime()
            .execute(
                Op::CreateGameObject,
                &[Value::Str("Bumper".into()), Value::Nil],
            )
            .unwrap();
        engine.update(0.02);
        assert_eq!(
            engine.audio().lock().unwrap().active_voices(),
            1,
            "does not replay"
        );
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn lua_coroutine_after_fixed_resume_waits_next_frame() {
        let path = temp_script(
            "coro_fixed.lua",
            r#"
function Start()
  StartCoroutine(function()
    coroutine.yield(WaitForFixedUpdate())
    Debug.Log("fixed " .. Time.frameCount)
    coroutine.yield(nil)
    Debug.Log("after " .. Time.frameCount)
  end)
end
function Update() end
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.05);
        let logs = engine.logs();
        assert!(logs.contains(&"fixed 1.0".to_owned()), "{logs:?}");
        assert!(
            !logs.contains(&"after 1.0".to_owned()),
            "null waits for the next frame: {logs:?}"
        );
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"after 2.0".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_coroutine_fixed_resume_and_cancellation() {
        let path = temp_script(
            "CoroFixed.cs",
            r#"
using System.Collections;
using Fabr;

public class CoroFixed : FabrBehaviour
{
    private Coroutine victim;

    public override void Start()
    {
        StartCoroutine(FixedThenNull());
        StartCoroutine(Stopper());
        victim = StartCoroutine(Victim());
    }

    private IEnumerator FixedThenNull()
    {
        yield return new WaitForFixedUpdate();
        Debug.Log("cs fixed " + Time.frameCount);
        yield return null;
        Debug.Log("cs after " + Time.frameCount);
    }

    private IEnumerator Stopper()
    {
        Debug.Log("cs stopper 1");
        yield return null;
        Debug.Log("cs stopper 2");
        StopCoroutine(victim);
        yield return null;
        Debug.Log("cs stopper 3");
    }

    private IEnumerator Victim()
    {
        int i = 0;
        while (true)
        {
            i++;
            Debug.Log("cs victim " + i);
            yield return null;
        }
    }

    public override void Update() { }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);

        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.05);
        let logs = engine.logs();
        assert!(logs.contains(&"cs fixed 1".to_owned()), "{logs:?}");
        assert!(
            !logs.contains(&"cs after 1".to_owned()),
            "null resumes next frame: {logs:?}"
        );
        assert!(logs.contains(&"cs stopper 2".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs victim 1".to_owned()), "{logs:?}");
        assert!(
            !logs.contains(&"cs victim 2".to_owned()),
            "StopCoroutine cancels the target before it ticks: {logs:?}"
        );
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"cs after 2".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs stopper 3".to_owned()), "{logs:?}");
        let mut victim_count = 0;
        engine.update(0.02);
        for line in engine.logs() {
            if line.starts_with("cs victim ") {
                victim_count += 1;
            }
        }
        assert_eq!(victim_count, 1, "victim stays cancelled");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_conditional_predicate_exception_is_isolated() {
        let path = temp_script(
            "PredThrow.cs",
            r#"
using System;
using System.Collections;
using Fabr;

public class PredThrow : FabrBehaviour
{
    public override void Start()
    {
        StartCoroutine(Bad());
        StartCoroutine(Good());
    }

    private bool Boom()
    {
        throw new InvalidOperationException("pred boom");
    }

    private IEnumerator Bad()
    {
        yield return new WaitUntil(Boom);
        Debug.Log("cs bad resumed");
    }

    private IEnumerator Good()
    {
        int i = 0;
        while (true)
        {
            i++;
            Debug.Log("cs good " + i);
            yield return null;
        }
    }

    public override void Update() { }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);

        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.02);
        engine.update(0.02);
        let logs = engine.logs();
        assert!(
            logs.contains(&"[csharp exception] InvalidOperationException: pred boom".to_owned()),
            "{logs:?}"
        );
        assert!(
            logs.iter().filter(|l| l.contains("pred boom")).count() == 1,
            "failing predicate is reported once: {logs:?}"
        );
        assert!(
            logs.contains(&"cs good 2".to_owned()),
            "other coroutines keep running: {logs:?}"
        );
        assert!(!logs.contains(&"cs bad resumed".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csharp_add_component_camera_and_light_return_wrappers() {
        let path = temp_script(
            "AddCam.cs",
            r#"
using Fabr;

public class AddCam : FabrBehaviour
{
    public override void Start()
    {
        GameObject cube = GameObject.CreatePrimitive(PrimitiveType.Cube);
        Camera cam = cube.AddComponent<Camera>();
        Light light = cube.AddComponent<Light>();
        Debug.Log("cs add cam " + (cam != null) + " light " + (light != null));
        cam.fieldOfView = 70f;
        light.intensity = 1.5f;
        Debug.Log("cs values " + cam.fieldOfView + " " + light.intensity);
    }

    public override void Update() { }
}
"#,
        );
        let scene = scripted_scene(&path);
        let engine = ScriptEngine::new(&scene);

        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        let logs = engine.logs();
        assert!(
            logs.contains(&"cs add cam True light True".to_owned()),
            "{logs:?}"
        );
        assert!(logs.contains(&"cs values 70 1.5".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn csharp_stop_all_coroutines_cancels_later_entries_in_same_tick() {
        let path = temp_script(
            "StopAll.cs",
            r#"
using System.Collections;
using Fabr;

public class StopAll : FabrBehaviour
{
    public override void Start()
    {
        StartCoroutine(A());
        StartCoroutine(B());
    }

    private IEnumerator A()
    {
        Debug.Log("cs a1");
        yield return null;
        Debug.Log("cs a2");
        StopAllCoroutines();
        yield return null;
        Debug.Log("cs a3");
    }

    private IEnumerator B()
    {
        int i = 0;
        while (true)
        {
            i++;
            Debug.Log("cs b " + i);
            yield return null;
        }
    }

    public override void Update() { }
}
"#,
        );
        let scene = scripted_scene(&path);
        let mut engine = ScriptEngine::new(&scene);

        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            eprintln!("skipping C# test: dotnet unavailable");
            return;
        }
        if engine.errors().iter().any(|e| e.contains("dotnet")) {
            let _ = std::fs::remove_file(&path);
            return;
        }
        assert!(engine.errors().is_empty(), "{:?}", engine.errors());
        engine.update(0.02);
        let logs = engine.logs();
        assert!(logs.contains(&"cs a2".to_owned()), "{logs:?}");
        assert!(logs.contains(&"cs b 1".to_owned()), "{logs:?}");
        assert!(
            !logs.contains(&"cs b 2".to_owned()),
            "cancelled before ticking: {logs:?}"
        );
        engine.update(0.02);
        let logs = engine.logs();
        assert!(!logs.contains(&"cs a3".to_owned()), "{logs:?}");
        assert!(!logs.contains(&"cs b 2".to_owned()), "{logs:?}");
        let _ = std::fs::remove_file(&path);
    }
}
