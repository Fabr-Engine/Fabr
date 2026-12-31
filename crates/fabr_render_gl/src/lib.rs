//! Fabr's own OpenGL 3.3 core backend: directional shadow pass, instanced PBR/unlit/sprite mesh
//! pass into an HDR target, ACES tonemap post pass onto the default framebuffer.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::num::NonZeroU32;
use std::path::Path;

use fabr_asset::{ImageData, Material, MeshData, MeshVertex, ShaderKind};
use fabr_math::camera::rh::{proj::opengl, view::look_at_mat4};
use fabr_math::{Mat4, Vec3};
use glow::HasContext;
use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, GlProfile, Version};
use glutin::display::{Display, DisplayApiPreference};
use glutin::prelude::*;
use glutin::surface::{Surface, SurfaceAttributesBuilder, WindowSurface};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

const MESH_VERT: &str = include_str!("shaders/mesh.vert");
const PBR_FRAG: &str = include_str!("shaders/pbr.frag");
const UNLIT_FRAG: &str = include_str!("shaders/unlit.frag");
const SPRITE_FRAG: &str = include_str!("shaders/sprite.frag");
const SHADOW_FRAG: &str = include_str!("shaders/shadow.frag");
const POST_VERT: &str = include_str!("shaders/post.vert");
const POST_FRAG: &str = include_str!("shaders/post.frag");
const CLEAR_COLOR: [f32; 3] = [0.018, 0.02, 0.024];
const SHADOW_SIZE: u32 = 4096;

/// Built-in cube mesh key.
pub const MESH_CUBE: u64 = 1;
/// Built-in sphere mesh key.
pub const MESH_SPHERE: u64 = 2;
/// Built-in plane mesh key.
pub const MESH_PLANE: u64 = 3;
/// Built-in quad mesh key.
pub const MESH_QUAD: u64 = 4;

/// One instance to draw. `mesh` is a mesh key, built-in or uploaded via
/// [`GlRenderer::sync_mesh`]. Draws naming an unknown mesh key are skipped.
#[derive(Clone, Debug, PartialEq)]
pub struct GlDraw {
    pub mesh: u64,
    pub material: Material,
    pub model: Mat4,
}

/// View parameters for a frame; matrices use OpenGL NDC.
#[derive(Clone, Copy, Debug)]
pub struct GlCamera {
    pub view: Mat4,
    pub proj: Mat4,
    pub eye: [f32; 3],
}

/// Back-buffer readback in PNG row order (top row first).
#[derive(Clone, Debug)]
pub struct Capture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

struct PbrProgram {
    program: glow::Program,
    u_view_proj: Option<glow::UniformLocation>,
    u_base_color: Option<glow::UniformLocation>,
    u_metallic: Option<glow::UniformLocation>,
    u_roughness: Option<glow::UniformLocation>,
    u_light_dir: Option<glow::UniformLocation>,
    u_light_color: Option<glow::UniformLocation>,
    u_ambient: Option<glow::UniformLocation>,
    u_camera_pos: Option<glow::UniformLocation>,
    u_light_view_proj: Option<glow::UniformLocation>,
    u_base_map: Option<glow::UniformLocation>,
    u_shadow_map: Option<glow::UniformLocation>,
}

struct UnlitProgram {
    program: glow::Program,
    u_view_proj: Option<glow::UniformLocation>,
    u_base_color: Option<glow::UniformLocation>,
    u_base_map: Option<glow::UniformLocation>,
}

struct SpriteProgram {
    program: glow::Program,
    u_view_proj: Option<glow::UniformLocation>,
    u_base_color: Option<glow::UniformLocation>,
    u_base_map: Option<glow::UniformLocation>,
}

struct ShadowProgram {
    program: glow::Program,
    u_view_proj: Option<glow::UniformLocation>,
}

struct PostProgram {
    program: glow::Program,
    u_scene_color: Option<glow::UniformLocation>,
}

struct GpuMesh {
    vao: glow::VertexArray,
    vertex_buffer: glow::Buffer,
    index_buffer: glow::Buffer,
    index_count: i32,
}

struct SceneTarget {
    width: u32,
    height: u32,
    fbo: glow::Framebuffer,
    color: glow::Texture,
    depth: glow::Renderbuffer,
}

/// OpenGL renderer drawing the scene through an HDR target and tonemap post pass.
pub struct GlRenderer {
    gl: glow::Context,
    surface: Surface<WindowSurface>,
    context: glutin::context::PossiblyCurrentContext,
    info: String,
    pbr: PbrProgram,
    unlit: UnlitProgram,
    sprite: SpriteProgram,
    shadow: ShadowProgram,
    post: PostProgram,
    post_vao: glow::VertexArray,
    meshes: HashMap<u64, GpuMesh>,
    textures: HashMap<String, glow::Texture>,
    white_texture: glow::Texture,
    sampler_repeat: glow::Sampler,
    sampler_clamp: glow::Sampler,
    shadow_sampler: glow::Sampler,
    shadow_fbo: glow::Framebuffer,
    shadow_texture: glow::Texture,
    scene: SceneTarget,
    instance_buffer: glow::Buffer,
}

