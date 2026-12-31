//! Fabr editor: winit window, egui panels, scene editing and the Vulkan viewport.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use egui::{
    Align, Align2, Color32, FontId, Frame, Layout, RichText, Sense, Stroke, ViewportId, pos2, vec2,
};
use fabr_asset::{Material, MeshData, ShaderKind};
use fabr_math::Vec3;
use fabr_render::{
    DrawItem, FrameCapture, FrameRequest, MATERIAL_DEFAULT, MESH_CUBE, MESH_PLANE, MESH_QUAD,
    MESH_SPHERE, Renderer, VIEWPORT_TEXTURE_ID,
};
use fabr_scene::{
    Component, ComponentKind, Light, LightKind, MeshKind, MeshRenderer, MeshSource, ObjectId,
    Scene, SpriteRenderer, Transform, UndoStack,
};
use fabr_script::ScriptEngine;
use fabr_world::World;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};

const BG: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x0e);
const PANEL: Color32 = Color32::from_rgb(0x0f, 0x10, 0x13);
const BAR: Color32 = Color32::from_rgb(0x12, 0x13, 0x16);
const TEXT: Color32 = Color32::from_rgb(0xe4, 0xe1, 0xdc);
const MUTED: Color32 = Color32::from_rgb(0x8b, 0x89, 0x84);
const ACCENT: Color32 = Color32::from_rgb(0xe8, 0x74, 0x3b);
const BORDER: Color32 = Color32::from_rgb(0x22, 0x23, 0x28);
const ROW_SELECTED: Color32 = Color32::from_rgb(0x1e, 0x20, 0x25);

#[derive(Clone, Copy)]
enum NewObject {
    Empty,
    Cube,
    Sphere,
    Plane,
    Camera,
    Light,
}

enum Deferred {
    NewScene,
    Save,
    Undo,
    Redo,
    Create(NewObject),
    AddModel(String),
    AddPrefab(String),
    SavePrefab(ObjectId),
    DeleteSelected,
    DeleteComponent(ObjectId, ComponentKind),
    Play,
    TogglePause,
    Stop,
}

struct PlaySession {
    engine: ScriptEngine,
    paused: bool,
    _audio: Option<fabr_audio::AudioOutput>,
}

fn play_material_key(index: u32) -> u64 {
    2_000_000 + u64::from(index)
}

fn active_in_world(world: &World, handle: fabr_core::Handle<fabr_world::WorldObject>) -> bool {
    let mut cursor = Some(handle);
    let mut depth = 0;
    while let Some(h) = cursor {
        let Some(obj) = world.object(h) else {
            return false;
        };
        if !obj.active {
            return false;
        }
        cursor = obj.parent;
        depth += 1;
        if depth > 256 {
            return false;
        }
    }
    true
}

#[derive(Default)]
struct RenderCache {
    next_mesh_key: u64,
    next_texture_key: u64,
    model_keys: HashMap<String, Option<u64>>,
    texture_keys: HashMap<String, Option<u64>>,
    materials: HashMap<u64, (Material, Option<String>)>,
}

fn object_material_key(id: ObjectId) -> u64 {
    1_000_000 + id.0
}

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    start: Instant,
    last_frame: Instant,
    frame: u64,
    fps: f32,
    scene: Scene,
    scene_path: PathBuf,
    undo: UndoStack,
    selected: Option<ObjectId>,
    status: String,
    assets: RenderCache,
    play: Option<PlaySession>,
    shot_path: Option<PathBuf>,
    shot_frame: u64,
}

