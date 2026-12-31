//! Fabr editor: winit window, egui panels and the Vulkan viewport.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use egui::{
    Align, Align2, Color32, FontId, Frame, Layout, RichText, Sense, Stroke, ViewportId, pos2, vec2,
};
use fabr_render::{FrameCapture, FrameRequest, Renderer, VIEWPORT_TEXTURE_ID};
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

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    start: Instant,
    last_frame: Instant,
    frame: u64,
    fps: f32,
    selected: &'static str,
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
            selected: "Cube",
            shot_path,
            shot_frame,
        }
    }

    fn angle(&self) -> f32 {
        if self.shot_path.is_some() {
            self.frame as f32 * 0.045
        } else {
            self.start.elapsed().as_secs_f32() * 0.6
        }
    }

    fn editor_ui(&mut self, ui: &mut egui::Ui) -> Option<(u32, u32)> {
        let ppp = ui.ctx().pixels_per_point();
        let mut viewport_px = None;

        egui::Panel::top("menu_bar")
            .exact_size(32.0)
            .frame(Frame::new().fill(BAR))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("Fabr").strong().color(ACCENT));
                    ui.add_space(6.0);
                    for menu in ["File", "Edit", "Scene", "Project", "Build", "Help"] {
                        if ui
                            .add(egui::Button::new(RichText::new(menu).color(TEXT)).frame(false))
                            .clicked()
                        {}
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.0} fps", self.fps))
                                .color(MUTED)
                                .small(),
                        );
                    });
                });
            });

        egui::Panel::left("hierarchy")
            .resizable(true)
            .default_size(200.0)
            .size_range(160.0..=360.0)
            .frame(Frame::new().fill(PANEL).inner_margin(10.0))
            .show(ui, |ui| {
                ui.label(RichText::new("Hierarchy").strong().color(TEXT));
                ui.add_space(2.0);
                ui.separator();
                ui.label(RichText::new("main.ember").color(MUTED).small());
                ui.add_space(4.0);
                for name in ["Cube", "Main Camera", "Directional Light"] {
                    let selected = self.selected == name;
                    let text = RichText::new(name).color(if selected { TEXT } else { MUTED });
                    if ui
                        .add(egui::Button::new(text).frame(false).fill(if selected {
                            Color32::from_rgb(0x1e, 0x20, 0x25)
                        } else {
                            Color32::TRANSPARENT
                        }))
                        .clicked()
                    {
                        self.selected = name;
                    }
                }
            });

        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(250.0)
            .size_range(200.0..=420.0)
            .frame(Frame::new().fill(PANEL).inner_margin(10.0))
            .show(ui, |ui| {
                ui.label(RichText::new("Inspector").strong().color(TEXT));
                ui.add_space(2.0);
                ui.separator();
                ui.label(RichText::new(self.selected).strong().color(TEXT));
                ui.add_space(6.0);
                if self.selected == "Cube" {
                    egui::CollapsingHeader::new(RichText::new("Transform").color(TEXT))
                        .default_open(true)
                        .show(ui, |ui| {
                            egui::Grid::new("transform")
                                .num_columns(4)
                                .spacing([10.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label(RichText::new("Position").color(MUTED));
                                    for v in ["0.00", "0.00", "0.00"] {
                                        ui.label(RichText::new(v).color(TEXT));
                                    }
                                    ui.end_row();
                                    ui.label(RichText::new("Rotation").color(MUTED));
                                    for v in ["0.00", "0.00", "0.00"] {
                                        ui.label(RichText::new(v).color(TEXT));
                                    }
                                    ui.end_row();
                                    ui.label(RichText::new("Scale").color(MUTED));
                                    for v in ["1.00", "1.00", "1.00"] {
                                        ui.label(RichText::new(v).color(TEXT));
                                    }
                                    ui.end_row();
                                });
                        });
                    ui.add_space(6.0);
                    ui.separator();
                    egui::CollapsingHeader::new(RichText::new("Mesh Renderer").color(TEXT))
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Mesh   Cube").color(MUTED));
                            ui.label(RichText::new("Material   Default PBR").color(MUTED));
                        });
                } else {
                    ui.label(RichText::new("No editable properties yet.").color(MUTED));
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
                ui.label(RichText::new("scenes/main.ember").color(MUTED));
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
        let angle = self.angle();
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let result = renderer.render(FrameRequest {
            primitives: &primitives,
            textures_delta: &full_output.textures_delta,
            pixels_per_point: ppp,
            viewport_pixels: viewport_px,
            cube_angle: angle,
            capture,
        });
        full_output.textures_delta.clear();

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