impl GlRenderer {
    /// Creates an OpenGL 3.3 core context on `window` and uploads the built-in primitive meshes.
    pub fn new<W>(window: &W, width: u32, height: u32) -> Result<Self, String>
    where
        W: HasDisplayHandle + HasWindowHandle,
    {
        let display_handle = window
            .display_handle()
            .map_err(|e| format!("display handle: {e}"))?
            .as_raw();
        let window_handle = window
            .window_handle()
            .map_err(|e| format!("window handle: {e}"))?
            .as_raw();
        let preference = DisplayApiPreference::GlxThenEgl(Box::new(
            winit::platform::x11::register_xlib_error_hook,
        ));
        let display = unsafe { Display::new(display_handle, preference) }
            .map_err(|e| format!("GL display: {e}"))?;

        let template = ConfigTemplateBuilder::new()
            .with_alpha_size(8)
            .with_depth_size(24)
            .with_api(glutin::config::Api::OPENGL)
            .build();
        let config = unsafe { display.find_configs(template) }
            .map_err(|e| format!("GL configs: {e}"))?
            .min_by_key(|config| (config.num_samples(), !config.hardware_accelerated()))
            .ok_or_else(|| "no OpenGL config".to_owned())?;

        let context_attributes = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .with_profile(GlProfile::Core)
            .build(Some(window_handle));
        let not_current = unsafe { display.create_context(&config, &context_attributes) }
            .map_err(|e| format!("GL context: {e}"))?;

        let size = |value: u32| NonZeroU32::new(value).unwrap_or(NonZeroU32::MIN);
        let surface_attributes = SurfaceAttributesBuilder::<WindowSurface>::new().build(
            window_handle,
            size(width),
            size(height),
        );
        let surface = unsafe { display.create_window_surface(&config, &surface_attributes) }
            .map_err(|e| format!("GL surface: {e}"))?;
        let context = not_current
            .make_current(&surface)
            .map_err(|e| format!("make current: {e}"))?;

        let gl = unsafe {
            glow::Context::from_loader_function_cstr(|name| display.get_proc_address(name))
        };

        let info = unsafe {
            format!(
                "{} {}",
                gl.get_parameter_string(glow::VENDOR),
                gl.get_parameter_string(glow::RENDERER)
            )
        };

        let pbr = PbrProgram::new(&gl)?;
        let unlit = UnlitProgram::new(&gl)?;
        let sprite = SpriteProgram::new(&gl)?;
        let shadow = ShadowProgram::new(&gl)?;
        let post = PostProgram::new(&gl)?;
        let post_vao =
            unsafe { gl.create_vertex_array() }.map_err(|e| format!("vertex array: {e}"))?;
        let instance_buffer = unsafe { gl.create_buffer() }.map_err(|e| format!("buffer: {e}"))?;
        let white_texture = white_texture(&gl)?;
        let sampler_repeat = make_sampler(&gl, false, glow::REPEAT)?;
        let sampler_clamp = make_sampler(&gl, false, glow::CLAMP_TO_EDGE)?;
        let shadow_sampler = make_sampler(&gl, true, glow::CLAMP_TO_BORDER)?;
        let (shadow_fbo, shadow_texture) = create_shadow_target(&gl)?;
        let scene = create_scene_target(&gl, width.max(1), height.max(1))?;

        let mut this = Self {
            gl,
            surface,
            context,
            info,
            pbr,
            unlit,
            sprite,
            shadow,
            post,
            post_vao,
            meshes: HashMap::new(),
            textures: HashMap::new(),
            white_texture,
            sampler_repeat,
            sampler_clamp,
            shadow_sampler,
            shadow_fbo,
            shadow_texture,
            scene,
            instance_buffer,
        };

        this.sync_mesh(MESH_CUBE, &fabr_asset::cube())?;
        this.sync_mesh(MESH_SPHERE, &fabr_asset::sphere(32, 20))?;
        this.sync_mesh(MESH_PLANE, &fabr_asset::plane(1.0))?;
        this.sync_mesh(MESH_QUAD, &fabr_asset::quad())?;

        unsafe {
            this.gl.enable(glow::DEPTH_TEST);
            this.gl.depth_func(glow::LESS);
            this.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
        }

        Ok(this)
    }

    /// GL vendor and renderer strings reported by the driver.
    pub fn renderer_info(&self) -> &str {
        &self.info
    }