impl App {
    fn new() -> Self {
        let shot_path = std::env::var_os("FABR_EDITOR_SHOT").map(PathBuf::from);
        let shot_frame = std::env::var("FABR_EDITOR_SHOT_FRAME")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(30);

        let ctx = egui::Context::default();
        install_fonts(&ctx);
        ctx.set_visuals(visuals());
        ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = vec2(8.0, 6.0);
            style.spacing.button_padding = vec2(8.0, 4.0);
        });

        let default_path = PathBuf::from("scenes/main.ember");
        let scene_path = std::env::var_os("FABR_EDITOR_SCENE")
            .map(PathBuf::from)
            .unwrap_or(default_path);
        let (scene, status) = if scene_path.exists() {
            match Scene::load(&scene_path) {
                Ok(scene) => (scene, format!("Loaded {}", scene_path.display())),
                Err(err) => (Scene::editor_default(), err),
            }
        } else {
            (Scene::editor_default(), "New scene".to_owned())
        };

        let selected = scene
            .objects
            .iter()
            .find(|o| o.has(ComponentKind::MeshRenderer))
            .map(|o| o.id);
        let auto_play = std::env::var_os("FABR_EDITOR_PLAY").is_some();
        let play = if auto_play {
            Some(PlaySession {
                engine: ScriptEngine::new(&scene),
                paused: false,
                _audio: None,
            })
        } else {
            None
        };
        let now = Instant::now();
        Self {
            window: None,
            renderer: None,
            egui_ctx: ctx,
            egui_state: None,
            start: now,
            last_frame: now,
            frame: 0,
            fps: 0.0,
            scene,
            scene_path,
            undo: UndoStack::default(),
            selected,
            status,
            assets: RenderCache {
                next_mesh_key: 100,
                next_texture_key: 100_000,
                ..RenderCache::default()
            },
            play,
            shot_path,
            shot_frame,
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let (undo, redo, save, delete) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                cmd && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                cmd && (i.key_pressed(egui::Key::Y)
                    || (i.modifiers.shift && i.key_pressed(egui::Key::Z))),
                cmd && i.key_pressed(egui::Key::S),
                i.key_pressed(egui::Key::Delete) && !typing,
            )
        });
        if undo && self.undo.undo(&mut self.scene) {
            self.status = "Undo".to_owned();
        }
        if redo && self.undo.redo(&mut self.scene) {
            self.status = "Redo".to_owned();
        }
        if save {
            self.save_scene();
        }
        if delete && let Some(id) = self.selected {
            self.scene.remove_object(id);
            self.selected = None;
        }
    }

    fn save_scene(&mut self) {
        self.status = match self.scene.save(&self.scene_path) {
            Ok(()) => format!("Saved {}", self.scene_path.display()),
            Err(err) => err,
        };
    }

    fn apply_deferred(&mut self, deferred: Vec<Deferred>) {
        for action in deferred {
            match action {
                Deferred::NewScene => {
                    self.scene = Scene::new("main");
                    self.selected = None;
                    self.undo.clear();
                    self.status = "New scene".to_owned();
                }
                Deferred::Save => self.save_scene(),
                Deferred::Undo => {
                    if self.undo.undo(&mut self.scene) {
                        self.status = "Undo".to_owned();
                    }
                }
                Deferred::Redo => {
                    if self.undo.redo(&mut self.scene) {
                        self.status = "Redo".to_owned();
                    }
                }
                Deferred::Create(kind) => {
                    let id = self.create_object(kind);
                    self.selected = Some(id);
                }
                Deferred::AddModel(path) => {
                    let name = Path::new(&path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Model")
                        .to_owned();
                    let id = self.scene.create_object(name, None);
                    if let Some(obj) = self.scene.object_mut(id) {
                        obj.add_component(Component::MeshRenderer(MeshRenderer {
                            mesh: MeshSource::Asset(path),
                            material: Material::default(),
                        }));
                    }
                    self.selected = Some(id);
                }
                Deferred::AddPrefab(path) => match fabr_scene::Prefab::load(Path::new(&path)) {
                    Ok(prefab) => {
                        if let Some(root) = self.scene.instantiate(&prefab) {
                            self.selected = Some(root);
                            self.status = format!("Instantiated {path}");
                        }
                    }
                    Err(err) => self.status = err,
                },
                Deferred::SavePrefab(id) => {
                    let Some(obj) = self.scene.object(id) else {
                        return;
                    };
                    let file = format!(
                        "prefabs/{}.prefab",
                        obj.name.to_lowercase().replace(' ', "_")
                    );
                    self.status = match fabr_scene::Prefab::from_scene(&self.scene, id) {
                        Some(prefab) => match prefab.save(Path::new(&file)) {
                            Ok(()) => format!("Saved {file}"),
                            Err(err) => err,
                        },
                        None => "Cannot save prefab".to_owned(),
                    };
                }
                Deferred::DeleteSelected => {
                    if let Some(id) = self.selected.take() {
                        self.scene.remove_object(id);
                    }
                }
                Deferred::DeleteComponent(id, kind) => {
                    if let Some(obj) = self.scene.object_mut(id) {
                        obj.remove_component(kind);
                    }
                }
                Deferred::Play => self.start_play(),
                Deferred::TogglePause => {
                    if let Some(play) = &mut self.play {
                        play.paused = !play.paused;
                    }
                }
                Deferred::Stop => {
                    self.play = None;
                    self.status = "Stopped".to_owned();
                }
            }
        }
    }

    fn start_play(&mut self) {
        let engine = ScriptEngine::new(&self.scene);
        let errors = engine.errors();
        let audio = if self.shot_path.is_none() && std::env::var("FABR_AUDIO").as_deref() != Ok("0")
        {
            match fabr_audio::start_output(engine.audio()) {
                Ok(output) => Some(output),
                Err(err) => {
                    eprintln!("audio output unavailable: {err}");
                    None
                }
            }
        } else {
            None
        };
        let audio_note = audio
            .as_ref()
            .map(|o| format!(" — audio {} ({} Hz)", o.device_name, o.sample_rate))
            .unwrap_or_default();
        self.status = if errors.is_empty() {
            format!("Playing ({} scripts){audio_note}", engine.script_count())
        } else {
            format!("Playing with errors: {}", errors[0])
        };
        self.play = Some(PlaySession {
            engine,
            paused: false,
            _audio: audio,
        });
    }

    fn create_object(&mut self, kind: NewObject) -> ObjectId {
        let (name, mesh, extra) = match kind {
            NewObject::Empty => ("GameObject", None, None),
            NewObject::Cube => ("Cube", Some(MeshKind::Cube), None),
            NewObject::Sphere => ("Sphere", Some(MeshKind::Sphere), None),
            NewObject::Plane => ("Plane", Some(MeshKind::Plane), None),
            NewObject::Camera => ("Camera", None, Some(ComponentKind::Camera)),
            NewObject::Light => ("Light", None, Some(ComponentKind::Light)),
        };
        let id = self.scene.create_object(name, None);
        if let Some(obj) = self.scene.object_mut(id) {
            if let Some(mesh) = mesh {
                obj.add_component(Component::MeshRenderer(MeshRenderer {
                    mesh: MeshSource::Primitive(mesh),
                    ..MeshRenderer::default()
                }));
            }
            if let Some(kind) = extra {
                obj.add_component(Component::default_of(kind));
            }
        }
        id
    }

    fn load_model_asset(&mut self, renderer: &mut Renderer, path: &str) {
        let key = self.assets.next_mesh_key;
        match fabr_asset::load_model(Path::new(path)).and_then(|mesh: MeshData| {
            renderer
                .sync_mesh(key, &mesh)
                .map(|()| mesh.triangle_count())
        }) {
            Ok(tris) => {
                self.assets.next_mesh_key += 1;
                self.assets.model_keys.insert(path.to_owned(), Some(key));
                self.status = format!("Loaded {path} ({tris} tris)");
            }
            Err(err) => {
                self.assets.model_keys.insert(path.to_owned(), None);
                self.status = err;
            }
        }
    }

    fn load_texture_asset(&mut self, renderer: &mut Renderer, path: &str) {
        let key = self.assets.next_texture_key;
        match fabr_asset::load_png(Path::new(path)).and_then(|img| {
            renderer
                .sync_texture(key, img.width, img.height, &img.rgba)
                .map(|()| (img.width, img.height))
        }) {
            Ok((w, h)) => {
                self.assets.next_texture_key += 1;
                self.assets.texture_keys.insert(path.to_owned(), Some(key));
                self.status = format!("Loaded {path} ({w}x{h})");
            }
            Err(err) => {
                self.assets.texture_keys.insert(path.to_owned(), None);
                self.status = err;
            }
        }
    }

    /// Active renderable objects (material key, renderer, world matrix) from the play world
    /// when playing, otherwise from the scene document.
    fn frame_objects(&self) -> Vec<(u64, MeshRenderer, fabr_math::Mat4)> {
        let mut out = Vec::new();
        if let Some(play) = &self.play {
            play.engine.runtime().with_state(|state| {
                let world = &state.world;
                for (handle, _) in world.objects() {
                    if !active_in_world(world, handle) {
                        continue;
                    }
                    let Some(renderer) = world.get::<MeshRenderer>(handle) else {
                        continue;
                    };
                    out.push((
                        play_material_key(handle.index()),
                        renderer.clone(),
                        world.world_matrix(handle),
                    ));
                }
            });
        } else {
            for obj in &self.scene.objects {
                if !self.scene.active_in_hierarchy(obj.id) {
                    continue;
                }
                let Some(renderer) = obj.get::<MeshRenderer>() else {
                    continue;
                };
                out.push((
                    object_material_key(obj.id),
                    renderer.clone(),
                    self.scene.world_matrix(obj.id),
                ));
            }
        }
        out
    }

    fn light_params(&self) -> ([f32; 3], [f32; 3]) {
        let mut light_dir = Vec3::new(0.5, 1.0, 0.7).normalize();
        let mut light_color = Vec3::new(1.0, 0.97, 0.92);
        if let Some(play) = &self.play {
            play.engine.runtime().with_state(|state| {
                let world = &state.world;
                for (handle, obj) in world.objects() {
                    if !active_in_world(world, handle) {
                        continue;
                    }
                    if let Some(light) = world.get::<Light>(handle)
                        && light.kind == LightKind::Directional
                    {
                        if let Some(t) = world.get::<Transform>(handle) {
                            light_dir = t.forward();
                        }
                        light_color = Vec3::from_array(light.color) * light.intensity;
                        let _ = obj;
                        break;
                    }
                }
            });
        } else {
            for obj in &self.scene.objects {
                if !self.scene.active_in_hierarchy(obj.id) {
                    continue;
                }
                if let Some(light) = obj.get::<Light>()
                    && light.kind == LightKind::Directional
                {
                    light_dir = obj.transform().forward();
                    light_color = Vec3::from_array(light.color) * light.intensity;
                    break;
                }
            }
        }
        (light_dir.to_array(), light_color.to_array())
    }

    fn frame_sprites(&self) -> Vec<(u64, SpriteRenderer, fabr_math::Mat4)> {
        let mut out = Vec::new();
        let scale_of =
            |s: &SpriteRenderer| fabr_math::Mat4::from_scale(Vec3::new(s.size.x, s.size.y, 1.0));
        if let Some(play) = &self.play {
            play.engine.runtime().with_state(|state| {
                let world = &state.world;
                for (handle, _) in world.objects() {
                    if !active_in_world(world, handle) {
                        continue;
                    }
                    let Some(sprite) = world.get::<SpriteRenderer>(handle) else {
                        continue;
                    };
                    out.push((
                        3_000_000 + u64::from(handle.index()),
                        sprite.clone(),
                        world.world_matrix(handle) * scale_of(sprite),
                    ));
                }
            });
        } else {
            for obj in &self.scene.objects {
                if !self.scene.active_in_hierarchy(obj.id) {
                    continue;
                }
                let Some(sprite) = obj.get::<SpriteRenderer>() else {
                    continue;
                };
                out.push((
                    3_000_000 + obj.id.0,
                    sprite.clone(),
                    self.scene.world_matrix(obj.id) * scale_of(sprite),
                ));
            }
        }
        out
    }

    fn sync_render_assets(&mut self, renderer: &mut Renderer) {
        let objects = self.frame_objects();
        let mut models = Vec::new();
        let mut materials = Vec::new();
        for (key, renderer_component, _) in &objects {
            if let MeshSource::Asset(path) = &renderer_component.mesh
                && !self.assets.model_keys.contains_key(path)
            {
                models.push(path.clone());
            }
            materials.push((*key, renderer_component.material.clone()));
        }
        for path in models {
            self.load_model_asset(renderer, &path);
        }
        for (key, material) in materials {
            let texture_path = material.texture.clone().filter(|p| !p.is_empty());
            if let Some(path) = &texture_path
                && !self.assets.texture_keys.contains_key(path)
            {
                self.load_texture_asset(renderer, path);
            }
            let texture_key = texture_path
                .as_ref()
                .and_then(|p| self.assets.texture_keys.get(p).copied().flatten());
            let state = (material.clone(), texture_path);
            if self.assets.materials.get(&key) != Some(&state) {
                match renderer.sync_material(key, &material, texture_key) {
                    Ok(()) => {
                        self.assets.materials.insert(key, state);
                    }
                    Err(err) => self.status = err,
                }
            }
        }
        for (key, sprite, _) in self.frame_sprites() {
            let texture_path = if sprite.texture.trim().is_empty() {
                None
            } else {
                Some(sprite.texture.clone())
            };
            if let Some(path) = &texture_path
                && !self.assets.texture_keys.contains_key(path)
            {
                self.load_texture_asset(renderer, path);
            }
            let texture_key = texture_path
                .as_ref()
                .and_then(|p| self.assets.texture_keys.get(p).copied().flatten());
            let material = Material {
                shader: ShaderKind::Sprite,
                base_color: sprite.color,
                metallic: 0.0,
                roughness: 1.0,
                texture: texture_path.clone(),
            };
            let state = (material.clone(), texture_path);
            if self.assets.materials.get(&key) != Some(&state) {
                match renderer.sync_material(key, &material, texture_key) {
                    Ok(()) => {
                        self.assets.materials.insert(key, state);
                    }
                    Err(err) => self.status = err,
                }
            }
        }
    }

    fn collect_draws(&self) -> (Vec<DrawItem>, [f32; 3], [f32; 3]) {
        let mut draws = Vec::new();
        for (key, renderer_component, model) in self.frame_objects() {
            let mesh = match &renderer_component.mesh {
                MeshSource::Primitive(MeshKind::Cube) => MESH_CUBE,
                MeshSource::Primitive(MeshKind::Sphere) => MESH_SPHERE,
                MeshSource::Primitive(MeshKind::Plane) => MESH_PLANE,
                MeshSource::Asset(path) => match self.assets.model_keys.get(path) {
                    Some(Some(key)) => *key,
                    _ => continue,
                },
            };
            let material = if self.assets.materials.contains_key(&key) {
                key
            } else {
                MATERIAL_DEFAULT
            };
            draws.push(DrawItem {
                mesh,
                material,
                model,
            });
        }
        for (key, _, model) in self.frame_sprites() {
            let material = if self.assets.materials.contains_key(&key) {
                key
            } else {
                MATERIAL_DEFAULT
            };
            draws.push(DrawItem {
                mesh: MESH_QUAD,
                material,
                model,
            });
        }
        let (light_dir, light_color) = self.light_params();
        (draws, light_dir, light_color)
    }

    fn prefab_files(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir("prefabs") {
            let mut paths: Vec<PathBuf> =
                entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
            paths.sort();
            for path in paths {
                if path.extension().and_then(|e| e.to_str()) == Some("prefab")
                    && let Some(text) = path.to_str()
                {
                    out.push(text.to_owned());
                }
            }
        }
        out
    }

    fn asset_files(&self) -> Vec<String> {
        fn walk(dir: &Path, depth: usize, out: &mut Vec<String>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            let mut paths: Vec<PathBuf> =
                entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
            paths.sort();
            for path in paths {
                if path.is_dir() && depth < 4 {
                    walk(&path, depth + 1, out);
                } else if let Some(ext) = path.extension().and_then(|e| e.to_str())
                    && matches!(ext, "glb" | "gltf" | "png")
                    && let Some(text) = path.to_str()
                {
                    out.push(text.to_owned());
                }
            }
        }
        let mut out = Vec::new();
        walk(Path::new("assets"), 0, &mut out);
        out
    }

    fn hierarchy_rows(&self) -> Vec<(ObjectId, String, usize, bool)> {
        let mut rows = Vec::new();
        let mut stack: Vec<(ObjectId, usize)> = self
            .scene
            .children(None)
            .into_iter()
            .rev()
            .map(|id| (id, 0))
            .collect();
        while let Some((id, depth)) = stack.pop() {
            let Some(obj) = self.scene.object(id) else {
                continue;
            };
            rows.push((id, obj.name.clone(), depth, obj.active));
            for child in self.scene.children(Some(id)).into_iter().rev() {
                stack.push((child, depth + 1));
            }
        }
        rows
    }

    fn editor_ui(&mut self, ui: &mut egui::Ui) -> Option<(u32, u32)> {
        let ppp = ui.ctx().pixels_per_point();
        let mut viewport_px = None;
        let mut deferred: Vec<Deferred> = Vec::new();

        self.handle_shortcuts(ui.ctx());
        let before = self.scene.clone();
        if let Some(id) = self.selected
            && !self.scene.contains(id)
        {
            self.selected = None;
        }

        egui::Panel::top("menu_bar")
            .exact_size(32.0)
            .frame(Frame::new().fill(BAR))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("Fabr").strong().color(ACCENT));
                    ui.add_space(6.0);
                    ui.menu_button(RichText::new("File").color(TEXT), |ui| {
                        if ui.button("New Scene").clicked() {
                            deferred.push(Deferred::NewScene);
                            ui.close();
                        }
                        if ui.button("Save Scene    Ctrl+S").clicked() {
                            deferred.push(Deferred::Save);
                            ui.close();
                        }
                    });
                    ui.menu_button(RichText::new("Edit").color(TEXT), |ui| {
                        if ui
                            .add_enabled(self.undo.can_undo(), egui::Button::new("Undo    Ctrl+Z"))
                            .clicked()
                        {
                            deferred.push(Deferred::Undo);
                            ui.close();
                        }
                        if ui
                            .add_enabled(self.undo.can_redo(), egui::Button::new("Redo    Ctrl+Y"))
                            .clicked()
                        {
                            deferred.push(Deferred::Redo);
                            ui.close();
                        }
                    });
                    ui.label(RichText::new(self.scene.name.as_str()).color(MUTED).small());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.0} fps", self.fps))
                                .color(MUTED)
                                .small(),
                        );
                        if self.play.is_some() {
                            if ui.button(RichText::new("Stop").color(TEXT)).clicked() {
                                deferred.push(Deferred::Stop);
                            }
                            let pause_label = if self.play.as_ref().is_some_and(|p| p.paused) {
                                "Resume"
                            } else {
                                "Pause"
                            };
                            if ui.button(RichText::new(pause_label).color(TEXT)).clicked() {
                                deferred.push(Deferred::TogglePause);
                            }
                            ui.label(RichText::new("Playing").color(ACCENT).strong());
                        } else if ui.button(RichText::new("Play").color(TEXT)).clicked() {
                            deferred.push(Deferred::Play);
                        }
                    });
                });
            });

        egui::Panel::left("hierarchy")
            .resizable(true)
            .default_size(210.0)
            .size_range(160.0..=360.0)
            .frame(Frame::new().fill(PANEL).inner_margin(10.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Hierarchy").strong().color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button(RichText::new("+").color(ACCENT), |ui| {
                            if ui.button("Create Empty").clicked() {
                                deferred.push(Deferred::Create(NewObject::Empty));
                                ui.close();
                            }
                            ui.separator();
                            for (label, kind) in [
                                ("Cube", NewObject::Cube),
                                ("Sphere", NewObject::Sphere),
                                ("Plane", NewObject::Plane),
                            ] {
                                if ui.button(label).clicked() {
                                    deferred.push(Deferred::Create(kind));
                                    ui.close();
                                }
                            }
                            ui.separator();
                            for (label, kind) in [
                                ("Camera", NewObject::Camera),
                                ("Directional Light", NewObject::Light),
                            ] {
                                if ui.button(label).clicked() {
                                    deferred.push(Deferred::Create(kind));
                                    ui.close();
                                }
                            }
                        });
                    });
                });
                ui.separator();
                for (id, name, depth, active) in self.hierarchy_rows() {
                    ui.horizontal(|ui| {
                        ui.add_space(depth as f32 * 14.0);
                        let selected = self.selected == Some(id);
                        let color = if active { TEXT } else { MUTED };
                        let text = RichText::new(name).color(color);
                        let button = egui::Button::new(text).frame(false).fill(if selected {
                            ROW_SELECTED
                        } else {
                            Color32::TRANSPARENT
                        });
                        if ui.add(button).clicked() {
                            self.selected = Some(id);
                        }
                    });
                }
            });

        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(280.0)
            .size_range(220.0..=420.0)
            .frame(Frame::new().fill(PANEL).inner_margin(10.0))
            .show(ui, |ui| {
                ui.label(RichText::new("Inspector").strong().color(TEXT));
                ui.separator();
                let Some(id) = self.selected else {
                    ui.label(RichText::new("No object selected.").color(MUTED));
                    return;
                };
                let Some(obj) = self.scene.object_mut(id) else {
                    return;
                };
                ui.horizontal(|ui| {
                    ui.checkbox(&mut obj.active, "");
                    ui.add(
                        egui::TextEdit::singleline(&mut obj.name)
                            .font(FontId::proportional(14.0))
                            .desired_width(f32::INFINITY),
                    );
                });
                ui.add_space(4.0);
                for (index, component) in obj.components.iter_mut().enumerate() {
                    let kind = component.kind();
                    let header = RichText::new(kind.label()).color(TEXT);
                    egui::CollapsingHeader::new(header)
                        .id_salt(("component", id, index))
                        .default_open(true)
                        .show(ui, |ui| header_ui(ui, component, id, &mut deferred));
                }
                ui.add_space(6.0);
                ui.separator();
                ui.menu_button("Add Component", |ui| {
                    for kind in ComponentKind::ADDABLE {
                        if ui.button(kind.label()).clicked() {
                            let component = Component::default_of(kind);
                            obj.add_component(component);
                            ui.close();
                        }
                    }
                });
                if ui
                    .button(RichText::new("Delete GameObject").color(ACCENT))
                    .clicked()
                {
                    deferred.push(Deferred::DeleteSelected);
                }
                if ui
                    .button(RichText::new("Save as Prefab").color(TEXT))
                    .clicked()
                {
                    deferred.push(Deferred::SavePrefab(id));
                }
            });

        egui::Panel::bottom("project")
            .resizable(true)
            .default_size(84.0)
            .size_range(60.0..=220.0)
            .frame(Frame::new().fill(PANEL).inner_margin(10.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let _ = ui.selectable_label(true, RichText::new("Project").color(TEXT));
                    let _ = ui.selectable_label(false, RichText::new("Console").color(MUTED));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for path in self.asset_files() {
                        let name = Path::new(&path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&path);
                        let is_model = path.ends_with(".glb") || path.ends_with(".gltf");
                        if is_model {
                            if ui
                                .small_button(RichText::new(format!("+ {name}")).color(TEXT))
                                .on_hover_text(&path)
                                .clicked()
                            {
                                deferred.push(Deferred::AddModel(path.clone()));
                            }
                        } else {
                            ui.label(RichText::new(name).color(MUTED).small())
                                .on_hover_text(&path);
                        }
                    }
                    for path in self.prefab_files() {
                        let name = Path::new(&path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&path);
                        if ui
                            .small_button(RichText::new(format!("+ {name}")).color(TEXT))
                            .on_hover_text(&path)
                            .clicked()
                        {
                            deferred.push(Deferred::AddPrefab(path.clone()));
                        }
                    }
                });
                ui.label(
                    RichText::new(self.scene_path.display().to_string())
                        .color(MUTED)
                        .small(),
                );
                ui.label(RichText::new(self.status.as_str()).color(MUTED).small());
                if let Some(play) = &self.play {
                    let logs = play.engine.logs();
                    for line in logs.iter().rev().take(2).rev() {
                        ui.label(RichText::new(format!("[log] {line}")).color(ACCENT).small());
                    }
                }
            });

        egui::CentralPanel::default_margins()
            .frame(Frame::new().fill(BG).inner_margin(0.0))
            .show(ui, |ui| {
                let rect = ui.available_rect_before_wrap();
                let _ = ui.allocate_rect(rect, Sense::hover());
                let painter = ui.painter().with_clip_rect(rect);
                painter.image(
                    VIEWPORT_TEXTURE_ID,
                    rect,
                    egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                painter.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(1.0, BORDER),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    rect.left_top() + vec2(12.0, 10.0),
                    Align2::LEFT_TOP,
                    "Scene",
                    FontId::proportional(13.0),
                    TEXT,
                );
                painter.text(
                    rect.right_top() + vec2(-12.0, 10.0),
                    Align2::RIGHT_TOP,
                    "Perspective",
                    FontId::proportional(12.0),
                    MUTED,
                );
                viewport_px = Some((
                    (rect.width() * ppp).round().max(16.0) as u32,
                    (rect.height() * ppp).round().max(16.0) as u32,
                ));
            });

        self.apply_deferred(deferred);
        self.undo.push(before, &self.scene);
        viewport_px
    }

    fn draw_frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(mut egui_state) = self.egui_state.take() else {
            return;
        };
        let ctx = self.egui_ctx.clone();

        let raw_input = egui_state.take_egui_input(&window);
        let mut viewport_px = None;
        let mut full_output = ctx.run_ui(raw_input, |ui| {
            viewport_px = self.editor_ui(ui);
        });
        egui_state.handle_platform_output(&window, full_output.platform_output);
        self.egui_state = Some(egui_state);

        let ppp = full_output.pixels_per_point;
        let primitives = ctx.tessellate(full_output.shapes, ppp);

        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        if dt > 0.0 {
            let inst = 1.0 / dt;
            self.fps = if self.fps == 0.0 {
                inst
            } else {
                self.fps * 0.9 + inst * 0.1
            };
        }

        let capture = self.shot_path.is_some() && self.frame + 1 >= self.shot_frame;
        if let Some(play) = &mut self.play
            && !play.paused
        {
            let step = if self.shot_path.is_some() {
                1.0 / 60.0
            } else {
                dt.min(0.05)
            };
            play.engine.update(step);
        }
        let Some(mut renderer) = self.renderer.take() else {
            return;
        };
        self.sync_render_assets(&mut renderer);
        let (draws, light_dir, light_color) = self.collect_draws();
        let result = renderer.render(FrameRequest {
            primitives: &primitives,
            textures_delta: &full_output.textures_delta,
            pixels_per_point: ppp,
            viewport_pixels: viewport_px,
            draws: &draws,
            draws_revision: None,
            light_dir,
            light_color,
            ambient: [0.16, 0.17, 0.20],
            camera: None,
            capture,
        });
        full_output.textures_delta.clear();
        self.renderer = Some(renderer);

        self.frame += 1;

        match result {
            Ok(Some(cap)) => {
                if let Some(path) = &self.shot_path {
                    if let Err(err) = write_png(path, &cap) {
                        eprintln!("screenshot failed: {err}");
                    } else {
                        println!("screenshot saved to {}", path.display());
                    }
                }
                event_loop.exit();
                return;
            }
            Ok(None) => {}
            Err(err) => {
                eprintln!("render error: {err}");
                event_loop.exit();
                return;
            }
        }

        window.request_redraw();
    }
}

