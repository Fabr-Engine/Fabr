//! Fabr game export: cooks a scene, its referenced assets and scripts into a package
//! directory with a manifest the player binary reads.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use fabr_scene::{
    AudioSource, Component, GameObject, MeshRenderer, MeshSource, Prefab, Scene, ScriptComponent,
    SpriteRenderer,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Runtime {
    Lua,
    Rust,
    Cs,
}

impl Runtime {
    pub fn name(self) -> &'static str {
        match self {
            Runtime::Lua => "lua",
            Runtime::Rust => "rust",
            Runtime::Cs => "cs",
        }
    }

    pub fn cargo_feature(self) -> Option<&'static str> {
        match self {
            Runtime::Lua => Some("lua"),
            Runtime::Rust => Some("rust"),
            Runtime::Cs => None,
        }
    }

    pub fn from_script_path(path: &str) -> Option<Runtime> {
        match Path::new(path).extension().and_then(|e| e.to_str()) {
            Some("lua") => Some(Runtime::Lua),
            Some("so") | Some("dylib") | Some("dll") => Some(Runtime::Rust),
            Some("cs") => Some(Runtime::Cs),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackageManifest {
    pub name: String,
    pub scene: String,
    pub files: Vec<String>,
    pub runtimes: Vec<String>,
}

impl PackageManifest {
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let config = ron::ser::PrettyConfig::default();
        let text = ron::ser::to_string_pretty(self, config)
            .map_err(|e| format!("serialize manifest: {e}"))?;
        std::fs::write(path, text).map_err(|e| format!("write {}: {e}", path.display()))
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text =
            std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        ron::from_str(&text).map_err(|e| format!("parse {}: {e}", path.display()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CookedFile {
    pub path: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CookReport {
    pub scene: String,
    pub files: Vec<CookedFile>,
    pub runtimes: Vec<Runtime>,
    pub total_bytes: u64,
}

fn push_unique(out: &mut Vec<String>, path: &str) {
    if !out.iter().any(|p| p == path) {
        out.push(path.to_owned());
    }
}

fn collect_object_references(object: &GameObject, refs: &mut Vec<String>) {
    for component in &object.components {
        match component {
            Component::MeshRenderer(MeshRenderer { mesh, material }) => {
                if let MeshSource::Asset(path) = mesh {
                    push_unique(refs, path);
                }
                if let Some(texture) = &material.texture
                    && !texture.trim().is_empty()
                {
                    push_unique(refs, texture);
                }
            }
            Component::AudioSource(AudioSource {
                clip: Some(clip), ..
            }) if !clip.trim().is_empty() => {
                push_unique(refs, clip);
            }
            Component::Script(ScriptComponent { script }) if !script.trim().is_empty() => {
                push_unique(refs, script);
            }
            Component::SpriteRenderer(SpriteRenderer { texture, .. })
                if !texture.trim().is_empty() =>
            {
                push_unique(refs, texture);
            }
            _ => {}
        }
    }
}

/// Every external file a scene references: models, textures, audio clips and scripts.
pub fn collect_references(scene: &Scene) -> Vec<String> {
    let mut refs = Vec::new();
    for object in &scene.objects {
        collect_object_references(object, &mut refs);
    }
    refs
}

/// Every external file a prefab references.
pub fn collect_prefab_references(prefab: &Prefab) -> Vec<String> {
    let mut refs = Vec::new();
    for object in &prefab.objects {
        collect_object_references(object, &mut refs);
    }
    refs
}

fn collect_object_runtimes(object: &GameObject, set: &mut BTreeSet<Runtime>) {
    if let Some(script) = object.get::<ScriptComponent>()
        && let Some(runtime) = Runtime::from_script_path(&script.script)
    {
        set.insert(runtime);
    }
}

/// Script runtimes needed by a scene (a game only ships the runtimes it uses).
pub fn required_runtimes(scene: &Scene) -> Vec<Runtime> {
    let mut set = BTreeSet::new();
    for object in &scene.objects {
        collect_object_runtimes(object, &mut set);
    }
    set.into_iter().collect()
}

fn copy_into(source_root: &Path, out_dir: &Path, relative: &str) -> Result<u64, String> {
    let rel = Path::new(relative);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!(
            "asset path must stay inside the project: {relative}"
        ));
    }
    let root_canon = std::fs::canonicalize(source_root)
        .map_err(|e| format!("resolve {}: {e}", source_root.display()))?;
    let source = source_root.join(rel);
    let source_canon =
        std::fs::canonicalize(&source).map_err(|e| format!("read {}: {e}", source.display()))?;
    if !source_canon.starts_with(&root_canon) {
        return Err(format!("asset path escapes the project: {relative}"));
    }
    let bytes =
        std::fs::read(&source_canon).map_err(|e| format!("read {}: {e}", source.display()))?;
    let dest = out_dir.join(rel);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    std::fs::write(&dest, &bytes).map_err(|e| format!("write {}: {e}", dest.display()))?;
    Ok(bytes.len() as u64)
}

/// Copies every file under `source_root/<tree>` into `out_dir`, skipping files already cooked.
fn copy_tree(
    source_root: &Path,
    out_dir: &Path,
    tree: &str,
    files: &mut Vec<CookedFile>,
) -> Result<(), String> {
    let dir = source_root.join(tree);
    let root_meta = match std::fs::symlink_metadata(&dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("stat {}: {err}", dir.display())),
    };
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Ok(());
    }
    let out_canon = std::fs::canonicalize(out_dir).ok();
    let mut stack = vec![dir];
    let mut rels = Vec::new();
    while let Some(current) = stack.pop() {
        for entry in
            std::fs::read_dir(&current).map_err(|e| format!("read {}: {e}", current.display()))?
        {
            let entry = entry.map_err(|e| format!("read {}: {e}", current.display()))?;
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path)
                .map_err(|e| format!("stat {}: {e}", path.display()))?;
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if out_canon.is_some()
                    && std::fs::canonicalize(&path).ok().as_deref() == out_canon.as_deref()
                {
                    continue;
                }
                stack.push(path);
            } else if meta.is_file() {
                let rel = path
                    .strip_prefix(source_root)
                    .map_err(|e| format!("strip prefix {}: {e}", path.display()))?
                    .to_string_lossy()
                    .replace('\\', "/");
                rels.push(rel);
            }
        }
    }
    rels.sort();
    for rel in rels {
        if files.iter().any(|f| f.path == rel) {
            continue;
        }
        let bytes = copy_into(source_root, out_dir, &rel)?;
        files.push(CookedFile { path: rel, bytes });
    }
    Ok(())
}