    /// Uploads or replaces the mesh stored under `key`.
    pub fn sync_mesh(&mut self, key: u64, mesh: &MeshData) -> Result<(), String> {
        self.remove_mesh(key);
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            return Ok(());
        }
        let gpu_mesh = create_mesh(&self.gl, self.instance_buffer, mesh)?;
        self.meshes.insert(key, gpu_mesh);
        Ok(())
    }

    /// Deletes the mesh stored under `key`.
    pub fn remove_mesh(&mut self, key: u64) {
        if let Some(mesh) = self.meshes.remove(&key) {
            unsafe {
                self.gl.delete_vertex_array(mesh.vao);
                self.gl.delete_buffer(mesh.vertex_buffer);
                self.gl.delete_buffer(mesh.index_buffer);
            }
        }
    }

    /// Evicts every cached texture; they reload lazily on the next draw.
    pub fn clear_texture_cache(&mut self) {
        for (_, texture) in self.textures.drain() {
            unsafe { self.gl.delete_texture(texture) };
        }
    }

    /// Resizes the window surface, the GL viewport and the HDR scene target.
    pub fn resize(&mut self, width: u32, height: u32) {
        let (Some(width_nz), Some(height_nz)) = (NonZeroU32::new(width), NonZeroU32::new(height))
        else {
            return;
        };
        self.surface.resize(&self.context, width_nz, height_nz);
        unsafe {
            self.gl.viewport(0, 0, width as i32, height as i32);
        }
        let _ = self.ensure_target(width, height);
    }

    /// Blocks until all queued GL commands have completed.
    pub fn wait_idle(&self) {
        unsafe { self.gl.finish() };
    }

    /// Renders `draws` through the shadow and HDR passes, tonemaps onto the default framebuffer,
    /// swaps buffers, and optionally reads the back buffer before the swap.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        draws: &[GlDraw],
        camera: &GlCamera,
        light_dir: [f32; 3],
        light_color: [f32; 3],
        ambient: [f32; 3],
        width: u32,
        height: u32,
        capture: bool,
    ) -> Result<Option<Capture>, String> {
        let width = width.max(1);
        let height = height.max(1);
        self.ensure_target(width, height)?;

        let batches = plan_batches(draws);
        let view_proj = (camera.proj * camera.view).to_cols_array();
        let light_view_proj = light_view_proj(light_dir);

        self.shadow_pass(&batches, &light_view_proj);
        self.scene_pass(
            &batches,
            camera,
            &view_proj,
            light_dir,
            light_color,
            ambient,
            &light_view_proj,
            width,
            height,
        );
        self.post_pass(width, height);

        let capture = if capture {
            Some(self.read_capture(width, height)?)
        } else {
            None
        };
        self.surface
            .swap_buffers(&self.context)
            .map_err(|e| format!("swap buffers: {e}"))?;
        Ok(capture)
    }

    fn shadow_pass(&mut self, batches: &[Batch], light_view_proj: &Mat4) {
        let matrix = light_view_proj.to_cols_array();
        unsafe {
            self.gl
                .bind_framebuffer(glow::FRAMEBUFFER, Some(self.shadow_fbo));
            self.gl
                .viewport(0, 0, SHADOW_SIZE as i32, SHADOW_SIZE as i32);
            self.gl.enable(glow::DEPTH_TEST);
            self.gl.depth_func(glow::LESS);
            self.gl.depth_mask(true);
            self.gl.disable(glow::BLEND);
            self.gl.enable(glow::POLYGON_OFFSET_FILL);
            self.gl.polygon_offset(1.25, 1.75);
            self.gl.clear_depth_f32(1.0);
            self.gl.clear(glow::DEPTH_BUFFER_BIT);
            self.gl.use_program(Some(self.shadow.program));
            self.gl
                .uniform_matrix_4_f32_slice(self.shadow.u_view_proj.as_ref(), false, &matrix);
        }
        for batch in batches {
            if batch.material.shader == ShaderKind::Sprite {
                continue;
            }
            let Some(mesh) = self.meshes.get(&batch.mesh) else {
                continue;
            };
            unsafe {
                self.gl.bind_vertex_array(Some(mesh.vao));
                self.upload_instances(&batch.models);
                self.gl.draw_elements_instanced(
                    glow::TRIANGLES,
                    mesh.index_count,
                    glow::UNSIGNED_INT,
                    0,
                    batch.models.len() as i32,
                );
            }
        }
        unsafe { self.gl.disable(glow::POLYGON_OFFSET_FILL) };
    }

    #[allow(clippy::too_many_arguments)]
    fn scene_pass(
        &mut self,
        batches: &[Batch],
        camera: &GlCamera,
        view_proj: &[f32; 16],
        light_dir: [f32; 3],
        light_color: [f32; 3],
        ambient: [f32; 3],
        light_view_proj: &Mat4,
        width: u32,
        height: u32,
    ) {
        unsafe {
            self.gl
                .bind_framebuffer(glow::FRAMEBUFFER, Some(self.scene.fbo));
            self.gl.viewport(0, 0, width as i32, height as i32);
            self.gl.enable(glow::DEPTH_TEST);
            self.gl.depth_func(glow::LESS);
            self.gl.depth_mask(true);
            self.gl.disable(glow::BLEND);
            self.gl
                .clear_color(CLEAR_COLOR[0], CLEAR_COLOR[1], CLEAR_COLOR[2], 1.0);
            self.gl
                .clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            self.gl.bind_sampler(1, Some(self.shadow_sampler));
            self.gl.active_texture(glow::TEXTURE1);
            self.gl
                .bind_texture(glow::TEXTURE_2D, Some(self.shadow_texture));
        }
        let light_matrix = light_view_proj.to_cols_array();
        for batch in batches {
            if batch.material.shader == ShaderKind::Sprite {
                continue;
            }
            let Some(mesh) = self.meshes.get(&batch.mesh) else {
                continue;
            };
            let (vao, index_count) = (mesh.vao, mesh.index_count);
            let texture = self.resolve_texture(batch.material.texture.as_deref());
            unsafe {
                self.gl.bind_vertex_array(Some(vao));
                self.upload_instances(&batch.models);
                self.gl.active_texture(glow::TEXTURE0);
                self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                self.gl.bind_sampler(0, Some(self.sampler_repeat));
                match batch.material.shader {
                    ShaderKind::Pbr => {
                        let pbr = &self.pbr;
                        self.gl.use_program(Some(pbr.program));
                        self.gl.uniform_matrix_4_f32_slice(
                            pbr.u_view_proj.as_ref(),
                            false,
                            view_proj,
                        );
                        self.gl.uniform_4_f32(
                            pbr.u_base_color.as_ref(),
                            batch.material.base_color[0],
                            batch.material.base_color[1],
                            batch.material.base_color[2],
                            batch.material.base_color[3],
                        );
                        self.gl
                            .uniform_1_f32(pbr.u_metallic.as_ref(), batch.material.metallic);
                        self.gl
                            .uniform_1_f32(pbr.u_roughness.as_ref(), batch.material.roughness);
                        self.gl.uniform_3_f32(
                            pbr.u_light_dir.as_ref(),
                            light_dir[0],
                            light_dir[1],
                            light_dir[2],
                        );
                        self.gl.uniform_3_f32(
                            pbr.u_light_color.as_ref(),
                            light_color[0],
                            light_color[1],
                            light_color[2],
                        );
                        self.gl.uniform_3_f32(
                            pbr.u_ambient.as_ref(),
                            ambient[0],
                            ambient[1],
                            ambient[2],
                        );
                        self.gl.uniform_3_f32(
                            pbr.u_camera_pos.as_ref(),
                            camera.eye[0],
                            camera.eye[1],
                            camera.eye[2],
                        );
                        self.gl.uniform_matrix_4_f32_slice(
                            pbr.u_light_view_proj.as_ref(),
                            false,
                            &light_matrix,
                        );
                        self.gl.uniform_1_i32(pbr.u_base_map.as_ref(), 0);
                        self.gl.uniform_1_i32(pbr.u_shadow_map.as_ref(), 1);
                    }
                    ShaderKind::Unlit | ShaderKind::Sprite => {
                        let unlit = &self.unlit;
                        self.gl.use_program(Some(unlit.program));
                        self.gl.uniform_matrix_4_f32_slice(
                            unlit.u_view_proj.as_ref(),
                            false,
                            view_proj,
                        );
                        self.gl.uniform_4_f32(
                            unlit.u_base_color.as_ref(),
                            batch.material.base_color[0],
                            batch.material.base_color[1],
                            batch.material.base_color[2],
                            batch.material.base_color[3],
                        );
                        self.gl.uniform_1_i32(unlit.u_base_map.as_ref(), 0);
                    }
                }
                self.gl.draw_elements_instanced(
                    glow::TRIANGLES,
                    index_count,
                    glow::UNSIGNED_INT,
                    0,
                    batch.models.len() as i32,
                );
            }
        }

        let has_sprites = batches
            .iter()
            .any(|batch| batch.material.shader == ShaderKind::Sprite);
        if has_sprites {
            unsafe {
                self.gl.enable(glow::BLEND);
                self.gl
                    .blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                self.gl.depth_mask(false);
                self.gl.depth_func(glow::LEQUAL);
            }
            for batch in batches {
                if batch.material.shader != ShaderKind::Sprite {
                    continue;
                }
                let Some(mesh) = self.meshes.get(&batch.mesh) else {
                    continue;
                };
                let (vao, index_count) = (mesh.vao, mesh.index_count);
                let texture = self.resolve_texture(batch.material.texture.as_deref());
                unsafe {
                    self.gl.bind_vertex_array(Some(vao));
                    self.upload_instances(&batch.models);
                    self.gl.active_texture(glow::TEXTURE0);
                    self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                    self.gl.bind_sampler(0, Some(self.sampler_clamp));
                    self.gl.use_program(Some(self.sprite.program));
                    self.gl.uniform_matrix_4_f32_slice(
                        self.sprite.u_view_proj.as_ref(),
                        false,
                        view_proj,
                    );
                    self.gl.uniform_4_f32(
                        self.sprite.u_base_color.as_ref(),
                        batch.material.base_color[0],
                        batch.material.base_color[1],
                        batch.material.base_color[2],
                        batch.material.base_color[3],
                    );
                    self.gl.uniform_1_i32(self.sprite.u_base_map.as_ref(), 0);
                    self.gl.draw_elements_instanced(
                        glow::TRIANGLES,
                        index_count,
                        glow::UNSIGNED_INT,
                        0,
                        batch.models.len() as i32,
                    );
                }
            }
            unsafe {
                self.gl.depth_mask(true);
                self.gl.disable(glow::BLEND);
                self.gl.depth_func(glow::LESS);
            }
        }
    }

    fn post_pass(&mut self, width: u32, height: u32) {
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            self.gl.viewport(0, 0, width as i32, height as i32);
            self.gl.disable(glow::DEPTH_TEST);
            self.gl.disable(glow::BLEND);
            self.gl.clear_color(0.0, 0.0, 0.0, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
            self.gl.use_program(Some(self.post.program));
            self.gl.bind_vertex_array(Some(self.post_vao));
            self.gl.active_texture(glow::TEXTURE0);
            self.gl
                .bind_texture(glow::TEXTURE_2D, Some(self.scene.color));
            self.gl.bind_sampler(0, Some(self.sampler_clamp));
            self.gl.uniform_1_i32(self.post.u_scene_color.as_ref(), 0);
            self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
            self.gl.bind_vertex_array(None);
            self.gl.enable(glow::DEPTH_TEST);
        }
    }

    fn upload_instances(&self, models: &[Mat4]) {
        unsafe {
            self.gl
                .bind_buffer(glow::ARRAY_BUFFER, Some(self.instance_buffer));
            self.gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(models),
                glow::STREAM_DRAW,
            );
        }
    }

    fn resolve_texture(&mut self, path: Option<&str>) -> glow::Texture {
        let Some(path) = texture_path(path) else {
            return self.white_texture;
        };
        if let Some(&texture) = self.textures.get(path) {
            return texture;
        }
        let Ok(image) = fabr_asset::load_png(Path::new(path)) else {
            return self.white_texture;
        };
        let Ok(texture) = upload_texture(&self.gl, &image) else {
            return self.white_texture;
        };
        self.textures.insert(path.to_owned(), texture);
        texture
    }

    fn ensure_target(&mut self, width: u32, height: u32) -> Result<(), String> {
        if self.scene.width == width && self.scene.height == height {
            return Ok(());
        }
        let target = create_scene_target(&self.gl, width, height)?;
        let old = std::mem::replace(&mut self.scene, target);
        unsafe {
            self.gl.delete_framebuffer(old.fbo);
            self.gl.delete_texture(old.color);
            self.gl.delete_renderbuffer(old.depth);
        }
        Ok(())
    }

    fn read_capture(&self, width: u32, height: u32) -> Result<Capture, String> {
        let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
        unsafe {
            self.gl.read_buffer(glow::BACK);
            self.gl.read_pixels(
                0,
                0,
                width as i32,
                height as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(rgba.as_mut_slice())),
            );
        }
        flip_rows(&mut rgba, width, height);
        Ok(Capture {
            width,
            height,
            rgba,
        })
    }
}