fn header_ui(
    ui: &mut egui::Ui,
    component: &mut Component,
    id: ObjectId,
    deferred: &mut Vec<Deferred>,
) {
    match component {
        Component::Transform(t) => transform_ui(ui, t),
        Component::MeshRenderer(m) => mesh_renderer_ui(ui, m, id, deferred),
        Component::Rigidbody(rb) => {
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut rb.use_gravity,
                    RichText::new("Use Gravity").color(TEXT),
                );
                ui.checkbox(
                    &mut rb.is_kinematic,
                    RichText::new("Is Kinematic").color(TEXT),
                );
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Mass").color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut rb.mass)
                        .speed(0.05)
                        .range(0.01..=1000.0),
                );
                ui.label(RichText::new("Velocity").color(MUTED));
                egui::Grid::new(("rb_vel", id))
                    .num_columns(3)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{:.2}", rb.velocity.x))
                                .color(TEXT)
                                .small(),
                        );
                        ui.label(
                            RichText::new(format!("{:.2}", rb.velocity.y))
                                .color(TEXT)
                                .small(),
                        );
                        ui.label(
                            RichText::new(format!("{:.2}", rb.velocity.z))
                                .color(TEXT)
                                .small(),
                        );
                    });
            });
            if ui
                .button(RichText::new("Remove").color(MUTED).small())
                .clicked()
            {
                deferred.push(Deferred::DeleteComponent(id, ComponentKind::Rigidbody));
            }
        }
        Component::BoxCollider(c) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Size").color(MUTED));
                vec3_fields(ui, &mut c.size);
            });
            ui.checkbox(&mut c.is_trigger, RichText::new("Is Trigger").color(TEXT));
            if ui
                .button(RichText::new("Remove").color(MUTED).small())
                .clicked()
            {
                deferred.push(Deferred::DeleteComponent(id, ComponentKind::BoxCollider));
            }
        }
        Component::SphereCollider(c) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Radius").color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut c.radius)
                        .speed(0.02)
                        .range(0.01..=100.0),
                );
            });
            ui.checkbox(&mut c.is_trigger, RichText::new("Is Trigger").color(TEXT));
            if ui
                .button(RichText::new("Remove").color(MUTED).small())
                .clicked()
            {
                deferred.push(Deferred::DeleteComponent(id, ComponentKind::SphereCollider));
            }
        }
        Component::AudioSource(a) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Clip").color(MUTED));
                let mut text = a.clip.clone().unwrap_or_default();
                let response = ui.add(
                    egui::TextEdit::singleline(&mut text)
                        .hint_text("assets/audio/tone.wav")
                        .desired_width(f32::INFINITY),
                );
                if response.changed() {
                    a.clip = if text.trim().is_empty() {
                        None
                    } else {
                        Some(text)
                    };
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Volume").color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut a.volume)
                        .speed(0.02)
                        .range(0.0..=2.0),
                );
                ui.checkbox(&mut a.looping, RichText::new("Loop").color(TEXT));
                ui.checkbox(
                    &mut a.play_on_awake,
                    RichText::new("Play On Awake").color(TEXT),
                );
            });
            if ui
                .button(RichText::new("Remove").color(MUTED).small())
                .clicked()
            {
                deferred.push(Deferred::DeleteComponent(id, ComponentKind::AudioSource));
            }
        }
        Component::SpriteRenderer(s) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Texture").color(MUTED));
                let response = ui.add(
                    egui::TextEdit::singleline(&mut s.texture)
                        .hint_text("assets/textures/checker.png")
                        .desired_width(f32::INFINITY),
                );
                let _ = response;
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Color").color(MUTED));
                ui.color_edit_button_rgba_unmultiplied(&mut s.color);
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Size").color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut s.size.x)
                        .speed(0.02)
                        .range(0.01..=100.0),
                );
                ui.add(
                    egui::DragValue::new(&mut s.size.y)
                        .speed(0.02)
                        .range(0.01..=100.0),
                );
            });
            if ui
                .button(RichText::new("Remove").color(MUTED).small())
                .clicked()
            {
                deferred.push(Deferred::DeleteComponent(id, ComponentKind::SpriteRenderer));
            }
        }
        Component::AudioListener(_) => {
            ui.label(RichText::new("Listens to the scene mix.").color(MUTED));
            if ui
                .button(RichText::new("Remove").color(MUTED).small())
                .clicked()
            {
                deferred.push(Deferred::DeleteComponent(id, ComponentKind::AudioListener));
            }
        }
        Component::Script(script) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Script").color(MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut script.script)
                        .hint_text("assets/scripts/spin.lua")
                        .desired_width(f32::INFINITY),
                );
            });
            if ui
                .button(RichText::new("Remove").color(MUTED).small())
                .clicked()
            {
                deferred.push(Deferred::DeleteComponent(id, ComponentKind::Script));
            }
        }
        Component::Camera(c) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Field of View").color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut c.field_of_view)
                        .speed(0.5)
                        .range(1.0..=170.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Near").color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut c.near_clip)
                        .speed(0.01)
                        .range(0.01..=10.0),
                );
                ui.label(RichText::new("Far").color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut c.far_clip)
                        .speed(1.0)
                        .range(10.0..=10000.0),
                );
            });
            if ui
                .button(RichText::new("Remove").color(MUTED).small())
                .clicked()
            {
                deferred.push(Deferred::DeleteComponent(id, ComponentKind::Camera));
            }
        }
        Component::Light(l) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Type").color(MUTED));
                egui::ComboBox::from_id_salt(("light_kind", id))
                    .selected_text(l.kind.label())
                    .show_ui(ui, |ui| {
                        for kind in LightKind::ALL {
                            ui.selectable_value(&mut l.kind, kind, kind.label());
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Color").color(MUTED));
                ui.color_edit_button_rgb(&mut l.color);
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Intensity").color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut l.intensity)
                        .speed(0.02)
                        .range(0.0..=10.0),
                );
            });
            if ui
                .button(RichText::new("Remove").color(MUTED).small())
                .clicked()
            {
                deferred.push(Deferred::DeleteComponent(id, ComponentKind::Light));
            }
        }
    }
}