/// Collects every file with extension `ext` under `dir` (recursively, skipping symlinks).
fn collect_documents(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("stat {}: {err}", dir.display())),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Ok(());
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in
            std::fs::read_dir(&current).map_err(|e| format!("read {}: {e}", current.display()))?
        {
            let entry = entry.map_err(|e| format!("read {}: {e}", current.display()))?;
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path)
                .map_err(|e| format!("stat {}: {e}", path.display()))?;
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() && path.extension().and_then(|e| e.to_str()) == Some(ext) {
                out.push(path);
            }
        }
    }
    Ok(())
}

/// Cooks `scene_path` (resolved against `source_root`) into `out_dir`: the scene, every
/// referenced asset/script with its relative path, and `game.fabr`.
pub fn cook(source_root: &Path, scene_path: &Path, out_dir: &Path) -> Result<CookReport, String> {
    let scene = Scene::load(scene_path)?;
    let scene_name = scene_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("invalid scene path {}", scene_path.display()))?;
    let scene_rel = format!("scenes/{scene_name}");
    if let Ok(existing) = std::fs::canonicalize(source_root.join("scenes").join(scene_name))
        && let Ok(entry) = std::fs::canonicalize(scene_path)
        && existing != entry
    {
        return Err(format!(
            "scene name collision: {} and {} both cook to {scene_rel}",
            scene_path.display(),
            existing.display()
        ));
    }

    if out_dir.exists() {
        std::fs::remove_dir_all(out_dir)
            .map_err(|e| format!("clean {}: {e}", out_dir.display()))?;
    }
    std::fs::create_dir_all(out_dir).map_err(|e| format!("create {}: {e}", out_dir.display()))?;

    let mut files = Vec::new();
    let scene_dest = out_dir.join(&scene_rel);
    if let Some(parent) = scene_dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let scene_bytes = scene.to_binary();
    std::fs::write(&scene_dest, &scene_bytes)
        .map_err(|e| format!("write {}: {e}", scene_dest.display()))?;
    files.push(CookedFile {
        path: scene_rel.clone(),
        bytes: scene_bytes.len() as u64,
    });

    // Prefabs, assets and scenes can be loaded by path from scripts, so those trees are
    // cooked whole; their own references are collected below.
    for tree in ["prefabs", "assets", "scenes"] {
        copy_tree(source_root, out_dir, tree, &mut files)?;
    }

    // Every packaged scene (entry scene included) and prefab contributes its asset references
    // and script runtimes, not just the entry scene.
    let mut extra_refs: Vec<String> = Vec::new();
    let mut runtime_set: BTreeSet<Runtime> = BTreeSet::new();
    for object in &scene.objects {
        collect_object_references(object, &mut extra_refs);
        collect_object_runtimes(object, &mut runtime_set);
    }
    let mut packaged_scenes: Vec<PathBuf> = Vec::new();
    collect_documents(out_dir, "ember", &mut packaged_scenes)?;
    packaged_scenes.sort();
    for path in &packaged_scenes {
        let packaged = Scene::load(path)?;
        for object in &packaged.objects {
            collect_object_references(object, &mut extra_refs);
            collect_object_runtimes(object, &mut runtime_set);
        }
    }
    let mut packaged_prefabs: Vec<PathBuf> = Vec::new();
    collect_documents(out_dir, "prefab", &mut packaged_prefabs)?;
    packaged_prefabs.sort();
    for path in &packaged_prefabs {
        let prefab = Prefab::load(path)?;
        for object in &prefab.objects {
            collect_object_references(object, &mut extra_refs);
            collect_object_runtimes(object, &mut runtime_set);
        }
    }
    for reference in extra_refs {
        if files.iter().any(|f| f.path == reference) {
            continue;
        }
        let bytes = copy_into(source_root, out_dir, &reference)?;
        files.push(CookedFile {
            path: reference,
            bytes,
        });
    }
    for file in &files {
        if let Some(runtime) = Runtime::from_script_path(&file.path) {
            runtime_set.insert(runtime);
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));

    let runtimes: Vec<Runtime> = runtime_set.into_iter().collect();
    let manifest = PackageManifest {
        name: scene.name.clone(),
        scene: scene_rel.clone(),
        files: files.iter().map(|f| f.path.clone()).collect(),
        runtimes: runtimes.iter().map(|r| r.name().to_owned()).collect(),
    };
    manifest.save(&out_dir.join("game.fabr"))?;

    let total_bytes = files.iter().map(|f| f.bytes).sum();
    Ok(CookReport {
        scene: scene_rel,
        files,
        runtimes,
        total_bytes,
    })
}