impl PbrProgram {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let program = link_program(gl, MESH_VERT, PBR_FRAG)?;
        let location = |name| unsafe { gl.get_uniform_location(program, name) };
        Ok(Self {
            program,
            u_view_proj: location("u_view_proj"),
            u_base_color: location("u_base_color"),
            u_metallic: location("u_metallic"),
            u_roughness: location("u_roughness"),
            u_light_dir: location("u_light_dir"),
            u_light_color: location("u_light_color"),
            u_ambient: location("u_ambient"),
            u_camera_pos: location("u_camera_pos"),
            u_light_view_proj: location("u_light_view_proj"),
            u_base_map: location("u_base_map"),
            u_shadow_map: location("u_shadow_map"),
        })
    }
}

impl UnlitProgram {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let program = link_program(gl, MESH_VERT, UNLIT_FRAG)?;
        let location = |name| unsafe { gl.get_uniform_location(program, name) };
        Ok(Self {
            program,
            u_view_proj: location("u_view_proj"),
            u_base_color: location("u_base_color"),
            u_base_map: location("u_base_map"),
        })
    }
}

impl SpriteProgram {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let program = link_program(gl, MESH_VERT, SPRITE_FRAG)?;
        let location = |name| unsafe { gl.get_uniform_location(program, name) };
        Ok(Self {
            program,
            u_view_proj: location("u_view_proj"),
            u_base_color: location("u_base_color"),
            u_base_map: location("u_base_map"),
        })
    }
}

