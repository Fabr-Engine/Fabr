//! Fabr player: ships a cooked game package (scene + assets + scripts) on the raw Vulkan
//! renderer, with only the script runtimes the package needs compiled in.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use fabr_asset::{Material, ShaderKind};
use fabr_math::{Mat4, Vec3};
use fabr_render::{
    CameraView, DrawItem, FrameRequest, MATERIAL_DEFAULT, MESH_CUBE, MESH_PLANE, MESH_QUAD,
    MESH_SPHERE, Renderer,
};
use fabr_scene::{
    Camera, Light, LightKind, MeshKind, MeshRenderer, MeshSource, Scene, SpriteRenderer,
};
use fabr_script::ScriptEngine;
use fabr_world::World;
use serde::Deserialize;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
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

struct RenderEntry {
    handle: u64,
    mesh: u64,
    material: u64,
    scale: Vec3,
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

impl AssetCache {
    /// Drops material states/keys not present in `used`, calling `release` for each freed key.
    fn retain_materials(&mut self, used: &HashSet<u64>, mut release: impl FnMut(u64)) {
        let mut stale: Vec<u64> = Vec::new();
        self.materials.retain(|_, key| {
            if used.contains(key) {
                true
            } else {
                stale.push(*key);
                false
            }
        });
        stale.sort_unstable();
        stale.dedup();
        for key in stale {
            release(key);
        }
    }
}

struct Player {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    camera_handle: Option<u64>,
    light_handle: Option<u64>,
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
    bench_draw_calls: usize,
    render_list: Vec<RenderEntry>,
    render_list_revision: u64,
    handle_scratch: Vec<u64>,
    matrix_scratch: Vec<Option<Mat4>>,
    draw_scratch: Vec<DrawItem>,
    draw_revision: u64,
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
        Ok(Self {
            window: None,
            renderer: None,
            camera_handle: None,
            light_handle: None,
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
            bench_draw_calls: 0,
            render_list: Vec::new(),
            render_list_revision: u64::MAX,
            handle_scratch: Vec::new(),
            matrix_scratch: Vec::new(),
            draw_scratch: Vec::new(),
            draw_revision: u64::MAX,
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

    /// Rebuilds the cached render list (mesh/sprite entries with material keys) when the
    /// runtime world's structure changed (create/destroy/components).
    fn rebuild_render_list(&mut self, renderer: &mut Renderer) {
        let runtime = self.engine.runtime().clone();
        let revision = runtime.with_state(|state| state.world.revision());
        if revision == self.render_list_revision {
            return;
        }
        let mut meshes: Vec<(u64, MeshRenderer)> = Vec::new();
        let mut sprites: Vec<(u64, SpriteRenderer)> = Vec::new();
        runtime.with_state(|state| {
            let world = &state.world;
            for (handle, _) in world.objects() {
                if let Some(renderer) = world.get::<MeshRenderer>(handle) {
                    meshes.push((handle.bits(), renderer.clone()));
                }
                if let Some(sprite) = world.get::<SpriteRenderer>(handle) {
                    sprites.push((handle.bits(), sprite.clone()));
                }
            }
        });

        let mut models = Vec::new();
        for (_, component) in &meshes {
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
        for (_, component) in &meshes {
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
        for (_, sprite) in &sprites {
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
            let material = Material {
                shader: ShaderKind::Sprite,
                base_color: sprite.color,
                metallic: 0.0,
                roughness: 1.0,
                texture: texture_path.clone(),
            };
            let state = (material.clone(), texture_path);
            if self.assets.materials.contains_key(&state) {
                continue;
            }
            let texture_key = material
                .texture
                .as_ref()
                .and_then(|p| self.assets.texture_keys.get(p).copied().flatten());
            let key = self.assets.next_material_key;
            self.assets.next_material_key += 1;
            self.assets.materials.insert(state, key);
            pending.push((key, material, texture_key));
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

        let mut list = Vec::with_capacity(meshes.len() + sprites.len());
        for (handle, component) in &meshes {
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
            list.push(RenderEntry {
                handle: *handle,
                mesh,
                material,
                scale: Vec3::ONE,
            });
        }
        for (handle, sprite) in &sprites {
            let sprite_material = Material {
                shader: ShaderKind::Sprite,
                base_color: sprite.color,
                metallic: 0.0,
                roughness: 1.0,
                texture: if sprite.texture.trim().is_empty() {
                    None
                } else {
                    Some(sprite.texture.clone())
                },
            };
            let material = self
                .assets
                .materials
                .get(&(sprite_material.clone(), sprite_material.texture.clone()))
                .copied()
                .unwrap_or(MATERIAL_DEFAULT);
            list.push(RenderEntry {
                handle: *handle,
                mesh: MESH_QUAD,
                material,
                scale: Vec3::new(sprite.size.x, sprite.size.y, 1.0),
            });
        }
        let used: HashSet<u64> = list.iter().map(|entry| entry.material).collect();
        self.assets
            .retain_materials(&used, |key| renderer.remove_material(key));
        self.render_list = list;
        self.render_list_revision = revision;
    }

    /// Builds this frame's draws into the reusable scratch buffers by reading only
    /// transforms for the cached render list.
    fn frame_draws(&mut self, renderer: &mut Renderer) {
        self.rebuild_render_list(renderer);
        let runtime = self.engine.runtime().clone();
        let rev = runtime.with_state(|state| state.world.transform_revision());
        if rev == self.draw_revision {
            return;
        }
        self.draw_revision = rev;
        self.handle_scratch.clear();
        self.handle_scratch
            .extend(self.render_list.iter().map(|e| e.handle));
        runtime.with_state(|state| {
            state
                .world
                .active_world_matrices(&self.handle_scratch, &mut self.matrix_scratch);
        });
        self.draw_scratch.clear();
        for (entry, matrix) in self.render_list.iter().zip(self.matrix_scratch.iter()) {
            let Some(mut model) = *matrix else {
                continue;
            };
            if entry.scale != Vec3::ONE {
                model *= Mat4::from_scale(entry.scale);
            }
            self.draw_scratch.push(DrawItem {
                mesh: entry.mesh,
                material: entry.material,
                model,
            });
        }
    }

    fn light_params(&mut self) -> ([f32; 3], [f32; 3]) {
        let mut light_dir = Vec3::new(0.5, 1.0, 0.7).normalize();
        let mut light_color = Vec3::new(1.0, 0.97, 0.92);
        let runtime = self.engine.runtime().clone();
        let cached = self.light_handle;
        runtime.with_state(|state| {
            let world = &state.world;
            let valid = |h: &fabr_core::Handle<fabr_world::WorldObject>| {
                active_in_world(world, *h)
                    && world
                        .get::<Light>(*h)
                        .is_some_and(|l| l.kind == LightKind::Directional)
            };
            let mut found = cached
                .map(fabr_core::Handle::from_bits)
                .filter(|h| valid(h));
            if found.is_none() {
                found = world.objects().map(|(h, _)| h).find(valid);
            }
            if let Some(handle) = found {
                self.light_handle = Some(handle.bits());
                let light = world.get::<Light>(handle).expect("validated");
                if let Some(t) = world.get::<fabr_scene::Transform>(handle) {
                    light_dir = t.forward();
                }
                light_color = Vec3::from_array(light.color) * light.intensity;
            } else {
                self.light_handle = None;
            }
        });
        (light_dir.to_array(), light_color.to_array())
    }

    fn camera_view(&mut self, width: u32, height: u32) -> Option<CameraView> {
        let aspect = width as f32 / height.max(1) as f32;
        let mut view = None;
        let runtime = self.engine.runtime().clone();
        let cached = self.camera_handle;
        runtime.with_state(|state| {
            let world = &state.world;
            let valid = |h: &fabr_core::Handle<fabr_world::WorldObject>| {
                active_in_world(world, *h)
                    && world.get::<Camera>(*h).is_some()
                    && world.get::<fabr_scene::Transform>(*h).is_some()
            };
            let mut found = cached
                .map(fabr_core::Handle::from_bits)
                .filter(|h| valid(h));
            if found.is_none() {
                found = world.objects().map(|(h, _)| h).find(valid);
            }
            if let Some(handle) = found {
                self.camera_handle = Some(handle.bits());
                let camera = world.get::<Camera>(handle).expect("validated");
                let transform = world
                    .get::<fabr_scene::Transform>(handle)
                    .expect("validated");
                view = Some(CameraView::from_camera(transform, aspect, camera));
            } else {
                self.camera_handle = None;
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

    fn report_bench(&mut self) {
        let stats = self
            .renderer
            .as_mut()
            .map(Renderer::take_pass_stats)
            .unwrap_or_default();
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
            "BENCH player=fabr backend=vulkan present={} frames={n} warmup={} avg_ms={:.3} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} min_ms={:.3} max_ms={:.3} fps={:.1} startup_ms={:.1} rss_mb={:.1} peak_rss_mb={:.1} objects={} draw_calls={}",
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
            self.render_list.len(),
            self.bench_draw_calls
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
        println!(
            "BENCH_PASSES gpu_cull_ms={:.3} gpu_shadow_ms={:.3} gpu_main_ms={:.3} gpu_post_ms={:.3} gpu_total_ms={:.3} cpu_setup_ms={:.3} cpu_sort_ms={:.3} cpu_upload_ms={:.3} cpu_record_ms={:.3} samples={}",
            stats.gpu_cull_ms,
            stats.gpu_shadow_ms,
            stats.gpu_main_ms,
            stats.gpu_post_ms,
            stats.gpu_total_ms,
            stats.cpu_setup_ms,
            stats.cpu_sort_ms,
            stats.cpu_upload_ms,
            stats.cpu_record_ms,
            stats.samples
        );
    }

    fn draw_frame(&mut self, event_loop: &ActiveEventLoop) {
        let frame_start = Instant::now();
        let Some(window) = self.window.clone() else {
            return;
        };
        let ppp = 1.0f32;
        let primitives: [egui::ClippedPrimitive; 0] = [];
        let textures_delta = egui::TexturesDelta::default();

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
        self.frame_draws(&mut renderer);
        if self.bench_frames.is_some() && self.frame >= self.bench_warmup {
            self.bench_phases[1] += phase_assets.elapsed().as_secs_f64() * 1000.0;
        }
        let phase_render = Instant::now();
        let (w, h) = renderer.size();
        let camera = self.camera_view(w.max(16), h.max(16));
        let (light_dir, light_color) = self.light_params();
        let capture = capturing && self.frame + 1 >= self.shot_frame;
        let result = renderer.render(FrameRequest {
            primitives: &primitives,
            textures_delta: &textures_delta,
            pixels_per_point: ppp,
            viewport_pixels: Some((w.max(16), h.max(16))),
            draws: &self.draw_scratch,
            draws_revision: Some(self.draw_revision),
            light_dir,
            light_color,
            ambient: [0.16, 0.17, 0.20],
            camera,
            capture,
        });
        if self.bench_frames.is_some() && self.frame >= self.bench_warmup {
            self.bench_phases[2] += phase_render.elapsed().as_secs_f64() * 1000.0;
        }
        if self.bench_frames.is_some() && self.frame >= self.bench_warmup {
            self.bench_engine_ms += renderer.last_pre_present_ms();
            self.bench_draw_calls = renderer.last_draw_calls();
        }
        if self.bench_frames.is_some() && self.frame == self.bench_warmup {
            let _ = renderer.take_pass_stats();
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
                    if let Err(err) = write_png(path, cap.width, cap.height, &cap.rgba) {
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
        let renderer =
            Renderer::new_direct(&*window, size.width, size.height).expect("create renderer");
        println!(
            "renderer: {} (present mode {})",
            renderer.device_name(),
            renderer.present_mode()
        );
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
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(size.width, size.height);
                }
            }
            WindowEvent::Focused(false) => {
                self.engine.runtime().input_clear();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key
                    && let Some(key) = unity_keycode(code)
                {
                    let runtime = self.engine.runtime();
                    match event.state {
                        ElementState::Pressed => runtime.input_press(key),
                        ElementState::Released => runtime.input_release(key),
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.engine
                    .runtime()
                    .input_mouse_position(position.x as f32, position.y as f32);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let index = match button {
                    MouseButton::Left => Some(0),
                    MouseButton::Right => Some(1),
                    MouseButton::Middle => Some(2),
                    _ => None,
                };
                if let Some(index) = index {
                    let runtime = self.engine.runtime();
                    match state {
                        ElementState::Pressed => runtime.input_mouse_press(index),
                        ElementState::Released => runtime.input_mouse_release(index),
                    }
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

/// Unity `KeyCode` value for a winit physical key.
fn unity_keycode(code: KeyCode) -> Option<u32> {
    Some(match code {
        KeyCode::KeyA => 97,
        KeyCode::KeyB => 98,
        KeyCode::KeyC => 99,
        KeyCode::KeyD => 100,
        KeyCode::KeyE => 101,
        KeyCode::KeyF => 102,
        KeyCode::KeyG => 103,
        KeyCode::KeyH => 104,
        KeyCode::KeyI => 105,
        KeyCode::KeyJ => 106,
        KeyCode::KeyK => 107,
        KeyCode::KeyL => 108,
        KeyCode::KeyM => 109,
        KeyCode::KeyN => 110,
        KeyCode::KeyO => 111,
        KeyCode::KeyP => 112,
        KeyCode::KeyQ => 113,
        KeyCode::KeyR => 114,
        KeyCode::KeyS => 115,
        KeyCode::KeyT => 116,
        KeyCode::KeyU => 117,
        KeyCode::KeyV => 118,
        KeyCode::KeyW => 119,
        KeyCode::KeyX => 120,
        KeyCode::KeyY => 121,
        KeyCode::KeyZ => 122,
        KeyCode::Digit0 => 48,
        KeyCode::Digit1 => 49,
        KeyCode::Digit2 => 50,
        KeyCode::Digit3 => 51,
        KeyCode::Digit4 => 52,
        KeyCode::Digit5 => 53,
        KeyCode::Digit6 => 54,
        KeyCode::Digit7 => 55,
        KeyCode::Digit8 => 56,
        KeyCode::Digit9 => 57,
        KeyCode::Space => 32,
        KeyCode::Enter => 13,
        KeyCode::Escape => 27,
        KeyCode::Tab => 9,
        KeyCode::Backspace => 8,
        KeyCode::Delete => 127,
        KeyCode::ArrowUp => 273,
        KeyCode::ArrowDown => 274,
        KeyCode::ArrowRight => 275,
        KeyCode::ArrowLeft => 276,
        KeyCode::F1 => 282,
        KeyCode::F2 => 283,
        KeyCode::F3 => 284,
        KeyCode::F4 => 285,
        KeyCode::F5 => 286,
        KeyCode::F6 => 287,
        KeyCode::F7 => 288,
        KeyCode::F8 => 289,
        KeyCode::F9 => 290,
        KeyCode::F10 => 291,
        KeyCode::F11 => 292,
        KeyCode::F12 => 293,
        KeyCode::ShiftRight => 303,
        KeyCode::ShiftLeft => 304,
        KeyCode::ControlRight => 305,
        KeyCode::ControlLeft => 306,
        KeyCode::AltRight => 307,
        KeyCode::AltLeft => 308,
        _ => return None,
    })
}

fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file =
        std::fs::File::create(path).map_err(|e| format!("create {}: {e}", path.display()))?;
    let writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("png header: {e}"))?;
    writer
        .write_image_data(rgba)
        .map_err(|e| format!("png data: {e}"))?;
    Ok(())
}

fn main() {
    let backend = std::env::var("FABR_BACKEND").unwrap_or_default();
    if backend == "gl" || backend == "opengl" {
        run_gl_player();
        return;
    }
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

/// OpenGL backend path (`FABR_BACKEND=gl`): same cooked package and script engine, rendered by
/// the `fabr_render_gl` backend instead of the Vulkan renderer.
struct GlApp {
    window: Option<Arc<Window>>,
    gl: Option<fabr_render_gl::GlRenderer>,
    engine: ScriptEngine,
    last_frame: Instant,
    frame: u64,
    width: u32,
    height: u32,
    shot_path: Option<PathBuf>,
    shot_frame: u64,
    max_frames: Option<u64>,
    seen_errors: usize,
    gl_meshes: HashMap<String, Option<u64>>,
    next_gl_mesh_key: u64,
}

fn run_gl_player() {
    let root = match find_package_root() {
        Ok(root) => root,
        Err(err) => {
            eprintln!("fabr_player: {err}");
            std::process::exit(1);
        }
    };
    if let Err(err) = std::env::set_current_dir(&root) {
        eprintln!("fabr_player: cd {}: {err}", root.display());
        std::process::exit(1);
    }
    let load = (|| -> Result<(PackageManifest, ScriptEngine), String> {
        let text = std::fs::read_to_string("game.fabr")
            .map_err(|e| format!("read game.fabr in {}: {e}", root.display()))?;
        let manifest: PackageManifest =
            ron::from_str(&text).map_err(|e| format!("parse game.fabr: {e}"))?;
        let scene = Scene::load(Path::new(&manifest.scene))?;
        let engine = ScriptEngine::new(&scene);
        Ok((manifest, engine))
    })();
    let (manifest, engine) = match load {
        Ok(loaded) => loaded,
        Err(err) => {
            eprintln!("fabr_player: {err}");
            std::process::exit(1);
        }
    };
    let seen_errors = engine.errors().len();
    for err in engine.errors() {
        eprintln!("[script error] {err}");
    }
    println!(
        "Fabr player: {} — scene {} ({} scripts, backend OpenGL)",
        manifest.name,
        manifest.scene,
        engine.script_count()
    );
    let shot_path = std::env::var_os("FABR_PLAYER_SHOT").map(PathBuf::from);
    let shot_frame = std::env::var("FABR_PLAYER_SHOT_FRAME")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    let max_frames = std::env::var("FABR_PLAYER_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok());
    let app = GlApp {
        window: None,
        gl: None,
        engine,
        last_frame: Instant::now(),
        frame: 0,
        width: 1280,
        height: 720,
        shot_path,
        shot_frame,
        max_frames,
        seen_errors,
        gl_meshes: HashMap::new(),
        next_gl_mesh_key: 100,
    };
    let event_loop = EventLoop::new().expect("create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = app;
    if let Err(err) = event_loop.run_app(&mut app) {
        eprintln!("fabr_player: {err}");
        std::process::exit(1);
    }
}

impl GlApp {
    fn active_camera(&self, width: u32, height: u32) -> fabr_render_gl::GlCamera {
        use fabr_math::camera::rh::{proj::opengl, view::look_at_mat4};
        let eye = fabr_math::Vec3::new(1.9, 1.35, 2.5);
        let mut camera = fabr_render_gl::GlCamera {
            view: look_at_mat4(eye, fabr_math::Vec3::ZERO, fabr_math::Vec3::Y),
            proj: opengl::perspective(
                45f32.to_radians(),
                width as f32 / height.max(1) as f32,
                0.1,
                100.0,
            ),
            eye: eye.to_array(),
        };
        let aspect = width as f32 / height.max(1) as f32;
        self.engine.runtime().with_state(|state| {
            let world = &state.world;
            for (handle, _) in world.objects() {
                if !active_in_world(world, handle) {
                    continue;
                }
                let Some(cam) = world.get::<Camera>(handle) else {
                    continue;
                };
                let Some(transform) = world.get::<fabr_scene::Transform>(handle) else {
                    continue;
                };
                let model = world.world_matrix(handle);
                let proj = if cam.orthographic {
                    let half_h = cam.orthographic_size.max(0.01);
                    let half_w = half_h * aspect;
                    opengl::orthographic(
                        -half_w,
                        half_w,
                        -half_h,
                        half_h,
                        cam.near_clip,
                        cam.far_clip,
                    )
                } else {
                    opengl::perspective(
                        cam.field_of_view.to_radians(),
                        aspect,
                        cam.near_clip,
                        cam.far_clip,
                    )
                };
                camera = fabr_render_gl::GlCamera {
                    view: model.inverse(),
                    proj,
                    eye: transform.position.to_array(),
                };
                break;
            }
        });
        camera
    }

    fn load_gl_meshes(&mut self) {
        let mut wanted: Vec<String> = Vec::new();
        self.engine.runtime().with_state(|state| {
            let world = &state.world;
            for (handle, _) in world.objects() {
                if !active_in_world(world, handle) {
                    continue;
                }
                if let Some(renderer) = world.get::<MeshRenderer>(handle)
                    && let MeshSource::Asset(path) = &renderer.mesh
                    && !self.gl_meshes.contains_key(path)
                    && !wanted.contains(path)
                {
                    wanted.push(path.clone());
                }
            }
        });
        for path in wanted {
            let key = self.next_gl_mesh_key;
            let entry = match fabr_asset::load_model(Path::new(&path)) {
                Ok(mesh) => match self.gl.as_mut() {
                    Some(gl) => match gl.sync_mesh(key, &mesh) {
                        Ok(()) => {
                            self.next_gl_mesh_key += 1;
                            Some(key)
                        }
                        Err(err) => {
                            eprintln!("GL mesh error {path}: {err}");
                            None
                        }
                    },
                    None => None,
                },
                Err(err) => {
                    eprintln!("model error: {err}");
                    None
                }
            };
            self.gl_meshes.insert(path, entry);
        }
    }

    fn frame_draws(&self) -> Vec<fabr_render_gl::GlDraw> {
        let mut draws = Vec::new();
        self.engine.runtime().with_state(|state| {
            let world = &state.world;
            for (handle, _) in world.objects() {
                if !active_in_world(world, handle) {
                    continue;
                }
                let Some(renderer) = world.get::<MeshRenderer>(handle) else {
                    continue;
                };
                let mesh = match &renderer.mesh {
                    MeshSource::Primitive(MeshKind::Cube) => fabr_render_gl::MESH_CUBE,
                    MeshSource::Primitive(MeshKind::Sphere) => fabr_render_gl::MESH_SPHERE,
                    MeshSource::Primitive(MeshKind::Plane) => fabr_render_gl::MESH_PLANE,
                    MeshSource::Asset(path) => match self.gl_meshes.get(path) {
                        Some(Some(key)) => *key,
                        _ => continue,
                    },
                };
                draws.push(fabr_render_gl::GlDraw {
                    mesh,
                    material: renderer.material.clone(),
                    model: world.world_matrix(handle),
                });
            }
            for (handle, _) in world.objects() {
                if !active_in_world(world, handle) {
                    continue;
                }
                let Some(sprite) = world.get::<SpriteRenderer>(handle) else {
                    continue;
                };
                let scale = Mat4::from_scale(Vec3::new(sprite.size.x, sprite.size.y, 1.0));
                draws.push(fabr_render_gl::GlDraw {
                    mesh: fabr_render_gl::MESH_QUAD,
                    material: Material {
                        shader: ShaderKind::Sprite,
                        base_color: sprite.color,
                        metallic: 0.0,
                        roughness: 1.0,
                        texture: if sprite.texture.trim().is_empty() {
                            None
                        } else {
                            Some(sprite.texture.clone())
                        },
                    },
                    model: world.world_matrix(handle) * scale,
                });
            }
        });
        draws
    }

    fn current_light(&self) -> ([f32; 3], [f32; 3]) {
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

    fn draw_frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let now = Instant::now();
        let real_dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        let capturing = self.shot_path.is_some();
        let dt = if capturing {
            1.0 / 60.0
        } else {
            real_dt.min(0.1)
        };
        self.engine.update(dt);
        for line in self.engine.take_logs() {
            println!("[log] {line}");
        }
        let errors = self.engine.errors();
        while self.seen_errors < errors.len() {
            eprintln!("[script error] {}", errors[self.seen_errors]);
            self.seen_errors += 1;
        }
        self.load_gl_meshes();
        let draws = self.frame_draws();
        let camera = self.active_camera(self.width, self.height);
        let (light_dir, light_color) = self.current_light();
        let capture = capturing && self.frame + 1 >= self.shot_frame;
        let Some(gl) = self.gl.as_mut() else {
            return;
        };
        let result = gl.draw(
            &draws,
            &camera,
            light_dir,
            light_color,
            [0.16, 0.17, 0.20],
            self.width,
            self.height,
            capture,
        );
        self.frame += 1;
        match result {
            Ok(Some(cap)) => {
                if let Some(path) = &self.shot_path {
                    if let Err(err) = write_png(path, cap.width, cap.height, &cap.rgba) {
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
                eprintln!("GL render error: {err}");
                event_loop.exit();
                return;
            }
        }
        if let Some(max) = self.max_frames
            && self.frame >= max
        {
            println!("reached {max} frames ({} draws)", draws.len());
            event_loop.exit();
            return;
        }
        window.request_redraw();
    }
}

impl ApplicationHandler for GlApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title("Fabr Player (OpenGL)")
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = event_loop.create_window(attrs).expect("create window");
        let window = Arc::new(window);
        let size = window.inner_size();
        self.width = size.width.max(1);
        self.height = size.height.max(1);
        match fabr_render_gl::GlRenderer::new(&*window, self.width, self.height) {
            Ok(gl) => {
                println!("renderer: {} (OpenGL 3.3 core)", gl.renderer_info());
                self.gl = Some(gl);
            }
            Err(err) => {
                eprintln!("GL init failed: {err}");
                event_loop.exit();
                return;
            }
        }
        self.window = Some(window);
        self.last_frame = Instant::now();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                self.width = size.width.max(1);
                self.height = size.height.max(1);
                if let Some(gl) = self.gl.as_mut() {
                    gl.resize(self.width, self.height);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.engine
                    .runtime()
                    .input_mouse_position(position.x as f32, position.y as f32);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let index = match button {
                    MouseButton::Left => Some(0),
                    MouseButton::Right => Some(1),
                    MouseButton::Middle => Some(2),
                    _ => None,
                };
                if let Some(index) = index {
                    let runtime = self.engine.runtime();
                    match state {
                        ElementState::Pressed => runtime.input_mouse_press(index),
                        ElementState::Released => runtime.input_mouse_release(index),
                    }
                }
            }
            WindowEvent::Focused(false) => {
                self.engine.runtime().input_clear();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key
                    && let Some(key) = unity_keycode(code)
                {
                    let runtime = self.engine.runtime();
                    match event.state {
                        ElementState::Pressed => runtime.input_press(key),
                        ElementState::Released => runtime.input_release(key),
                    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_cache_releases_unused_materials() {
        let mut cache = AssetCache::default();
        let default_state = (Material::default(), None);
        let other = Material {
            base_color: [1.0, 0.0, 0.0, 1.0],
            ..Material::default()
        };
        let other_state = (other.clone(), None);
        cache.materials.insert(default_state.clone(), 100);
        cache.materials.insert(other_state.clone(), 101);
        let mut used = HashSet::new();
        used.insert(101);
        let mut released = Vec::new();
        cache.retain_materials(&used, |key| released.push(key));
        assert_eq!(released, vec![100]);
        assert_eq!(cache.materials.len(), 1);
        assert!(cache.materials.contains_key(&other_state));
        assert!(!cache.materials.contains_key(&default_state));
    }
}
