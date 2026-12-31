use std::path::Path;

use fabr_math::Vec3;
use fabr_scene::{Component, Scene, ScriptComponent, Transform};
use fabr_script::ScriptEngine;

fn scripted_scene(path: &Path) -> Scene {
    let mut scene = Scene::new("cs_test");
    let cube = scene.create_object("Cube", None);
    scene
        .object_mut(cube)
        .unwrap()
        .add_component(Component::Script(ScriptComponent {
            script: path.to_string_lossy().into_owned(),
        }));
    scene.create_object("Marker", None);
    scene
}

fn dotnet_available() -> bool {
    std::process::Command::new("dotnet")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn csharp_script_runs_and_hot_reloads() {
    if !dotnet_available() {
        eprintln!("dotnet not installed; skipping C# host test");
        return;
    }
    let dir = std::env::temp_dir().join(format!("fabr-cs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("spin.cs");
    let source = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scripts/spin.cs"),
    )
    .unwrap();
    std::fs::write(&script, &source).unwrap();

    let scene = scripted_scene(&script);
    let mut engine = ScriptEngine::new(&scene);
    assert!(
        engine.errors().is_empty(),
        "C# load errors: {:?}",
        engine.errors()
    );
    assert_eq!(engine.script_count(), 1);
    engine.update(0.5);
    assert_eq!(engine.logs(), vec!["cs spin start: Cube".to_owned()]);
    {
        let world = engine.world();
        let (cube, _) = world.objects().find(|(_, o)| o.name == "Cube").unwrap();
        let t = world.get::<Transform>(cube).unwrap();
        let euler = t.euler_degrees();
        assert!((euler.y - 45.0).abs() < 1e-2, "euler was {euler:?}");
        let (marker, _) = world.objects().find(|(_, o)| o.name == "Marker").unwrap();
        let m = world.get::<Transform>(marker).unwrap();
        assert!((m.position - Vec3::new(0.25, 0.0, 0.0)).length() < 1e-5);
    }

    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&script, source.replace("90f", "180f")).unwrap();
    engine.update(0.5);
    assert_eq!(
        engine.logs(),
        vec![
            "cs spin start: Cube".to_owned(),
            "cs spin start: Cube".to_owned()
        ]
    );
    let world = engine.world();
    let (cube, _) = world.objects().find(|(_, o)| o.name == "Cube").unwrap();
    let t = world.get::<Transform>(cube).unwrap();
    let euler = t.euler_degrees();
    assert!(
        (euler.y - 135.0).abs() < 1e-2,
        "reloaded script runs at 180 deg/s: {euler:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
