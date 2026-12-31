//! Fabr player: ships a cooked game package (scene + assets + scripts) on the raw Vulkan
//! renderer, with only the script runtimes the package needs compiled in.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use egui::{Color32, ViewportId, pos2};
use fabr_asset::Material;
use fabr_math::{Mat4, Vec3};
use fabr_render::{
    CameraView, DrawItem, FrameCapture, FrameRequest, MATERIAL_DEFAULT, MESH_CUBE, MESH_PLANE,
    MESH_SPHERE, Renderer, VIEWPORT_TEXTURE_ID,
};
use fabr_scene::{Camera, Light, LightKind, MeshKind, MeshRenderer, MeshSource, Scene};
use fabr_script::ScriptEngine;
use fabr_world::World;
use serde::Deserialize;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};

#[derive(Deserialize)]
struct PackageManifest {
    name: String,
    scene: String,
    #[allow(dead_code)]
    files: Vec<String>,
    #[allow(dead_code)]
    runtimes: Vec<String>,
}

#[derive(Default)]
struct AssetCache {
    next_mesh_key: u64,
    next_texture_key: u64,
    next_material_key: u64,
    model_keys: HashMap<String, Option<u64>>,
    texture_keys: HashMap<String, Option<u64>>,
    materials: HashMap<(Material, Option<String>), u64>,
}

struct Player {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    engine: ScriptEngine,
    assets: AssetCache,
    _audio: Option<fabr_audio::AudioOutput>,
    last_frame: Instant,
    frame: u64,
    shot_path: Option<PathBuf>,
    shot_frame: u64,
    max_frames: Option<u64>,
    seen_errors: usize,
    start: Instant,
    startup_ms: Option<f64>,
    bench_frames: Option<u64>,
    bench_times: Vec<f64>,
    bench_phases: [f64; 3],
    bench_engine_ms: f64,
    present_mode: String,
    bench_warmup: u64,
}

fn find_package_root() -> Result<PathBuf, String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--package"
            && let Some(dir) = args.next()
        {
            return Ok(PathBuf::from(dir));
        }
    }
    if let Some(dir) = std::env::var_os("FABR_PACKAGE") {
        return Ok(PathBuf::from(dir));
    }
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    exe.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "executable has no directory".to_owned())
}

