//! Fabr's own OpenGL 3.3 core backend: instanced PBR + unlit mesh pass on the default framebuffer.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::num::NonZeroU32;

use fabr_asset::{Material, MeshData, MeshVertex, ShaderKind};
use fabr_math::Mat4;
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
const CLEAR_COLOR: [f32; 3] = [0.043, 0.045, 0.05];

/// Built-in primitive mesh kinds the GL backend can draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlMesh {
    Cube,
    Sphere,
    Plane,
    Quad,
}

impl GlMesh {
    fn index(self) -> usize {
        match self {
            GlMesh::Cube => 0,
            GlMesh::Sphere => 1,
            GlMesh::Plane => 2,
            GlMesh::Quad => 3,
        }
    }
}

/// One instance to draw. `material.texture` is ignored: the surface is shaded as if it sampled a
/// white texture, so only `base_color`, `metallic`, `roughness` and `shader` take effect.
#[derive(Clone, Debug, PartialEq)]
pub struct GlDraw {
    pub mesh: GlMesh,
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
}

struct UnlitProgram {
    program: glow::Program,
    u_view_proj: Option<glow::UniformLocation>,
    u_base_color: Option<glow::UniformLocation>,
}

struct GpuMesh {
    vao: glow::VertexArray,
    _vertex_buffer: glow::Buffer,
    _index_buffer: glow::Buffer,
    index_count: i32,
}

/// OpenGL renderer drawing into the window's default framebuffer.
pub struct GlRenderer {
    gl: glow::Context,
    surface: Surface<WindowSurface>,
    context: glutin::context::PossiblyCurrentContext,
    info: String,
    pbr: PbrProgram,
    unlit: UnlitProgram,
    meshes: [GpuMesh; 4],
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

        let instance_buffer = unsafe { gl.create_buffer() }.map_err(|e| format!("buffer: {e}"))?;
        let meshes = [
            create_mesh(&gl, instance_buffer, &fabr_asset::cube())?,
            create_mesh(&gl, instance_buffer, &fabr_asset::sphere(32, 20))?,
            create_mesh(&gl, instance_buffer, &fabr_asset::plane(1.0))?,
            create_mesh(&gl, instance_buffer, &fabr_asset::quad())?,
        ];

        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
        }

        Ok(Self {
            gl,
            surface,
            context,
            info,
            pbr,
            unlit,
            meshes,
            instance_buffer,
        })
    }

    /// GL vendor and renderer strings reported by the driver.
    pub fn renderer_info(&self) -> &str {
        &self.info
    }

    /// Resizes the window surface and the GL viewport.
    pub fn resize(&mut self, width: u32, height: u32) {
        let (Some(width_nz), Some(height_nz)) = (NonZeroU32::new(width), NonZeroU32::new(height))
        else {
            return;
        };
        self.surface.resize(&self.context, width_nz, height_nz);
        unsafe {
            self.gl.viewport(0, 0, width as i32, height as i32);
        }
    }

    /// Blocks until all queued GL commands have completed.
    pub fn wait_idle(&self) {
        unsafe { self.gl.finish() };
    }

    /// Renders `draws` into the default framebuffer, swaps buffers, and optionally reads the back
    /// buffer before the swap.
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
        unsafe {
            self.gl.viewport(0, 0, width as i32, height as i32);
            self.gl
                .clear_color(CLEAR_COLOR[0], CLEAR_COLOR[1], CLEAR_COLOR[2], 1.0);
            self.gl
                .clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        }

        let view_proj = (camera.proj * camera.view).to_cols_array();
        for (mesh, material, models) in plan_batches(draws) {
            let gpu_mesh = &self.meshes[mesh.index()];
            let instances = models.len() as i32;
            if instances == 0 {
                continue;
            }
            unsafe {
                self.gl.bind_vertex_array(Some(gpu_mesh.vao));
                self.gl
                    .bind_buffer(glow::ARRAY_BUFFER, Some(self.instance_buffer));
                self.gl.buffer_data_u8_slice(
                    glow::ARRAY_BUFFER,
                    bytemuck::cast_slice(&models),
                    glow::STREAM_DRAW,
                );
                match material.shader {
                    ShaderKind::Pbr => {
                        let pbr = &self.pbr;
                        self.gl.use_program(Some(pbr.program));
                        self.gl.uniform_matrix_4_f32_slice(
                            pbr.u_view_proj.as_ref(),
                            false,
                            &view_proj,
                        );
                        self.gl.uniform_4_f32(
                            pbr.u_base_color.as_ref(),
                            material.base_color[0],
                            material.base_color[1],
                            material.base_color[2],
                            material.base_color[3],
                        );
                        self.gl
                            .uniform_1_f32(pbr.u_metallic.as_ref(), material.metallic);
                        self.gl
                            .uniform_1_f32(pbr.u_roughness.as_ref(), material.roughness);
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
                    }
                    ShaderKind::Unlit | ShaderKind::Sprite => {
                        let unlit = &self.unlit;
                        self.gl.use_program(Some(unlit.program));
                        self.gl.uniform_matrix_4_f32_slice(
                            unlit.u_view_proj.as_ref(),
                            false,
                            &view_proj,
                        );
                        self.gl.uniform_4_f32(
                            unlit.u_base_color.as_ref(),
                            material.base_color[0],
                            material.base_color[1],
                            material.base_color[2],
                            material.base_color[3],
                        );
                    }
                }
                self.gl.draw_elements_instanced(
                    glow::TRIANGLES,
                    gpu_mesh.index_count,
                    glow::UNSIGNED_INT,
                    0,
                    instances,
                );
            }
        }
        unsafe { self.gl.bind_vertex_array(None) };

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
        })
    }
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
        _vertex_buffer: vertex_buffer,
        _index_buffer: index_buffer,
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