fn mesh_renderer_ui(
    ui: &mut egui::Ui,
    m: &mut MeshRenderer,
    id: ObjectId,
    deferred: &mut Vec<Deferred>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Mesh").color(MUTED));
        match &mut m.mesh {
            MeshSource::Primitive(kind) => {
                egui::ComboBox::from_id_salt(("mesh", id))
                    .selected_text(kind.label())
                    .show_ui(ui, |ui| {
                        for option in MeshKind::ALL {
                            ui.selectable_value(kind, option, option.label());
                        }
                    });
            }
            MeshSource::Asset(path) => {
                ui.label(RichText::new(path.as_str()).color(TEXT).small());
                if ui.small_button("Use Primitive").clicked() {
                    m.mesh = MeshSource::Primitive(MeshKind::Cube);
                }
            }
        }
    });
    ui.separator();
    let mat = &mut m.material;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Shader").color(MUTED));
        egui::ComboBox::from_id_salt(("shader", id))
            .selected_text(mat.shader.label())
            .show_ui(ui, |ui| {
                for shader in ShaderKind::ALL {
                    ui.selectable_value(&mut mat.shader, shader, shader.label());
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Base Color").color(MUTED));
        ui.color_edit_button_rgba_unmultiplied(&mut mat.base_color);
    });
    if mat.shader == ShaderKind::Pbr {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Metallic").color(MUTED));
            ui.add(
                egui::DragValue::new(&mut mat.metallic)
                    .speed(0.01)
                    .range(0.0..=1.0),
            );
            ui.label(RichText::new("Roughness").color(MUTED));
            ui.add(
                egui::DragValue::new(&mut mat.roughness)
                    .speed(0.01)
                    .range(0.0..=1.0),
            );
        });
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Texture").color(MUTED));
        let mut text = mat.texture.clone().unwrap_or_default();
        let response = ui.add(
            egui::TextEdit::singleline(&mut text)
                .hint_text("assets/textures/checker.png")
                .desired_width(f32::INFINITY),
        );
        if response.changed() {
            mat.texture = if text.trim().is_empty() {
                None
            } else {
                Some(text)
            };
        }
    });
    if ui
        .button(RichText::new("Remove").color(MUTED).small())
        .clicked()
    {
        deferred.push(Deferred::DeleteComponent(id, ComponentKind::MeshRenderer));
    }
}