impl ShadowProgram {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let program = link_program(gl, MESH_VERT, SHADOW_FRAG)?;
        let location = |name| unsafe { gl.get_uniform_location(program, name) };
        Ok(Self {
            program,
            u_view_proj: location("u_view_proj"),
        })
    }
}

impl PostProgram {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let program = link_program(gl, POST_VERT, POST_FRAG)?;
        let location = |name| unsafe { gl.get_uniform_location(program, name) };
        Ok(Self {
            program,
            u_scene_color: location("u_scene_color"),
        })
    }
}

fn white_texture(gl: &glow::Context) -> Result<glow::Texture, String> {
    upload_texture(
        gl,
        &ImageData {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        },
    )
}

fn upload_texture(gl: &glow::Context, image: &ImageData) -> Result<glow::Texture, String> {
    let texture = unsafe { gl.create_texture() }.map_err(|e| format!("texture: {e}"))?;
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            image.width as i32,
            image.height as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&image.rgba)),
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
        gl.bind_texture(glow::TEXTURE_2D, None);
    }
    Ok(texture)
}

fn make_sampler(gl: &glow::Context, nearest: bool, wrap: u32) -> Result<glow::Sampler, String> {
    let sampler = unsafe { gl.create_sampler() }.map_err(|e| format!("sampler: {e}"))?;
    let filter = if nearest { glow::NEAREST } else { glow::LINEAR };
    unsafe {
        gl.sampler_parameter_i32(sampler, glow::TEXTURE_MIN_FILTER, filter as i32);
        gl.sampler_parameter_i32(sampler, glow::TEXTURE_MAG_FILTER, filter as i32);
        gl.sampler_parameter_i32(sampler, glow::TEXTURE_WRAP_S, wrap as i32);
        gl.sampler_parameter_i32(sampler, glow::TEXTURE_WRAP_T, wrap as i32);
        if wrap == glow::CLAMP_TO_BORDER {
            gl.sampler_parameter_f32_slice(
                sampler,
                glow::TEXTURE_BORDER_COLOR,
                &[1.0, 1.0, 1.0, 1.0],
            );
        }
    }
    Ok(sampler)
}