type Batch = (GlMesh, Material, Vec<Mat4>);

fn plan_batches(draws: &[GlDraw]) -> Vec<Batch> {
    let mut slots: HashMap<(GlMesh, Material), usize> = HashMap::new();
    let mut batches: Vec<Batch> = Vec::new();
    for draw in draws {
        let key = (draw.mesh, draw.material.clone());
        match slots.entry(key) {
            Entry::Occupied(entry) => batches[*entry.get()].2.push(draw.model),
            Entry::Vacant(entry) => {
                let key = entry.key().clone();
                entry.insert(batches.len());
                batches.push((key.0, key.1, vec![draw.model]));
            }
        }
    }
    batches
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

    fn draw(mesh: GlMesh, material: &Material, x: f32) -> GlDraw {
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
            draw(GlMesh::Cube, &mat, 0.0),
            draw(GlMesh::Cube, &mat, 1.0),
            draw(GlMesh::Cube, &mat, 2.0),
        ];
        let batches = plan_batches(&draws);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].0, GlMesh::Cube);
        assert_eq!(batches[0].2.len(), 3);
        assert_eq!(batches[0].2[2].w_axis.x, 2.0);
    }

    #[test]
    fn batches_split_on_mesh_shader_and_material() {
        let pbr = material([0.82, 0.80, 0.76, 1.0], ShaderKind::Pbr);
        let unlit = material([0.82, 0.80, 0.76, 1.0], ShaderKind::Unlit);
        let red = material([1.0, 0.0, 0.0, 1.0], ShaderKind::Pbr);
        let draws = vec![
            draw(GlMesh::Cube, &pbr, 0.0),
            draw(GlMesh::Sphere, &pbr, 1.0),
            draw(GlMesh::Cube, &red, 2.0),
            draw(GlMesh::Cube, &unlit, 3.0),
            draw(GlMesh::Cube, &pbr, 4.0),
        ];
        let batches = plan_batches(&draws);
        assert_eq!(batches.len(), 4);
        assert_eq!(
            batches
                .iter()
                .map(|(mesh, material, models)| (
                    *mesh,
                    material.base_color,
                    material.shader,
                    models.len()
                ))
                .collect::<Vec<_>>(),
            vec![
                (GlMesh::Cube, pbr.base_color, ShaderKind::Pbr, 2),
                (GlMesh::Sphere, pbr.base_color, ShaderKind::Pbr, 1),
                (GlMesh::Cube, red.base_color, ShaderKind::Pbr, 1),
                (GlMesh::Cube, unlit.base_color, ShaderKind::Unlit, 1),
            ]
        );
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
    fn mesh_kinds_map_to_distinct_slots() {
        let indices = [
            GlMesh::Cube.index(),
            GlMesh::Sphere.index(),
            GlMesh::Plane.index(),
        ];
        assert_eq!(indices, [0, 1, 2]);
    }
}