fn transform_ui(ui: &mut egui::Ui, t: &mut Transform) {
    egui::Grid::new("transform_fields")
        .num_columns(4)
        .spacing([6.0, 5.0])
        .show(ui, |ui| {
            ui.label(RichText::new("Position").color(MUTED));
            vec3_fields(ui, &mut t.position);
            ui.end_row();
            ui.label(RichText::new("Rotation").color(MUTED));
            let mut euler = t.euler_degrees();
            if vec3_fields(ui, &mut euler) {
                t.set_euler_degrees(euler);
            }
            ui.end_row();
            ui.label(RichText::new("Scale").color(MUTED));
            vec3_fields(ui, &mut t.scale);
            ui.end_row();
        });
}

fn vec3_fields(ui: &mut egui::Ui, v: &mut Vec3) -> bool {
    let mut changed = false;
    for value in [&mut v.x, &mut v.y, &mut v.z] {
        changed |= ui
            .add(egui::DragValue::new(value).speed(0.02).max_decimals(2))
            .changed();
    }
    changed
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title("Fabr")
            .with_inner_size(LogicalSize::new(1440.0, 900.0))
            .with_min_inner_size(LogicalSize::new(640.0, 400.0));
        let window = event_loop.create_window(attrs).expect("create window");
        let window = Arc::new(window);
        let size = window.inner_size();
        let renderer = Renderer::new(&*window, size.width, size.height).expect("create renderer");
        println!(
            "Fabr editor: {} — {}x{}",
            renderer.device_name(),
            size.width,
            size.height
        );
        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            ViewportId::ROOT,
            &*window,
            Some(window.scale_factor() as f32),
            None,
            Some(2048),
        );
        self.egui_state = Some(egui_state);
        self.renderer = Some(renderer);
        self.window = Some(window);
        self.start = Instant::now();
        self.last_frame = self.start;
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if let (Some(window), Some(egui_state)) = (&self.window, &mut self.egui_state) {
            let _ = egui_state.on_window_event(window, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => self.draw_frame(event_loop),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "inter".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "inter".to_owned());
    }
    ctx.set_fonts(fonts);
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = BAR;
    v.extreme_bg_color = Color32::from_rgb(0x08, 0x09, 0x0b);
    v.faint_bg_color = Color32::from_rgb(0x15, 0x16, 0x1a);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x1a, 0x1c, 0x20);
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x24, 0x26, 0x2c);
    v.widgets.active.bg_fill = Color32::from_rgb(0x2c, 0x2f, 0x36);
    v
}

fn write_png(path: &std::path::Path, capture: &FrameCapture) -> Result<(), String> {
    let file =
        std::fs::File::create(path).map_err(|e| format!("create {}: {e}", path.display()))?;
    let writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, capture.width, capture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("png header: {e}"))?;
    writer
        .write_image_data(&capture.rgba)
        .map_err(|e| format!("png data: {e}"))?;
    Ok(())
}

fn main() {
    let event_loop = EventLoop::new().expect("create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    event_loop.run_app(&mut app).expect("run event loop");
}