impl Player {
    fn load(start: Instant) -> Result<Self, String> {
        let root = find_package_root()?;
        std::env::set_current_dir(&root).map_err(|e| format!("cd {}: {e}", root.display()))?;
        let manifest_text = std::fs::read_to_string("game.fabr")
            .map_err(|e| format!("read game.fabr in {}: {e}", root.display()))?;
        let manifest: PackageManifest =
            ron::from_str(&manifest_text).map_err(|e| format!("parse game.fabr: {e}"))?;
        let t_scene = Instant::now();
        let scene = Scene::load(Path::new(&manifest.scene))?;
        let scene_ms = t_scene.elapsed().as_secs_f64() * 1000.0;
        let t_engine = Instant::now();
        let engine = ScriptEngine::new(&scene);
        let engine_ms = t_engine.elapsed().as_secs_f64() * 1000.0;
        if std::env::var("FABR_PLAYER_TRACE").is_ok() {
            eprintln!("LOAD scene={scene_ms:.1}ms engine={engine_ms:.1}ms");
        }
        let seen_errors = engine.errors().len();
        for err in engine.errors() {
            eprintln!("[script error] {err}");
        }
        let bench_frames = std::env::var("FABR_PLAYER_BENCH").ok().map(|_| {
            std::env::var("FABR_PLAYER_BENCH_FRAMES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(600)
        });
        let audio = if std::env::var("FABR_AUDIO").as_deref() == Ok("0")
            || std::env::var_os("FABR_PLAYER_SHOT").is_some()
            || bench_frames.is_some()
        {
            None
        } else {
            match fabr_audio::start_output(engine.audio()) {
                Ok(output) => {
                    println!(
                        "audio: {} ({} Hz, {} ch)",
                        output.device_name, output.sample_rate, output.channels
                    );
                    Some(output)
                }
                Err(err) => {
                    eprintln!("audio unavailable: {err}");
                    None
                }
            }
        };
        println!(
            "Fabr player: {} — scene {} ({} scripts, runtimes: {})",
            manifest.name,
            manifest.scene,
            engine.script_count(),
            if manifest.runtimes.is_empty() {
                "none".to_owned()
            } else {
                manifest.runtimes.join(",")
            }
        );
        let shot_path = std::env::var_os("FABR_PLAYER_SHOT").map(PathBuf::from);
        let shot_frame = std::env::var("FABR_PLAYER_SHOT_FRAME")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(60);
        let max_frames = std::env::var("FABR_PLAYER_FRAMES")
            .ok()
            .and_then(|v| v.parse().ok());
        let ctx = egui::Context::default();
        ctx.set_visuals(egui::Visuals::dark());
        Ok(Self {
            window: None,
            renderer: None,
            egui_ctx: ctx,
            egui_state: None,
            engine,
            assets: AssetCache {
                next_mesh_key: 100,
                next_texture_key: 100_000,
                next_material_key: 2_000_000,
                ..AssetCache::default()
            },
            _audio: audio,
            last_frame: Instant::now(),
            frame: 0,
            shot_path,
            shot_frame,
            max_frames,
            seen_errors,
            start,
            startup_ms: None,
            bench_frames,
            bench_times: Vec::new(),
            bench_phases: [0.0; 3],
            bench_engine_ms: 0.0,
            present_mode: String::new(),
            bench_warmup: 30,
        })
    }

    fn load_model_asset(&mut self, renderer: &mut Renderer, path: &str) {
        let key = self.assets.next_mesh_key;
        match fabr_asset::load_model(Path::new(path)).and_then(|mesh| {
            renderer
                .sync_mesh(key, &mesh)
                .map(|()| mesh.triangle_count())
        }) {
            Ok(tris) => {
                self.assets.next_mesh_key += 1;
                self.assets.model_keys.insert(path.to_owned(), Some(key));
                println!("model: {path} ({tris} tris)");
            }
            Err(err) => {
                eprintln!("model error: {err}");
                self.assets.model_keys.insert(path.to_owned(), None);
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
                println!("texture: {path} ({w}x{h})");
            }
            Err(err) => {
                eprintln!("texture error: {err}");
                self.assets.texture_keys.insert(path.to_owned(), None);
            }
        }
    }

    /// Renderers and world matrices of active objects in the live runtime world.
    fn frame_objects(&self) -> Vec<(MeshRenderer, Mat4)> {
        let mut out = Vec::new();
        self.engine.runtime().with_state(|state| {
            let world: &World = &state.world;
            for (handle, _) in world.objects() {
                if !active_in_world(world, handle) {
                    continue;
                }
                let Some(renderer) = world.get::<MeshRenderer>(handle) else {
                    continue;
                };
                out.push((renderer.clone(), world.world_matrix(handle)));
            }
        });
        out
    }

    fn light_params(&self) -> ([f32; 3], [f32; 3]) {
        let mut light_dir = Vec3::new(0.5, 1.0, 0.7).normalize();
        let mut light_color = Vec3::new(1.0, 0.97, 0.92);
        self.engine.runtime().with_state(|state| {
            let world = &state.world;
            for (handle, _) in world.objects() {
                if !active_in_world(world, handle) {
                    continue;
                }
                if let Some(light) = world.get::<Light>(handle)
                    && light.kind == LightKind::Directional
                {
                    if let Some(t) = world.get::<fabr_scene::Transform>(handle) {
                        light_dir = t.forward();
                    }
                    light_color = Vec3::from_array(light.color) * light.intensity;
                    break;
                }
            }
        });
        (light_dir.to_array(), light_color.to_array())
    }

    fn camera_view(&self, width: u32, height: u32) -> Option<CameraView> {
        let aspect = width as f32 / height.max(1) as f32;
        let mut view = None;
        self.engine.runtime().with_state(|state| {
            let world = &state.world;
            for (handle, _) in world.objects() {
                if !active_in_world(world, handle) {
                    continue;
                }
                let Some(camera) = world.get::<Camera>(handle) else {
                    continue;
                };
                let Some(transform) = world.get::<fabr_scene::Transform>(handle) else {
                    continue;
                };
                view = Some(CameraView::from_transform(
                    transform,
                    aspect,
                    camera.field_of_view,
                    camera.near_clip,
                    camera.far_clip,
                ));
                break;
            }
        });
        view
    }

    fn read_rss_mb() -> (f64, f64) {
        let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
            return (0.0, 0.0);
        };
        let mut rss = 0.0;
        let mut hwm = 0.0;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                rss = rest
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0)
                    / 1024.0;
            } else if let Some(rest) = line.strip_prefix("VmHWM:") {
                hwm = rest
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0)
                    / 1024.0;
            }
        }
        (rss, hwm)
    }

    fn report_bench(&self) {
        let mut times = self.bench_times.clone();
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = times.len();
        let pct = |p: f64| -> f64 {
            if n == 0 {
                0.0
            } else {
                times[((p * (n - 1) as f64).round() as usize).min(n - 1)]
            }
        };
        let avg = if n == 0 {
            0.0
        } else {
            times.iter().sum::<f64>() / n as f64
        };
        let (rss, hwm) = Self::read_rss_mb();
        println!(
            "BENCH player=fabr backend=vulkan present={} frames={n} warmup={} avg_ms={:.3} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} min_ms={:.3} max_ms={:.3} fps={:.1} startup_ms={:.1} rss_mb={:.1} peak_rss_mb={:.1} draws={}",
            self.present_mode,
            self.bench_warmup,
            avg,
            pct(0.5),
            pct(0.95),
            pct(0.99),
            times.first().copied().unwrap_or(0.0),
            times.last().copied().unwrap_or(0.0),
            if avg > 0.0 { 1000.0 / avg } else { 0.0 },
            self.startup_ms.unwrap_or(0.0),
            rss,
            hwm,
            self.frame_objects().len()
        );
        if self.bench_phases[0] > 0.0 {
            let n = n.max(1) as f64;
            println!(
                "BENCH_PHASES update_ms={:.3} assets_ms={:.3} render_ms={:.3} engine_ms={:.3}",
                self.bench_phases[0] / n,
                self.bench_phases[1] / n,
                self.bench_phases[2] / n,
                self.bench_engine_ms / n
            );
        }
    }

    fn sync_render_assets(&mut self, renderer: &mut Renderer) {
        let objects = self.frame_objects();
        let mut models = Vec::new();
        for (component, _) in &objects {
            if let MeshSource::Asset(path) = &component.mesh
                && !self.assets.model_keys.contains_key(path)
            {
                models.push(path.clone());
            }
        }
        for path in models {
            self.load_model_asset(renderer, &path);
        }
        let mut pending: Vec<(u64, Material, Option<u64>)> = Vec::new();
        for (component, _) in &objects {
            let material = &component.material;
            let texture_path = material.texture.clone().filter(|p| !p.is_empty());
            if let Some(path) = &texture_path
                && !self.assets.texture_keys.contains_key(path)
            {
                self.load_texture_asset(renderer, path);
            }
            let state = (material.clone(), texture_path.clone());
            if self.assets.materials.contains_key(&state) {
                continue;
            }
            let texture_key = texture_path
                .as_ref()
                .and_then(|p| self.assets.texture_keys.get(p).copied().flatten());
            let key = self.assets.next_material_key;
            self.assets.next_material_key += 1;
            self.assets.materials.insert(state, key);
            pending.push((key, material.clone(), texture_key));
        }
        if !pending.is_empty() {
            let batch: Vec<(u64, &Material, Option<u64>)> = pending
                .iter()
                .map(|(key, material, texture)| (*key, material, *texture))
                .collect();
            if let Err(err) = renderer.sync_materials(&batch) {
                eprintln!("material error: {err}");
            }
        }
    }

    fn collect_draws(&self) -> (Vec<DrawItem>, [f32; 3], [f32; 3]) {
        let mut draws = Vec::new();
        for (component, model) in self.frame_objects() {
            let mesh = match &component.mesh {
                MeshSource::Primitive(MeshKind::Cube) => MESH_CUBE,
                MeshSource::Primitive(MeshKind::Sphere) => MESH_SPHERE,
                MeshSource::Primitive(MeshKind::Plane) => MESH_PLANE,
                MeshSource::Asset(path) => match self.assets.model_keys.get(path) {
                    Some(Some(key)) => *key,
                    _ => continue,
                },
            };
            let texture_path = component.material.texture.clone().filter(|p| !p.is_empty());
            let material = self
                .assets
                .materials
                .get(&(component.material.clone(), texture_path))
                .copied()
                .unwrap_or(MATERIAL_DEFAULT);
            draws.push(DrawItem {
                mesh,
                material,
                model,
            });
        }
        let (light_dir, light_color) = self.light_params();
        (draws, light_dir, light_color)
    }

    fn draw_frame(&mut self, event_loop: &ActiveEventLoop) {
        let frame_start = Instant::now();
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(mut egui_state) = self.egui_state.take() else {
            return;
        };
        let raw_input = egui_state.take_egui_input(&window);
        let ctx = self.egui_ctx.clone();
        let mut full_output = ctx.run_ui(raw_input, |ui| {
            let rect = ui.max_rect();
            let _ = ui.allocate_rect(rect, egui::Sense::hover());
            ui.painter().image(
                VIEWPORT_TEXTURE_ID,
                rect,
                egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        });
        egui_state.handle_platform_output(&window, full_output.platform_output);
        self.egui_state = Some(egui_state);

        let ppp = full_output.pixels_per_point;
        let primitives = ctx.tessellate(full_output.shapes, ppp);

        let now = Instant::now();
        let real_dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        let capturing = self.shot_path.is_some();
        let dt = if capturing {
            1.0 / 60.0
        } else {
            real_dt.min(0.1)
        };
        let phase_update = Instant::now();
        self.engine.update(dt);
        if self.bench_frames.is_some() && self.frame >= self.bench_warmup {
            self.bench_phases[0] += phase_update.elapsed().as_secs_f64() * 1000.0;
        }
        for line in self.engine.take_logs() {
            println!("[log] {line}");
        }
        let errors = self.engine.errors();
        while self.seen_errors < errors.len() {
            eprintln!("[script error] {}", errors[self.seen_errors]);
            self.seen_errors += 1;
        }

        let Some(mut renderer) = self.renderer.take() else {
            return;
        };
        let phase_assets = Instant::now();
        self.sync_render_assets(&mut renderer);
        let (draws, light_dir, light_color) = self.collect_draws();
        if self.bench_frames.is_some() && self.frame >= self.bench_warmup {
            self.bench_phases[1] += phase_assets.elapsed().as_secs_f64() * 1000.0;
        }
        let phase_render = Instant::now();
        let (w, h) = renderer.size();
        let camera = self.camera_view(w.max(16), h.max(16));
        let capture = capturing && self.frame + 1 >= self.shot_frame;
        let result = renderer.render(FrameRequest {
            primitives: &primitives,
            textures_delta: &full_output.textures_delta,
            pixels_per_point: ppp,
            viewport_pixels: Some((w.max(16), h.max(16))),
            draws: &draws,
            light_dir,
            light_color,
            ambient: [0.16, 0.17, 0.20],
            camera,
            capture,
        });
        full_output.textures_delta.clear();
        if self.bench_frames.is_some() && self.frame >= self.bench_warmup {
            self.bench_phases[2] += phase_render.elapsed().as_secs_f64() * 1000.0;
        }
        if self.bench_frames.is_some() && self.frame >= self.bench_warmup {
            self.bench_engine_ms += renderer.last_pre_present_ms();
        }
        if self.bench_frames.is_some() && std::env::var("FABR_PLAYER_BENCH_NOSYNC").is_err() {
            let _ = renderer.wait_idle();
        }
        self.renderer = Some(renderer);
        if self.frame == 0 {
            self.startup_ms = Some(self.start.elapsed().as_secs_f64() * 1000.0);
            if std::env::var("FABR_PLAYER_TRACE").is_ok() {
                eprintln!(
                    "FIRST_FRAME startup={:.1}ms render={:.1}ms assets={:.1}ms",
                    self.startup_ms.unwrap_or(0.0),
                    phase_render.elapsed().as_secs_f64() * 1000.0,
                    phase_assets.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
        if self.bench_frames.is_some() && self.frame >= self.bench_warmup {
            self.bench_times
                .push(frame_start.elapsed().as_secs_f64() * 1000.0);
        }
        self.frame += 1;

        match result {
            Ok(Some(cap)) => {
                if let Some(path) = &self.shot_path {
                    if let Err(err) = write_png(path, &cap) {
                        eprintln!("screenshot failed: {err}");
                        event_loop.exit();
                        return;
                    }
                    println!("screenshot saved to {}", path.display());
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
        if let Some(max) = self.bench_frames
            && self.frame >= max + self.bench_warmup
        {
            self.report_bench();
            event_loop.exit();
            return;
        }
        if let Some(max) = self.max_frames
            && self.frame >= max
        {
            println!("reached {max} frames");
            event_loop.exit();
            return;
        }
        window.request_redraw();
    }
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

impl ApplicationHandler for Player {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title("Fabr Player")
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = event_loop.create_window(attrs).expect("create window");
        let window = Arc::new(window);
        let size = window.inner_size();
        let renderer = Renderer::new(&*window, size.width, size.height).expect("create renderer");
        println!(
            "renderer: {} (present mode {})",
            renderer.device_name(),
            renderer.present_mode()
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
        self.present_mode = renderer.present_mode();
        self.renderer = Some(renderer);
        self.window = Some(window);
        self.last_frame = Instant::now();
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

fn write_png(path: &Path, capture: &FrameCapture) -> Result<(), String> {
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
    let start = Instant::now();
    let player = match Player::load(start) {
        Ok(player) => player,
        Err(err) => {
            eprintln!("fabr_player: {err}");
            std::process::exit(1);
        }
    };
    let event_loop = EventLoop::new().expect("create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut player = player;
    event_loop.run_app(&mut player).expect("run event loop");
}
