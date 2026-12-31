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
    use fabr_scene::{Component, Scene, ScriptComponent, Transform};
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
        let dir = std::env::temp_dir().join(format!("fabr-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tone.wav");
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
        let _ = std::fs::remove_dir_all(wav.parent().unwrap());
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
}