fn create_shadow_target(gl: &glow::Context) -> Result<(glow::Framebuffer, glow::Texture), String> {
    let texture = unsafe { gl.create_texture() }.map_err(|e| format!("shadow texture: {e}"))?;
    let fbo = unsafe { gl.create_framebuffer() }.map_err(|e| format!("shadow fbo: {e}"))?;
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::DEPTH_COMPONENT24 as i32,
            SHADOW_SIZE as i32,
            SHADOW_SIZE as i32,
            0,
            glow::DEPTH_COMPONENT,
            glow::FLOAT,
            glow::PixelUnpackData::Slice(None),
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::NEAREST as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::NEAREST as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_S,
            glow::CLAMP_TO_BORDER as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_T,
            glow::CLAMP_TO_BORDER as i32,
        );
        gl.bind_texture(glow::TEXTURE_2D, None);

        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::DEPTH_ATTACHMENT,
            glow::TEXTURE_2D,
            Some(texture),
            0,
        );
        gl.draw_buffer(glow::NONE);
        gl.read_buffer(glow::NONE);
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        if status != glow::FRAMEBUFFER_COMPLETE {
            return Err(format!("shadow framebuffer incomplete: 0x{status:x}"));
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    }
    Ok((fbo, texture))
}

fn create_scene_target(gl: &glow::Context, width: u32, height: u32) -> Result<SceneTarget, String> {
    let color = unsafe { gl.create_texture() }.map_err(|e| format!("scene texture: {e}"))?;
    let depth = unsafe { gl.create_renderbuffer() }.map_err(|e| format!("scene depth: {e}"))?;
    let fbo = unsafe { gl.create_framebuffer() }.map_err(|e| format!("scene fbo: {e}"))?;
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(color));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA16F as i32,
            width as i32,
            height as i32,
            0,
            glow::RGBA,
            glow::FLOAT,
            glow::PixelUnpackData::Slice(None),
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_S,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_T,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.bind_texture(glow::TEXTURE_2D, None);

        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
        gl.renderbuffer_storage(
            glow::RENDERBUFFER,
            glow::DEPTH_COMPONENT24,
            width as i32,
            height as i32,
        );
        gl.bind_renderbuffer(glow::RENDERBUFFER, None);

        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(color),
            0,
        );
        gl.framebuffer_renderbuffer(
            glow::FRAMEBUFFER,
            glow::DEPTH_ATTACHMENT,
            glow::RENDERBUFFER,
            Some(depth),
        );
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        if status != glow::FRAMEBUFFER_COMPLETE {
            return Err(format!("scene framebuffer incomplete: 0x{status:x}"));
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    }
    Ok(SceneTarget {
        width,
        height,
        fbo,
        color,
        depth,
    })
}

