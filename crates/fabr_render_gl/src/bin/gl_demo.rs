//! OpenGL 3.3 demo: 10x10x10 instanced cube grid with a textured sprite, renders 30 frames and saves a PNG.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fabr_asset::{Material, ShaderKind};
use fabr_math::camera::rh::{proj::opengl, view::look_at_mat4};
use fabr_math::{EulerRot, Mat4, Quat, Vec3};
use fabr_render_gl::{Capture, GlCamera, GlDraw, GlRenderer, MESH_CUBE, MESH_QUAD};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const FRAMES: u32 = 30;
const SHOT_ENV: &str = "FABR_GL_SHOT";
const SHOT_DEFAULT: &str = "/tmp/opencode/gl-demo.png";
const GRID: usize = 10;
const SPACING: f32 = 1.5;
const AMBIENT: [f32; 3] = [0.16, 0.17, 0.20];
const LIGHT_COLOR: [f32; 3] = [1.0, 0.97, 0.92];

struct Demo {
    window: Option<Arc<Window>>,
    renderer: Option<GlRenderer>,
    draws: Vec<GlDraw>,
    camera: GlCamera,
    light_dir: [f32; 3],
    frame: u32,
}

impl ApplicationHandler for Demo {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = WindowAttributes::default()
            .with_title("Fabr GL demo")
            .with_inner_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64));
        let window = Arc::new(event_loop.create_window(attributes).expect("create window"));
        match GlRenderer::new(&*window, WIDTH, HEIGHT) {
            Ok(renderer) => {
                println!("GL renderer: {}", renderer.renderer_info());
                self.renderer = Some(renderer);
            }
            Err(err) => {
                eprintln!("GL init failed: {err}");
                event_loop.exit();
                return;
            }
        }
        self.window = Some(window);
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

impl Demo {
    fn draw_frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let capture = self.frame + 1 == FRAMES;
        let result = renderer.draw(
            &self.draws,
            &self.camera,
            self.light_dir,
            LIGHT_COLOR,
            AMBIENT,
            WIDTH,
            HEIGHT,
            capture,
        );
        match result {
            Ok(Some(caps)) => {
                let path = shot_path();
                if let Err(err) = save_png(&path, &caps) {
                    eprintln!("screenshot failed: {err}");
                    event_loop.exit();
                    return;
                }
                println!("screenshot saved to {}", path.display());
                event_loop.exit();
            }
            Ok(None) => self.frame += 1,
            Err(err) => {
                eprintln!("draw failed: {err}");
                event_loop.exit();
            }
        }
    }
}

fn grid_draws() -> Vec<GlDraw> {
    let material = Material {
        base_color: [0.82, 0.80, 0.76, 1.0],
        metallic: 0.1,
        roughness: 0.5,
        ..Material::default()
    };
    let center = (GRID as f32 - 1.0) * 0.5;
    let mut draws = Vec::with_capacity(GRID * GRID * GRID);
    for x in 0..GRID {
        for y in 0..GRID {
            for z in 0..GRID {
                let pos = Vec3::new(
                    (x as f32 - center) * SPACING,
                    (y as f32 - center) * SPACING + 0.5,
                    (z as f32 - center) * SPACING,
                );
                draws.push(GlDraw {
                    mesh: MESH_CUBE,
                    material: material.clone(),
                    model: Mat4::from_translation(pos),
                });
            }
        }
    }
    let sprite_pos = Vec3::new(0.0, 11.0, 0.0);
    let to_eye = (Vec3::new(12.0, 10.0, 16.0) - sprite_pos).normalize();
    let sprite = Material {
        shader: ShaderKind::Sprite,
        base_color: [1.0, 1.0, 1.0, 0.95],
        texture: Some("assets/textures/checker.png".to_owned()),
        ..Material::default()
    };
    draws.push(GlDraw {
        mesh: MESH_QUAD,
        material: sprite,
        model: Mat4::from_scale_rotation_translation(
            Vec3::splat(4.0),
            Quat::from_rotation_arc(Vec3::Z, to_eye),
            sprite_pos,
        ),
    });
    draws
}

fn demo_camera() -> GlCamera {
    let eye = Vec3::new(12.0, 10.0, 16.0);
    GlCamera {
        view: look_at_mat4(eye, Vec3::ZERO, Vec3::Y),
        proj: opengl::perspective(60f32.to_radians(), WIDTH as f32 / HEIGHT as f32, 0.1, 400.0),
        eye: eye.to_array(),
    }
}

fn demo_light_dir() -> [f32; 3] {
    let rotation = Quat::from_euler(
        EulerRot::YXZ,
        (-30.0f32).to_radians(),
        50.0f32.to_radians(),
        0.0,
    );
    (rotation * Vec3::Z).to_array()
}

fn shot_path() -> PathBuf {
    std::env::var_os(SHOT_ENV).map_or_else(|| PathBuf::from(SHOT_DEFAULT), PathBuf::from)
}

fn save_png(path: &Path, capture: &Capture) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file =
        std::fs::File::create(path).map_err(|e| format!("create {}: {e}", path.display()))?;
    let mut encoder =
        png::Encoder::new(std::io::BufWriter::new(file), capture.width, capture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("png header: {e}"))?;
    writer
        .write_image_data(&capture.rgba)
        .map_err(|e| format!("png data: {e}"))
}

fn main() {
    let event_loop = EventLoop::new().expect("event loop");
    let mut demo = Demo {
        window: None,
        renderer: None,
        draws: grid_draws(),
        camera: demo_camera(),
        light_dir: demo_light_dir(),
        frame: 0,
    };
    if let Err(err) = event_loop.run_app(&mut demo) {
        eprintln!("event loop failed: {err}");
        std::process::exit(1);
    }
}