/// Cargo features needed to build a player that ships only the scene's script runtimes.
pub fn player_features(runtimes: &[Runtime]) -> Vec<&'static str> {
    runtimes.iter().filter_map(|r| r.cargo_feature()).collect()
}

pub fn player_binary_name() -> String {
    format!("fabr_player{}", std::env::consts::EXE_SUFFIX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fabr_scene::{
        AudioSource, BoxCollider, Light, Material, MeshKind, MeshRenderer, MeshSource, Rigidbody,
    };
    use std::path::PathBuf;

    fn sample_scene(root: &Path) -> PathBuf {
        let mut scene = Scene::new("demo");
        let cube = scene.create_object("Cube", None);
        {
            let obj = scene.object_mut(cube).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Primitive(MeshKind::Cube),
                material: Material {
                    texture: Some("assets/textures/checker.png".into()),
                    ..Material::default()
                },
            }));
            obj.add_component(Component::AudioSource(AudioSource {
                clip: Some("assets/audio/tone.wav".into()),
                ..AudioSource::default()
            }));
            obj.add_component(Component::Script(ScriptComponent {
                script: "assets/scripts/spin.lua".into(),
            }));
            obj.add_component(Component::Rigidbody(Rigidbody::default()));
            obj.add_component(Component::BoxCollider(BoxCollider::default()));
        }
        let model = scene.create_object("Crate", None);
        scene
            .object_mut(model)
            .unwrap()
            .add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Asset("assets/models/crate.glb".into()),
                material: Material::default(),
            }));
        let light = scene.create_object("Light", None);
        scene
            .object_mut(light)
            .unwrap()
            .add_component(Component::Light(Light::default()));

        let scenes_dir = root.join("scenes");
        std::fs::create_dir_all(&scenes_dir).unwrap();
        let path = scenes_dir.join("demo.ember");
        scene.save(&path).unwrap();
        path
    }

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("fabr-build-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn collects_scene_references_and_runtimes() {
        let root = temp_root("refs");
        let scene_path = sample_scene(&root);
        let scene = Scene::load(&scene_path).unwrap();
        let refs = collect_references(&scene);
        assert_eq!(
            refs,
            vec![
                "assets/textures/checker.png",
                "assets/audio/tone.wav",
                "assets/scripts/spin.lua",
                "assets/models/crate.glb",
            ]
        );
        assert_eq!(required_runtimes(&scene), vec![Runtime::Lua]);
        assert_eq!(player_features(&[Runtime::Lua]), vec!["lua"]);
        assert_eq!(player_features(&[Runtime::Rust, Runtime::Cs]), vec!["rust"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cooks_scene_assets_and_manifest() {
        let root = temp_root("cook");
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for file in [
            "assets/textures/checker.png",
            "assets/audio/tone.wav",
            "assets/scripts/spin.lua",
            "assets/models/crate.glb",
        ] {
            let dest = root.join(file);
            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
            std::fs::copy(repo.join(file), dest).unwrap();
        }
        let scene_path = sample_scene(&root);
        let out = temp_root("cook-out");
        std::fs::write(out.join("stale.txt"), b"old").unwrap();

        let report = cook(&root, &scene_path, &out).unwrap();
        assert_eq!(report.scene, "scenes/demo.ember");
        assert_eq!(report.runtimes, vec![Runtime::Lua]);
        let paths: Vec<&str> = report.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "assets/audio/tone.wav",
                "assets/models/crate.glb",
                "assets/scripts/spin.lua",
                "assets/textures/checker.png",
                "scenes/demo.ember",
            ]
        );
        for file in &report.files {
            assert!(out.join(&file.path).is_file(), "cooked {}", file.path);
            assert_eq!(
                std::fs::metadata(out.join(&file.path)).unwrap().len(),
                file.bytes
            );
        }
        assert!(
            !out.join("stale.txt").exists(),
            "cook starts from a clean directory"
        );
        let manifest = PackageManifest::load(&out.join("game.fabr")).unwrap();
        assert_eq!(manifest.name, "demo");
        assert_eq!(manifest.scene, "scenes/demo.ember");
        assert_eq!(manifest.runtimes, vec!["lua".to_owned()]);
        assert_eq!(manifest.files.len(), report.files.len());
        assert_eq!(
            report.total_bytes,
            report.files.iter().map(|f| f.bytes).sum::<u64>()
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn sprite_textures_are_cooked() {
        let mut scene = Scene::new("sprites");
        let sprite = scene.create_object("Sprite", None);
        scene
            .object_mut(sprite)
            .unwrap()
            .add_component(Component::SpriteRenderer(SpriteRenderer {
                texture: "assets/textures/checker.png".into(),
                ..SpriteRenderer::default()
            }));
        assert_eq!(
            collect_references(&scene),
            vec!["assets/textures/checker.png"]
        );
        assert!(required_runtimes(&scene).is_empty());
    }

    #[test]
    fn missing_reference_is_an_error() {
        let root = temp_root("missing");
        let mut scene = Scene::new("broken");
        let obj = scene.create_object("Cube", None);
        scene
            .object_mut(obj)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: "assets/scripts/nope.lua".into(),
            }));
        let scene_path = root.join("broken.ember");
        scene.save(&scene_path).unwrap();
        let out = temp_root("missing-out");
        let err = cook(&root, &scene_path, &out).unwrap_err();
        assert!(err.contains("nope.lua"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn rejects_paths_escaping_the_project() {
        let root = temp_root("escape");
        let out = temp_root("escape-out");
        let err = copy_into(&root, &out, "../outside.lua").unwrap_err();
        assert!(err.contains("inside the project"), "{err}");
        let err = copy_into(&root, &out, "/etc/hosts").unwrap_err();
        assert!(err.contains("inside the project"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn scene_without_scripts_needs_no_runtime_features() {
        let mut scene = Scene::new("plain");
        let cube = scene.create_object("Cube", None);
        scene
            .object_mut(cube)
            .unwrap()
            .add_component(Component::MeshRenderer(MeshRenderer::default()));
        assert!(required_runtimes(&scene).is_empty());
        assert!(player_features(&[]).is_empty());
    }
    #[test]
    fn cooks_prefab_directory() {
        let root = temp_root("cook-prefab");
        let mut scene = Scene::new("p");
        scene.create_object("Cube", None);
        let scene_path = root.join("p.ember");
        scene.save(&scene_path).unwrap();
        let prefab_dir = root.join("prefabs");
        std::fs::create_dir_all(&prefab_dir).unwrap();
        std::fs::write(
            prefab_dir.join("crate.prefab"),
            b"(name:\"Crate\",objects:[])",
        )
        .unwrap();
        let texture_dir = root.join("assets/textures");
        std::fs::create_dir_all(&texture_dir).unwrap();
        std::fs::write(texture_dir.join("unused.png"), b"png").unwrap();
        let out = temp_root("cook-prefab-out");
        let report = cook(&root, &scene_path, &out).unwrap();
        let paths: Vec<&str> = report.files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"prefabs/crate.prefab"), "{paths:?}");
        assert!(paths.contains(&"assets/textures/unused.png"), "{paths:?}");
        assert!(out.join("prefabs/crate.prefab").is_file());
        assert!(out.join("assets/textures/unused.png").is_file());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn cooked_scene_is_compact_binary() {
        let root = temp_root("cook-bin");
        let mut scene = Scene::new("bin");
        for i in 0..200 {
            let id = scene.create_object(format!("Cube{i}"), None);
            scene
                .object_mut(id)
                .unwrap()
                .add_component(Component::MeshRenderer(MeshRenderer::default()));
        }
        let scene_path = root.join("bin.ember");
        scene.save(&scene_path).unwrap();
        let text_bytes = std::fs::metadata(&scene_path).unwrap().len() as usize;
        let out = temp_root("cook-bin-out");
        let report = cook(&root, &scene_path, &out).unwrap();
        let cooked = out.join(&report.scene);
        let bytes = std::fs::read(&cooked).unwrap();
        assert!(fabr_scene::binary::is_binary(&bytes));
        assert!(
            bytes.len() < text_bytes,
            "cooked {} vs source {text_bytes}",
            bytes.len()
        );
        let back = Scene::load(&cooked).unwrap();
        assert_eq!(back, scene);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&out);
    }
    #[test]
    fn cooks_dynamic_scene_and_prefab_dependencies_and_runtimes() {
        let root = temp_root("cook-dyn");
        let out = temp_root("cook-dyn-out");
        std::fs::create_dir_all(root.join("scenes")).unwrap();
        let mut entry = Scene::new("entry");
        entry.create_object("Root", None);
        entry.save(&root.join("scenes/entry.ember")).unwrap();

        let mut level2 = Scene::new("level2");
        let thing = level2.create_object("Thing", None);
        {
            let obj = level2.object_mut(thing).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Asset("models/ball.glb".into()),
                material: Material {
                    texture: Some("textures/skin.png".into()),
                    ..Material::default()
                },
            }));
            obj.add_component(Component::Script(ScriptComponent {
                script: "scripts/level2.lua".into(),
            }));
        }
        level2.save(&root.join("scenes/level2.ember")).unwrap();

        let mut prefab_scene = Scene::new("p");
        let pr = prefab_scene.create_object("Crate", None);
        {
            let obj = prefab_scene.object_mut(pr).unwrap();
            obj.add_component(Component::AudioSource(AudioSource {
                clip: Some("sounds/sfx.wav".into()),
                ..AudioSource::default()
            }));
            obj.add_component(Component::Script(ScriptComponent {
                script: "scripts/prefab.cs".into(),
            }));
        }
        let prefab = Prefab::from_scene(&prefab_scene, pr).unwrap();
        prefab.save(&root.join("prefabs/crate.prefab")).unwrap();

        for rel in [
            "scripts/level2.lua",
            "scripts/prefab.cs",
            "models/ball.glb",
            "textures/skin.png",
            "sounds/sfx.wav",
        ] {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
        }

        let report = cook(&root, &root.join("scenes/entry.ember"), &out).unwrap();
        assert_eq!(
            report.runtimes,
            vec![Runtime::Lua, Runtime::Cs],
            "runtimes come from every packaged scene and prefab"
        );
        let paths: Vec<&str> = report.files.iter().map(|f| f.path.as_str()).collect();
        for expected in [
            "scripts/level2.lua",
            "scripts/prefab.cs",
            "models/ball.glb",
            "textures/skin.png",
            "sounds/sfx.wav",
        ] {
            assert!(paths.contains(&expected), "missing {expected}: {paths:?}");
            assert!(out.join(expected).is_file(), "cooked {expected}");
        }
        let manifest = PackageManifest::load(&out.join("game.fabr")).unwrap();
        assert_eq!(manifest.runtimes, vec!["lua".to_owned(), "cs".to_owned()]);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&out);
    }
    #[test]
    fn cook_rejects_scene_name_collision() {
        let root = temp_root("cook-collide");
        let out = temp_root("cook-collide-out");
        std::fs::create_dir_all(root.join("scenes")).unwrap();
        std::fs::create_dir_all(root.join("examples")).unwrap();
        let mut other = Scene::new("other");
        other.create_object("Other", None);
        other.save(&root.join("scenes/dup.ember")).unwrap();
        let mut entry = Scene::new("entry");
        entry.create_object("Entry", None);
        let entry_path = root.join("examples/dup.ember");
        entry.save(&entry_path).unwrap();
        let err = cook(&root, &entry_path, &out).unwrap_err();
        assert!(err.contains("collision"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[cfg(unix)]
    #[test]
    fn cook_skips_symlinks_in_trees() {
        let root = temp_root("cook-link");
        let outside = temp_root("cook-link-outside");
        let out = temp_root("cook-link-out");
        std::fs::create_dir_all(root.join("scenes")).unwrap();
        std::fs::create_dir_all(root.join("assets")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), b"secret").unwrap();
        let mut entry = Scene::new("entry");
        entry.create_object("Entry", None);
        let entry_path = root.join("scenes/entry.ember");
        entry.save(&entry_path).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("assets/linked_dir")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("assets/linked.txt"))
            .unwrap();
        std::fs::write(root.join("assets/real.txt"), b"ok").unwrap();
        let report = cook(&root, &entry_path, &out).unwrap();
        let paths: Vec<&str> = report.files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"assets/real.txt"), "{paths:?}");
        assert!(
            !paths.iter().any(|p| p.contains("linked")),
            "symlinks must not be followed: {paths:?}"
        );
        assert!(!out.join("assets/linked_dir/secret.txt").exists());
        assert!(!out.join("assets/linked.txt").exists());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
        let _ = std::fs::remove_dir_all(&out);
    }
    #[test]
    fn cook_scans_nested_content_and_non_ember_entry() {
        let root = temp_root("cook-nested");
        let out = temp_root("cook-nested-out");
        std::fs::create_dir_all(root.join("scenes/levels")).unwrap();
        std::fs::create_dir_all(root.join("prefabs/enemies")).unwrap();
        // Entry scene with a non-.ember extension still contributes references and runtimes.
        let mut entry = Scene::new("entry");
        let e = entry.create_object("E", None);
        entry
            .object_mut(e)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: "scripts/entry.lua".into(),
            }));
        let entry_path = root.join("entry.ron");
        entry.save(&entry_path).unwrap();
        // Nested scene.
        let mut nested = Scene::new("nested");
        let n = nested.create_object("N", None);
        {
            let obj = nested.object_mut(n).unwrap();
            obj.add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Asset("models/ball.glb".into()),
                material: Material::default(),
            }));
            obj.add_component(Component::Script(ScriptComponent {
                script: "scripts/nested.lua".into(),
            }));
        }
        nested
            .save(&root.join("scenes/levels/level2.ember"))
            .unwrap();
        // Nested prefab.
        let mut ps = Scene::new("p");
        let pr = ps.create_object("Crate", None);
        ps.object_mut(pr)
            .unwrap()
            .add_component(Component::Script(ScriptComponent {
                script: "scripts/enemy.cs".into(),
            }));
        Prefab::from_scene(&ps, pr)
            .unwrap()
            .save(&root.join("prefabs/enemies/crate.prefab"))
            .unwrap();
        for rel in [
            "scripts/entry.lua",
            "scripts/nested.lua",
            "scripts/enemy.cs",
            "models/ball.glb",
        ] {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
        }
        let report = cook(&root, &entry_path, &out).unwrap();
        assert_eq!(report.runtimes, vec![Runtime::Lua, Runtime::Cs]);
        let paths: Vec<&str> = report.files.iter().map(|f| f.path.as_str()).collect();
        for expected in [
            "scripts/entry.lua",
            "scripts/nested.lua",
            "scripts/enemy.cs",
            "models/ball.glb",
        ] {
            assert!(paths.contains(&expected), "missing {expected}: {paths:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn cook_skips_output_directory_inside_source() {
        let root = temp_root("cook-nested-outdir");
        std::fs::create_dir_all(root.join("scenes")).unwrap();
        let mut scene = Scene::new("entry");
        scene.create_object("Entry", None);
        let entry_path = root.join("scenes/entry.ember");
        scene.save(&entry_path).unwrap();
        let out = root.join("scenes/export");
        let report = cook(&root, &entry_path, &out).unwrap();
        let paths: Vec<&str> = report.files.iter().map(|f| f.path.as_str()).collect();
        assert!(
            !paths.iter().any(|p| p.starts_with("scenes/export")),
            "output directory must not be copied into itself: {paths:?}"
        );
        assert!(out.join("scenes/entry.ember").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cook_scans_assets_documents_and_packaged_scripts() {
        let root = temp_root("cook-assets-docs");
        let out = temp_root("cook-assets-docs-out");
        std::fs::create_dir_all(root.join("assets/scripts")).unwrap();
        std::fs::create_dir_all(root.join("models")).unwrap();
        std::fs::create_dir_all(root.join("scenes")).unwrap();
        let mut entry = Scene::new("entry");
        entry.create_object("Entry", None);
        let entry_path = root.join("scenes/entry.ember");
        entry.save(&entry_path).unwrap();
        let mut ps = Scene::new("p");
        let pr = ps.create_object("Crate", None);
        ps.object_mut(pr)
            .unwrap()
            .add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Asset("models/crate.glb".into()),
                material: Material::default(),
            }));
        Prefab::from_scene(&ps, pr)
            .unwrap()
            .save(&root.join("assets/crate.prefab"))
            .unwrap();
        std::fs::write(root.join("models/crate.glb"), b"x").unwrap();
        std::fs::write(root.join("assets/scripts/dynamic.lua"), b"x").unwrap();
        let report = cook(&root, &entry_path, &out).unwrap();
        let paths: Vec<&str> = report.files.iter().map(|f| f.path.as_str()).collect();
        assert!(
            paths.contains(&"models/crate.glb"),
            "assets prefab references are cooked: {paths:?}"
        );
        assert!(paths.contains(&"assets/scripts/dynamic.lua"), "{paths:?}");
        assert!(
            report.runtimes.contains(&Runtime::Lua),
            "packaged lua scripts need the Lua runtime: {:?}",
            report.runtimes
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[cfg(unix)]
    #[test]
    fn cook_rejects_reference_symlink_escaping_project() {
        let root = temp_root("cook-ref-link");
        let outside = temp_root("cook-ref-link-outside");
        let out = temp_root("cook-ref-link-out");
        std::fs::create_dir_all(root.join("models")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.glb"), b"secret").unwrap();
        std::os::unix::fs::symlink(outside.join("secret.glb"), root.join("models/link.glb"))
            .unwrap();
        let mut scene = Scene::new("s");
        let obj = scene.create_object("Thing", None);
        scene
            .object_mut(obj)
            .unwrap()
            .add_component(Component::MeshRenderer(MeshRenderer {
                mesh: MeshSource::Asset("models/link.glb".into()),
                material: Material::default(),
            }));
        let scene_path = root.join("scene.ember");
        scene.save(&scene_path).unwrap();
        let err = cook(&root, &scene_path, &out).unwrap_err();
        assert!(err.contains("escapes the project"), "{err}");
        assert!(!out.join("models/link.glb").exists());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
        let _ = std::fs::remove_dir_all(&out);
    }
}