fn create_mesh(
    gl: &glow::Context,
    instance_buffer: glow::Buffer,
    mesh: &MeshData,
) -> Result<GpuMesh, String> {
    let vao = unsafe { gl.create_vertex_array() }.map_err(|e| format!("vertex array: {e}"))?;
    let vertex_buffer = unsafe { gl.create_buffer() }.map_err(|e| format!("buffer: {e}"))?;
    let index_buffer = unsafe { gl.create_buffer() }.map_err(|e| format!("buffer: {e}"))?;
    let stride = std::mem::size_of::<MeshVertex>() as i32;
    unsafe {
        gl.bind_vertex_array(Some(vao));

        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertex_buffer));
        gl.buffer_data_u8_slice(
            glow::ARRAY_BUFFER,
            bytemuck::cast_slice(&mesh.vertices),
            glow::STATIC_DRAW,
        );
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, stride, 24);

        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(index_buffer));
        gl.buffer_data_u8_slice(
            glow::ELEMENT_ARRAY_BUFFER,
            bytemuck::cast_slice(&mesh.indices),
            glow::STATIC_DRAW,
        );

        gl.bind_buffer(glow::ARRAY_BUFFER, Some(instance_buffer));
        let instance_stride = (std::mem::size_of::<Mat4>()) as i32;
        for column in 0..4u32 {
            let location = 3 + column;
            gl.enable_vertex_attrib_array(location);
            gl.vertex_attrib_pointer_f32(
                location,
                4,
                glow::FLOAT,
                false,
                instance_stride,
                (column * 16) as i32,
            );
            gl.vertex_attrib_divisor(location, 1);
        }

        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
    }
    Ok(GpuMesh {
        vao,
        vertex_buffer,
        index_buffer,
        index_count: mesh.indices.len() as i32,
    })
}

fn compile_shader(gl: &glow::Context, kind: u32, source: &str) -> Result<glow::Shader, String> {
    unsafe {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(shader, source);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            return Err(format!("shader compile: {log}"));
        }
        Ok(shader)
    }
}

fn link_program(
    gl: &glow::Context,
    vertex_source: &str,
    fragment_source: &str,
) -> Result<glow::Program, String> {
    let vertex = compile_shader(gl, glow::VERTEX_SHADER, vertex_source)?;
    let fragment = match compile_shader(gl, glow::FRAGMENT_SHADER, fragment_source) {
        Ok(shader) => shader,
        Err(err) => {
            unsafe { gl.delete_shader(vertex) };
            return Err(err);
        }
    };
    unsafe {
        let program = gl.create_program()?;
        gl.attach_shader(program, vertex);
        gl.attach_shader(program, fragment);
        gl.link_program(program);
        gl.delete_shader(vertex);
        gl.delete_shader(fragment);
        if !gl.get_program_link_status(program) {
            let log = gl.get_program_info_log(program);
            gl.delete_program(program);
            return Err(format!("program link: {log}"));
        }
        Ok(program)
    }
}

fn light_view_proj(light_dir: [f32; 3]) -> Mat4 {
    let dir = Vec3::from_array(light_dir).normalize_or_zero();
    let dir = if dir == Vec3::ZERO {
        Vec3::new(0.0, -1.0, 0.0)
    } else {
        dir
    };
    let eye = -dir * 70.0;
    let up = if dir.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
    let view = look_at_mat4(eye, Vec3::ZERO, up);
    let proj = opengl::orthographic(-30.0, 30.0, -30.0, 30.0, 1.0, 150.0);
    proj * view
}

#[derive(Clone, Debug)]
struct Batch {
    mesh: u64,
    material: Material,
    models: Vec<Mat4>,
}

fn texture_path(path: Option<&str>) -> Option<&str> {
    path.filter(|path| !path.is_empty())
}

fn push_batch(
    slots: &mut HashMap<(u64, Material), usize>,
    batches: &mut Vec<Batch>,
    draw: &GlDraw,
) {
    let key = (draw.mesh, draw.material.clone());
    match slots.entry(key) {
        Entry::Occupied(entry) => batches[*entry.get()].models.push(draw.model),
        Entry::Vacant(entry) => {
            let key = entry.key().clone();
            entry.insert(batches.len());
            batches.push(Batch {
                mesh: key.0,
                material: key.1,
                models: vec![draw.model],
            });
        }
    }
}

fn plan_batches(draws: &[GlDraw]) -> Vec<Batch> {
    let mut opaque_slots: HashMap<(u64, Material), usize> = HashMap::new();
    let mut sprite_slots: HashMap<(u64, Material), usize> = HashMap::new();
    let mut opaque: Vec<Batch> = Vec::new();
    let mut sprites: Vec<Batch> = Vec::new();
    for draw in draws {
        if draw.material.shader == ShaderKind::Sprite {
            push_batch(&mut sprite_slots, &mut sprites, draw);
        } else {
            push_batch(&mut opaque_slots, &mut opaque, draw);
        }
    }
    opaque.extend(sprites);
    opaque
}

