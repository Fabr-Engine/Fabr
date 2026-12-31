use std::path::{Path, PathBuf};
use std::process::Command;

use fabr_math::Vec3;
use fabr_scene::{Component, Scene, ScriptComponent, Transform};
use fabr_script::ScriptEngine;

fn plugin_lib() -> PathBuf {
    let status = Command::new("cargo")
        .args(["build", "-q", "-p", "fabr_spin"])
        .status()
        .expect("run cargo build");
    assert!(status.success(), "fabr_spin must build");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.join("target/debug").join(format!(
        "{}fabr_spin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ))
}

fn scripted_scene(path: &Path) -> Scene {
    let mut scene = Scene::new("plugin_test");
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

#[test]
fn rust_plugin_runs_and_hot_reloads() {
    let lib = plugin_lib();
    let dir = std::env::temp_dir().join(format!("fabr-plugin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join(format!(
        "{}spin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    std::fs::copy(&lib, &script).unwrap();

    let scene = scripted_scene(&script);
    let mut engine = ScriptEngine::new(&scene);
    assert_eq!(engine.script_count(), 1);
    assert!(engine.errors().is_empty(), "{:?}", engine.errors());
    engine.update(0.5);
    assert_eq!(engine.logs(), vec!["rust spin start: Cube".to_owned()]);

    {
        let world = engine.world();
        let (cube, _) = world.objects().find(|(_, o)| o.name == "Cube").unwrap();
        let cube = world.get::<Transform>(cube).unwrap();
        assert!(
            (cube.euler_degrees().y - 60.0).abs() < 1e-2,
            "{:?}",
            cube.euler_degrees()
        );
        let (marker, _) = world.objects().find(|(_, o)| o.name == "Marker").unwrap();
        let marker = world.get::<Transform>(marker).unwrap();
        assert!((marker.position - Vec3::new(0.25, 0.0, 0.0)).length() < 1e-5);
    }

    // Replace the library with a fresh copy (new mtime): the engine must reload it and
    // start a fresh instance.
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::copy(&lib, &script).unwrap();
    engine.update(0.5);
    assert_eq!(
        engine.logs(),
        vec![
            "rust spin start: Cube".to_owned(),
            "rust spin start: Cube".to_owned()
        ]
    );
    let world = engine.world();
    let (cube, _) = world.objects().find(|(_, o)| o.name == "Cube").unwrap();
    let t = world.get::<Transform>(cube).unwrap();
    let euler = t.euler_degrees();
    assert!(
        (euler.y - 120.0).abs() < 1e-2,
        "fresh instance keeps turning the same object: {euler:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