fn flip_rows(rgba: &mut [u8], width: u32, height: u32) {
    let row = width as usize * 4;
    let height = height as usize;
    for y in 0..height / 2 {
        let (top, bottom) = rgba.split_at_mut((height - 1 - y) * row);
        top[y * row..y * row + row].swap_with_slice(&mut bottom[..row]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fabr_asset::ShaderKind;

    fn material(base_color: [f32; 4], shader: ShaderKind) -> Material {
        Material {
            shader,
            base_color,
            ..Material::default()
        }
    }

    fn draw(mesh: u64, material: &Material, x: f32) -> GlDraw {
        GlDraw {
            mesh,
            material: material.clone(),
            model: Mat4::from_translation(fabr_math::Vec3::new(x, 0.0, 0.0)),
        }
    }

    #[test]
    fn batches_group_identical_mesh_and_material() {
        let mat = material([0.82, 0.80, 0.76, 1.0], ShaderKind::Pbr);
        let draws = vec![
            draw(MESH_CUBE, &mat, 0.0),
            draw(MESH_CUBE, &mat, 1.0),
            draw(MESH_CUBE, &mat, 2.0),
        ];
        let batches = plan_batches(&draws);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].mesh, MESH_CUBE);
        assert_eq!(batches[0].models.len(), 3);
        assert_eq!(batches[0].models[2].w_axis.x, 2.0);
    }

    #[test]
    fn batches_split_on_mesh_shader_and_material() {
        let pbr = material([0.82, 0.80, 0.76, 1.0], ShaderKind::Pbr);
        let unlit = material([0.82, 0.80, 0.76, 1.0], ShaderKind::Unlit);
        let red = material([1.0, 0.0, 0.0, 1.0], ShaderKind::Pbr);
        let draws = vec![
            draw(MESH_CUBE, &pbr, 0.0),
            draw(MESH_SPHERE, &pbr, 1.0),
            draw(MESH_CUBE, &red, 2.0),
            draw(MESH_CUBE, &unlit, 3.0),
            draw(MESH_CUBE, &pbr, 4.0),
        ];
        let batches = plan_batches(&draws);
        assert_eq!(batches.len(), 4);
        assert_eq!(
            batches
                .iter()
                .map(|batch| (
                    batch.mesh,
                    batch.material.base_color,
                    batch.material.shader,
                    batch.models.len()
                ))
                .collect::<Vec<_>>(),
            vec![
                (MESH_CUBE, pbr.base_color, ShaderKind::Pbr, 2),
                (MESH_SPHERE, pbr.base_color, ShaderKind::Pbr, 1),
                (MESH_CUBE, red.base_color, ShaderKind::Pbr, 1),
                (MESH_CUBE, unlit.base_color, ShaderKind::Unlit, 1),
            ]
        );
    }

    #[test]
    fn sprite_batches_sort_after_opaque_batches() {
        let pbr = material([0.82, 0.80, 0.76, 1.0], ShaderKind::Pbr);
        let sprite = material([1.0, 1.0, 1.0, 0.5], ShaderKind::Sprite);
        let draws = vec![
            draw(MESH_QUAD, &sprite, 0.0),
            draw(MESH_CUBE, &pbr, 1.0),
            draw(MESH_QUAD, &sprite, 2.0),
            draw(MESH_CUBE, &pbr, 3.0),
        ];
        let batches = plan_batches(&draws);
        assert_eq!(
            batches
                .iter()
                .map(|batch| (batch.mesh, batch.material.shader, batch.models.len()))
                .collect::<Vec<_>>(),
            vec![
                (MESH_CUBE, ShaderKind::Pbr, 2),
                (MESH_QUAD, ShaderKind::Sprite, 2),
            ]
        );
    }

    #[test]
    fn texture_path_skips_empty_values() {
        assert_eq!(texture_path(None), None);
        assert_eq!(texture_path(Some("")), None);
        assert_eq!(
            texture_path(Some("assets/textures/checker.png")),
            Some("assets/textures/checker.png")
        );
    }

    #[test]
    fn light_view_proj_keeps_origin_inside_clip_volume() {
        for dir in [
            [0.0, -1.0, 0.0],
            [0.3, -0.5, 0.2],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
        ] {
            let clip = light_view_proj(dir) * fabr_math::Vec4::new(0.0, 0.0, 0.0, 1.0);
            assert!(clip.w > 0.0);
            let ndc = clip.truncate() / clip.w;
            assert!(ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0, "{ndc:?}");
            assert!(ndc.z.abs() <= 1.0, "{ndc:?}");
        }
    }

    #[test]
    fn flip_rows_reverses_row_order() {
        let mut rgba: Vec<u8> = (0..2 * 3 * 4).map(|i| i as u8).collect();
        flip_rows(&mut rgba, 3, 2);
        let row = 3 * 4;
        assert_eq!(
            &rgba[..row],
            &(row as u8..(2 * row) as u8).collect::<Vec<_>>()[..]
        );
        assert_eq!(&rgba[row..], &(0..row as u8).collect::<Vec<_>>()[..]);

        let mut odd: Vec<u8> = (0..3 * 3 * 4).map(|i| i as u8).collect();
        let original = odd.clone();
        let height = 3u32;
        let row = 3 * 4;
        flip_rows(&mut odd, 3, height);
        assert_eq!(&odd[..row], &original[2 * row..]);
        assert_eq!(&odd[row..2 * row], &original[row..2 * row]);
        assert_eq!(&odd[2 * row..], &original[..row]);
    }

    #[test]
    fn mesh_keys_match_render_constants() {
        assert_eq!(
            [MESH_CUBE, MESH_SPHERE, MESH_PLANE, MESH_QUAD],
            [1, 2, 3, 4]
        );
    }
}
