//! Offscreen viewport target and the lit mesh pass (PBR + unlit pipelines).

use std::collections::HashMap;

use ash::vk;
use fabr_asset::{Material, MeshData, ShaderKind};
use fabr_math::camera::rh::{proj::vulkan, view::look_at_mat4};
use fabr_math::{Mat4, Vec3, Vec4};

use crate::gpu::{GpuBuffer, VkCore, cmd_image_barrier};

pub const COLOR_FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
pub const HDR_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
pub const DEPTH_FORMAT: vk::Format = vk::Format::D32_SFLOAT;
const SHADOW_SIZE: u32 = 4096;
const SHADOW_FORMAT: vk::Format = vk::Format::D32_SFLOAT;

pub const MESH_CUBE: u64 = 1;
pub const MESH_SPHERE: u64 = 2;
pub const MESH_PLANE: u64 = 3;
pub const MESH_QUAD: u64 = 4;
pub const TEXTURE_WHITE: u64 = 1;
pub const MATERIAL_DEFAULT: u64 = 1;

const MAX_SETS: u32 = 16384;
const CAMERA_EYE: Vec3 = Vec3::new(1.9, 1.35, 2.5);

/// View parameters for a frame; `None` in a request falls back to the editor orbit camera.
#[derive(Clone, Copy, Debug)]
pub struct CameraView {
    pub view: Mat4,
    pub proj: Mat4,
    pub eye: Vec3,
}

impl CameraView {
    /// Builds the view from a scene `Camera` component (perspective or orthographic 2D).
    pub fn from_camera(
        transform: &fabr_scene::Transform,
        aspect: f32,
        camera: &fabr_scene::Camera,
    ) -> Self {
        let world = transform.local_matrix();
        let proj = if camera.orthographic {
            let half_h = camera.orthographic_size.max(0.01);
            let half_w = half_h * aspect;
            vulkan::orthographic(
                -half_w,
                half_w,
                -half_h,
                half_h,
                camera.near_clip,
                camera.far_clip,
            )
        } else {
            vulkan::perspective(
                camera.field_of_view.to_radians(),
                aspect,
                camera.near_clip,
                camera.far_clip,
            )
        };
        Self {
            view: world.inverse(),
            proj,
            eye: transform.position,
        }
    }

    pub fn from_transform(
        transform: &fabr_scene::Transform,
        aspect: f32,
        field_of_view_degrees: f32,
        near: f32,
        far: f32,
    ) -> Self {
        let world = transform.local_matrix();
        Self {
            view: world.inverse(),
            proj: vulkan::perspective(field_of_view_degrees.to_radians(), aspect, near, far),
            eye: transform.position,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ScenePush {
    view_proj: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MaterialUniform {
    base_color: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameUniform {
    light_dir: [f32; 4],
    light_color: [f32; 4],
    ambient: [f32; 4],
    camera_pos: [f32; 4],
    light_view_proj: [[f32; 4]; 4],
}

/// One mesh instance for the scene pass.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DrawItem {
    pub mesh: u64,
    pub material: u64,
    pub model: Mat4,
}

#[derive(Clone)]
struct Batch {
    mesh: u64,
    shader: ShaderKind,
    descriptor: vk::DescriptorSet,
    index_count: u32,
    start: usize,
    count: u32,
    center: Vec3,
    radius: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CullPush {
    planes: [[f32; 4]; 6],
    light_planes: [[f32; 4]; 6],
    center_radius: [f32; 4],
    start: u32,
    count: u32,
    pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ScanPush {
    batch_count: u32,
    pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ScatterPush {
    start: u32,
    count: u32,
    pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FinalizePush {
    batch_count: u32,
    cmd_offset: u32,
    pad: [u32; 2],
}

const MAX_BATCHES: usize = 4096;

struct InstanceCache {
    fingerprint: u64,
    epoch: u64,
    batches: Vec<Batch>,
    light_view_proj: Mat4,
}

struct GpuMesh {
    vertex_buffer: GpuBuffer,
    index_buffer: GpuBuffer,
    index_count: u32,
    center: Vec3,
    radius: f32,
}

struct GpuTexture {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
}

struct MaterialEntry {
    shader: ShaderKind,
    descriptor: vk::DescriptorSet,
    buffer: GpuBuffer,
    params: MaterialUniform,
    texture: Option<u64>,
}

struct SceneTarget {
    extent: vk::Extent2D,
    color_image: vk::Image,
    color_memory: vk::DeviceMemory,
    color_view: vk::ImageView,
    depth_image: vk::Image,
    depth_memory: vk::DeviceMemory,
    depth_view: vk::ImageView,
    framebuffer: vk::Framebuffer,
    color_layout: vk::ImageLayout,
    depth_layout: vk::ImageLayout,
}

struct OutputTarget {
    col: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    framebuffer: vk::Framebuffer,
    extent: vk::Extent2D,
}

pub struct ScenePass {
    scene_render_pass: vk::RenderPass,
    post_render_pass: vk::RenderPass,
    direct_post_render_pass: vk::RenderPass,
    shadow_render_pass: vk::RenderPass,
    material_layout: vk::DescriptorSetLayout,
    pipeline_layout: vk::PipelineLayout,
    post_pipeline_layout: vk::PipelineLayout,
    pbr_pipeline: vk::Pipeline,
    unlit_pipeline: vk::Pipeline,
    sprite_pipeline: vk::Pipeline,
    shadow_pipeline: vk::Pipeline,
    post_pipeline: vk::Pipeline,
    direct_post_pipeline: vk::Pipeline,
    sampler: vk::Sampler,
    _shadow_sampler: vk::Sampler,
    pool: vk::DescriptorPool,
    _post_pool: vk::DescriptorPool,
    post_set: vk::DescriptorSet,
    frame_buffer: GpuBuffer,
    frame_set: vk::DescriptorSet,
    shadow_extent: vk::Extent2D,
    shadow_image: vk::Image,
    _shadow_memory: vk::DeviceMemory,
    _shadow_view: vk::ImageView,
    shadow_framebuffer: vk::Framebuffer,
    shadow_layout: vk::ImageLayout,
    meshes: HashMap<u64, GpuMesh>,
    textures: HashMap<u64, GpuTexture>,
    materials: HashMap<u64, MaterialEntry>,
    cull_pipeline_layout: vk::PipelineLayout,
    cull_set: vk::DescriptorSet,
    cull_flags_pipeline: vk::Pipeline,
    cull_scan_blocks_pipeline: vk::Pipeline,
    cull_scan_totals_pipeline: vk::Pipeline,
    cull_scatter_pipeline: vk::Pipeline,
    cull_finalize_pipeline: vk::Pipeline,
    src_buffer: Option<GpuBuffer>,
    src_staging: Option<GpuBuffer>,
    visible_buffer: Option<GpuBuffer>,
    cull_flags_buffer: Option<GpuBuffer>,
    cull_slots_buffer: Option<GpuBuffer>,
    batch_table_buffer: Option<GpuBuffer>,
    indirect_buffer: Option<GpuBuffer>,
    visible_shadow_buffer: Option<GpuBuffer>,
    cull_flags_shadow_buffer: Option<GpuBuffer>,
    cull_slots_shadow_buffer: Option<GpuBuffer>,
    batch_table_shadow_buffer: Option<GpuBuffer>,
    indirect_shadow_buffer: Option<GpuBuffer>,
    cull_meta_buffer: Option<GpuBuffer>,
    cull_sums_buffer: Option<GpuBuffer>,
    cull_sums_shadow_buffer: Option<GpuBuffer>,
    cull_sums_cap: u64,
    cull_max_blocks: u32,
    gpu_instance_cap: u64,
    batch_table_cap: u64,
    indirect_cap: u64,
    cull_descriptors_valid: bool,
    resource_epoch: u64,
    instance_cache: Option<InstanceCache>,
    cpu_stats: [f64; 4],
    cpu_samples: u64,
    scene_target: Option<SceneTarget>,
    output_target: Option<OutputTarget>,
}

impl ScenePass {
    pub fn new(vk: &VkCore, swapchain_format: vk::Format) -> Result<Self, String> {
        let scene_render_pass = create_scene_render_pass(&vk.device)?;
        let post_render_pass = create_post_render_pass(
            &vk.device,
            COLOR_FORMAT,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        )?;
        let direct_post_render_pass = create_post_render_pass(
            &vk.device,
            swapchain_format,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
        )?;
        let shadow_render_pass = create_shadow_render_pass(&vk.device)?;

        let material_layout = descriptor_layout(
            &vk.device,
            &[
                (0, vk::DescriptorType::UNIFORM_BUFFER),
                (1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER),
            ],
        )?;
        let frame_layout = descriptor_layout(
            &vk.device,
            &[
                (0, vk::DescriptorType::UNIFORM_BUFFER),
                (1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER),
            ],
        )?;
        let post_layout = descriptor_layout(
            &vk.device,
            &[(0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER)],
        )?;

        let push_range = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .offset(0)
            .size(std::mem::size_of::<ScenePush>() as u32);
        let set_layouts = [material_layout, frame_layout];
        let push_ranges = [push_range];
        let layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&set_layouts)
            .push_constant_ranges(&push_ranges);
        let pipeline_layout = unsafe { vk.device.create_pipeline_layout(&layout_info, None) }
            .map_err(|e| format!("scene pipeline layout: {e}"))?;
        let post_set_layouts = [post_layout];
        let post_layout_info =
            vk::PipelineLayoutCreateInfo::default().set_layouts(&post_set_layouts);
        let post_pipeline_layout =
            unsafe { vk.device.create_pipeline_layout(&post_layout_info, None) }
                .map_err(|e| format!("post pipeline layout: {e}"))?;

        let pbr_pipeline = create_pipeline(
            &vk.device,
            scene_render_pass,
            pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/mesh.vert.spv")),
            include_bytes!(concat!(env!("OUT_DIR"), "/pbr.frag.spv")),
        )?;
        let unlit_pipeline = create_pipeline(
            &vk.device,
            scene_render_pass,
            pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/mesh.vert.spv")),
            include_bytes!(concat!(env!("OUT_DIR"), "/unlit.frag.spv")),
        )?;
        let sprite_pipeline = create_sprite_pipeline(
            &vk.device,
            scene_render_pass,
            pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/mesh.vert.spv")),
            include_bytes!(concat!(env!("OUT_DIR"), "/sprite.frag.spv")),
        )?;
        let shadow_pipeline = create_depth_pipeline(
            &vk.device,
            shadow_render_pass,
            pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/mesh.vert.spv")),
            include_bytes!(concat!(env!("OUT_DIR"), "/shadow.frag.spv")),
        )?;
        let post_pipeline = create_fullscreen_pipeline(
            &vk.device,
            post_render_pass,
            post_pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/post.vert.spv")),
            include_bytes!(concat!(env!("OUT_DIR"), "/post.frag.spv")),
        )?;
        let direct_post_pipeline = create_fullscreen_pipeline(
            &vk.device,
            direct_post_render_pass,
            post_pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/post.vert.spv")),
            include_bytes!(concat!(env!("OUT_DIR"), "/post.frag.spv")),
        )?;

        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::REPEAT)
            .address_mode_v(vk::SamplerAddressMode::REPEAT)
            .address_mode_w(vk::SamplerAddressMode::REPEAT);
        let sampler = unsafe { vk.device.create_sampler(&sampler_info, None) }
            .map_err(|e| format!("scene sampler: {e}"))?;
        let shadow_sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_BORDER)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_BORDER)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_BORDER)
            .border_color(vk::BorderColor::FLOAT_OPAQUE_WHITE)
            .compare_enable(true)
            .compare_op(vk::CompareOp::LESS_OR_EQUAL);
        let shadow_sampler = unsafe { vk.device.create_sampler(&shadow_sampler_info, None) }
            .map_err(|e| format!("shadow sampler: {e}"))?;

        // Compute culling resources: one storage-buffer descriptor set shared by the cull
        // shaders (0 src, 1 visible, 2 flags, 3 slots, 4 batch table, 5 indirect cmds).
        let cull_bindings: Vec<vk::DescriptorSetLayoutBinding> = (0..14)
            .map(|b| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(b)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
            })
            .collect();
        let cull_layout_info =
            vk::DescriptorSetLayoutCreateInfo::default().bindings(&cull_bindings);
        let cull_layout = unsafe {
            vk.device
                .create_descriptor_set_layout(&cull_layout_info, None)
        }
        .map_err(|e| format!("cull descriptor layout: {e}"))?;
        let cull_push = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(224);
        let cull_set_layouts = [cull_layout];
        let cull_push_ranges = [cull_push];
        let cull_layout_create = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&cull_set_layouts)
            .push_constant_ranges(&cull_push_ranges);
        let cull_pipeline_layout =
            unsafe { vk.device.create_pipeline_layout(&cull_layout_create, None) }
                .map_err(|e| format!("cull pipeline layout: {e}"))?;
        let cull_pool_sizes = [vk::DescriptorPoolSize {
            ty: vk::DescriptorType::STORAGE_BUFFER,
            descriptor_count: 14,
        }];
        let cull_pool_info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(1)
            .pool_sizes(&cull_pool_sizes);
        let cull_pool = unsafe { vk.device.create_descriptor_pool(&cull_pool_info, None) }
            .map_err(|e| format!("cull descriptor pool: {e}"))?;
        let cull_set = allocate_set(&vk.device, cull_pool, cull_layout)?;
        let cull_flags_pipeline = create_compute_pipeline(
            &vk.device,
            cull_pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/cull_flags.comp.spv")),
        )?;
        let cull_scan_blocks_pipeline = create_compute_pipeline(
            &vk.device,
            cull_pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/cull_scan_blocks.comp.spv")),
        )?;
        let cull_scan_totals_pipeline = create_compute_pipeline(
            &vk.device,
            cull_pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/cull_scan_totals.comp.spv")),
        )?;
        let cull_scatter_pipeline = create_compute_pipeline(
            &vk.device,
            cull_pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/cull_scatter.comp.spv")),
        )?;
        let cull_finalize_pipeline = create_compute_pipeline(
            &vk.device,
            cull_pipeline_layout,
            include_bytes!(concat!(env!("OUT_DIR"), "/cull_finalize.comp.spv")),
        )?;

        let pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::UNIFORM_BUFFER,
                descriptor_count: MAX_SETS,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
                descriptor_count: MAX_SETS,
            },
        ];
        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
            .max_sets(MAX_SETS)
            .pool_sizes(&pool_sizes);
        let pool = unsafe { vk.device.create_descriptor_pool(&pool_info, None) }
            .map_err(|e| format!("scene descriptor pool: {e}"))?;
        let post_pool_sizes = [vk::DescriptorPoolSize {
            ty: vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            descriptor_count: 4,
        }];
        let post_pool_info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(4)
            .pool_sizes(&post_pool_sizes);
        let post_pool = unsafe { vk.device.create_descriptor_pool(&post_pool_info, None) }
            .map_err(|e| format!("post descriptor pool: {e}"))?;
        let post_set = allocate_set(&vk.device, post_pool, post_layout)?;

        let shadow_extent = vk::Extent2D {
            width: SHADOW_SIZE,
            height: SHADOW_SIZE,
        };
        let (shadow_image, shadow_memory) = create_image(
            vk,
            shadow_extent,
            SHADOW_FORMAT,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
        )?;
        let shadow_view = create_view(
            &vk.device,
            shadow_image,
            SHADOW_FORMAT,
            vk::ImageAspectFlags::DEPTH,
        )?;
        let shadow_framebuffer = create_framebuffer(
            &vk.device,
            shadow_render_pass,
            &[shadow_view],
            shadow_extent,
        )?;

        let frame_buffer = vk.create_buffer(
            vk::BufferUsageFlags::UNIFORM_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            &vec![0u8; std::mem::size_of::<FrameUniform>()],
        )?;
        let frame_set = allocate_set(&vk.device, pool, frame_layout)?;
        write_frame_descriptor(
            &vk.device,
            frame_set,
            frame_buffer.buffer,
            frame_buffer.size,
            shadow_sampler,
            shadow_view,
        );

        let mut this = Self {
            scene_render_pass,
            post_render_pass,
            direct_post_render_pass,
            shadow_render_pass,
            material_layout,
            pipeline_layout,
            post_pipeline_layout,
            pbr_pipeline,
            unlit_pipeline,
            sprite_pipeline,
            shadow_pipeline,
            post_pipeline,
            direct_post_pipeline,
            sampler,
            _shadow_sampler: shadow_sampler,
            pool,
            _post_pool: post_pool,
            post_set,
            frame_buffer,
            frame_set,
            shadow_extent,
            shadow_image,
            _shadow_memory: shadow_memory,
            _shadow_view: shadow_view,
            shadow_framebuffer,
            shadow_layout: vk::ImageLayout::UNDEFINED,
            meshes: HashMap::new(),
            textures: HashMap::new(),
            materials: HashMap::new(),
            cull_pipeline_layout,
            cull_set,
            cull_flags_pipeline,
            cull_scan_blocks_pipeline,
            cull_scan_totals_pipeline,
            cull_scatter_pipeline,
            cull_finalize_pipeline,
            src_buffer: None,
            src_staging: None,
            visible_buffer: None,
            cull_flags_buffer: None,
            cull_slots_buffer: None,
            batch_table_buffer: None,
            indirect_buffer: None,
            visible_shadow_buffer: None,
            cull_flags_shadow_buffer: None,
            cull_slots_shadow_buffer: None,
            batch_table_shadow_buffer: None,
            indirect_shadow_buffer: None,
            cull_meta_buffer: None,
            cull_sums_buffer: None,
            cull_sums_shadow_buffer: None,
            cull_sums_cap: 0,
            cull_max_blocks: 0,
            gpu_instance_cap: 0,
            batch_table_cap: 0,
            indirect_cap: 0,
            cull_descriptors_valid: false,
            resource_epoch: 0,
            instance_cache: None,
            cpu_stats: [0.0; 4],
            cpu_samples: 0,
            scene_target: None,
            output_target: None,
        };

        this.sync_texture(vk, TEXTURE_WHITE, 1, 1, &[255, 255, 255, 255])?;
        this.sync_mesh(vk, MESH_CUBE, &fabr_asset::cube())?;
        this.sync_mesh(vk, MESH_SPHERE, &fabr_asset::sphere(32, 20))?;
        this.sync_mesh(vk, MESH_PLANE, &fabr_asset::plane(1.0))?;
        this.sync_mesh(vk, MESH_QUAD, &fabr_asset::quad())?;
        this.sync_material(vk, MATERIAL_DEFAULT, &Material::default(), None)?;
        Ok(this)
    }

    /// Makes sure the HDR scene target and the final output target exist at `width x height`.
    pub fn ensure_target(&mut self, vk: &VkCore, width: u32, height: u32) -> Result<(), String> {
        let width = width.max(16);
        let height = height.max(16);
        if let (Some(scene), Some(output)) = (&self.scene_target, &self.output_target)
            && scene.extent.width == width
            && scene.extent.height == height
            && output.extent.width == width
            && output.extent.height == height
        {
            return Ok(());
        }
        unsafe {
            vk.device
                .device_wait_idle()
                .map_err(|e| format!("wait idle: {e}"))?;
        }
        if let Some(old) = self.scene_target.take() {
            unsafe {
                vk.device.destroy_framebuffer(old.framebuffer, None);
                vk.device.destroy_image_view(old.color_view, None);
                vk.device.destroy_image_view(old.depth_view, None);
                vk.device.destroy_image(old.color_image, None);
                vk.device.destroy_image(old.depth_image, None);
                vk.device.free_memory(old.color_memory, None);
                vk.device.free_memory(old.depth_memory, None);
            }
        }
        if let Some(old) = self.output_target.take() {
            unsafe {
                vk.device.destroy_framebuffer(old.framebuffer, None);
                vk.device.destroy_image_view(old.view, None);
                vk.device.destroy_image(old.col, None);
                vk.device.free_memory(old.memory, None);
            }
        }
        let extent = vk::Extent2D { width, height };
        let (color_image, color_memory) = create_image(
            vk,
            extent,
            HDR_FORMAT,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
        )?;
        let (depth_image, depth_memory) = create_image(
            vk,
            extent,
            DEPTH_FORMAT,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
        )?;
        let color_view = create_view(
            &vk.device,
            color_image,
            HDR_FORMAT,
            vk::ImageAspectFlags::COLOR,
        )?;
        let depth_view = create_view(
            &vk.device,
            depth_image,
            DEPTH_FORMAT,
            vk::ImageAspectFlags::DEPTH,
        )?;
        let scene_fb = create_framebuffer(
            &vk.device,
            self.scene_render_pass,
            &[color_view, depth_view],
            extent,
        )?;

        let (out_col, out_memory) = create_image(
            vk,
            extent,
            COLOR_FORMAT,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
        )?;
        let out_view = create_view(
            &vk.device,
            out_col,
            COLOR_FORMAT,
            vk::ImageAspectFlags::COLOR,
        )?;
        let out_fb = create_framebuffer(&vk.device, self.post_render_pass, &[out_view], extent)?;

        let image_info = [vk::DescriptorImageInfo::default()
            .sampler(self.sampler)
            .image_view(color_view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let writes = [vk::WriteDescriptorSet::default()
            .dst_set(self.post_set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&image_info)];
        unsafe { vk.device.update_descriptor_sets(&writes, &[]) };

        self.scene_target = Some(SceneTarget {
            extent,
            color_image,
            color_memory,
            color_view,
            depth_image,
            depth_memory,
            depth_view,
            framebuffer: scene_fb,
            color_layout: vk::ImageLayout::UNDEFINED,
            depth_layout: vk::ImageLayout::UNDEFINED,
        });
        self.output_target = Some(OutputTarget {
            col: out_col,
            memory: out_memory,
            view: out_view,
            framebuffer: out_fb,
            extent,
        });
        Ok(())
    }

    /// Average CPU ms per record phase (setup, sort, upload, record commands) since last call.
    pub fn take_cpu_stats(&mut self) -> [f64; 4] {
        let mut out = [0.0; 4];
        if self.cpu_samples > 0 {
            let n = self.cpu_samples as f64;
            for (out, stat) in out.iter_mut().zip(self.cpu_stats) {
                *out = stat / n;
            }
        }
        self.cpu_stats = [0.0; 4];
        self.cpu_samples = 0;
        out
    }

    /// Render pass of the direct-to-swapchain post pass (player without editor UI).
    pub fn direct_render_pass(&self) -> vk::RenderPass {
        self.direct_post_render_pass
    }

    /// The final post-processed image view shown in the viewport.
    pub fn output_view(&self) -> Option<vk::ImageView> {
        self.output_target.as_ref().map(|t| t.view)
    }

    pub fn sync_mesh(&mut self, vk: &VkCore, key: u64, mesh: &MeshData) -> Result<(), String> {
        self.resource_epoch = self.resource_epoch.wrapping_add(1);
        if let Some(old) = self.meshes.remove(&key) {
            old.vertex_buffer.destroy(&vk.device);
            old.index_buffer.destroy(&vk.device);
        }
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            return Ok(());
        }
        let vertex_buffer = vk.create_buffer(
            vk::BufferUsageFlags::VERTEX_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            bytemuck::cast_slice(&mesh.vertices),
        )?;
        let index_buffer = vk.create_buffer(
            vk::BufferUsageFlags::INDEX_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            bytemuck::cast_slice(&mesh.indices),
        )?;
        let (center, radius) = match mesh.bounds() {
            Some((min, max)) => ((min + max) * 0.5, (max - min).length() * 0.5),
            None => (Vec3::ZERO, 0.5),
        };
        self.meshes.insert(
            key,
            GpuMesh {
                vertex_buffer,
                index_buffer,
                index_count: mesh.indices.len() as u32,
                center,
                radius: radius.max(0.01),
            },
        );
        Ok(())
    }

    pub fn remove_mesh(&mut self, vk: &VkCore, key: u64) {
        self.resource_epoch = self.resource_epoch.wrapping_add(1);
        if let Some(old) = self.meshes.remove(&key) {
            old.vertex_buffer.destroy(&vk.device);
            old.index_buffer.destroy(&vk.device);
        }
    }

    pub fn sync_texture(
        &mut self,
        vk: &VkCore,
        key: u64,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), String> {
        if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
            return Err(format!("texture {key}: bad size {width}x{height}"));
        }
        if let Some(old) = self.textures.remove(&key) {
            unsafe {
                vk.device.destroy_image_view(old.view, None);
                vk.device.destroy_image(old.image, None);
                vk.device.free_memory(old.memory, None);
            }
        }
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::R8G8B8A8_UNORM)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let image = unsafe { vk.device.create_image(&info, None) }
            .map_err(|e| format!("texture image: {e}"))?;
        let req = unsafe { vk.device.get_image_memory_requirements(image) };
        let memory = vk.allocate(&req, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
        unsafe { vk.device.bind_image_memory(image, memory, 0) }
            .map_err(|e| format!("texture bind: {e}"))?;
        let view = create_view(
            &vk.device,
            image,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageAspectFlags::COLOR,
        )?;
        let staging = vk.create_buffer(
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            &rgba[..(width * height * 4) as usize],
        )?;
        let region = vk::BufferImageCopy::default()
            .buffer_offset(0)
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .mip_level(0)
                    .base_array_layer(0)
                    .layer_count(1),
            )
            .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            });
        let device = &vk.device;
        vk.run_once(|cmd| {
            cmd_image_barrier(
                device,
                cmd,
                image,
                vk::ImageLayout::UNDEFINED,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::AccessFlags::empty(),
                vk::AccessFlags::TRANSFER_WRITE,
                vk::ImageAspectFlags::COLOR,
            );
            unsafe {
                device.cmd_copy_buffer_to_image(
                    cmd,
                    staging.buffer,
                    image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[region],
                );
            }
            cmd_image_barrier(
                device,
                cmd,
                image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::AccessFlags::TRANSFER_WRITE,
                vk::AccessFlags::SHADER_READ,
                vk::ImageAspectFlags::COLOR,
            );
        })?;
        staging.destroy(device);
        self.textures.insert(
            key,
            GpuTexture {
                image,
                memory,
                view,
            },
        );
        // Materials that sampled the previous image need the new view.
        let affected: Vec<u64> = self
            .materials
            .iter()
            .filter(|(_, m)| m.texture == Some(key))
            .map(|(k, _)| *k)
            .collect();
        for material_key in affected {
            self.rewrite_material_descriptor(vk, material_key);
        }
        Ok(())
    }

    pub fn remove_texture(&mut self, vk: &VkCore, key: u64) {
        if key == TEXTURE_WHITE {
            return;
        }
        if let Some(old) = self.textures.remove(&key) {
            unsafe {
                vk.device.destroy_image_view(old.view, None);
                vk.device.destroy_image(old.image, None);
                vk.device.free_memory(old.memory, None);
            }
        }
        let affected: Vec<u64> = self
            .materials
            .iter()
            .filter(|(_, m)| m.texture == Some(key))
            .map(|(k, _)| *k)
            .collect();
        for material_key in affected {
            if let Some(m) = self.materials.get_mut(&material_key) {
                m.texture = None;
            }
            self.rewrite_material_descriptor(vk, material_key);
        }
    }

    pub fn sync_material(
        &mut self,
        vk: &VkCore,
        key: u64,
        material: &Material,
        texture: Option<u64>,
    ) -> Result<(), String> {
        self.resource_epoch = self.resource_epoch.wrapping_add(1);
        let texture = texture.filter(|t| self.textures.contains_key(t));
        let params = MaterialUniform {
            base_color: material.base_color,
            params: [material.metallic, material.roughness, 0.0, 0.0],
        };
        if let Some(entry) = self.materials.get_mut(&key) {
            entry.shader = material.shader;
            entry.params = params;
            entry.texture = texture;
            entry.buffer.write(&vk.device, bytemuck::bytes_of(&params));
            self.rewrite_material_descriptor(vk, key);
            return Ok(());
        }
        let descriptor = allocate_set(&vk.device, self.pool, self.material_layout)?;
        let buffer = vk.create_buffer(
            vk::BufferUsageFlags::UNIFORM_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            bytemuck::bytes_of(&params),
        )?;
        self.materials.insert(
            key,
            MaterialEntry {
                shader: material.shader,
                descriptor,
                buffer,
                params,
                texture,
            },
        );
        self.rewrite_material_descriptor(vk, key);
        Ok(())
    }

    pub fn remove_material(&mut self, vk: &VkCore, key: u64) {
        self.resource_epoch = self.resource_epoch.wrapping_add(1);
        if key == MATERIAL_DEFAULT {
            return;
        }
        if let Some(entry) = self.materials.remove(&key) {
            unsafe {
                let _ = vk
                    .device
                    .free_descriptor_sets(self.pool, &[entry.descriptor]);
            }
            entry.buffer.destroy(&vk.device);
        }
    }

    fn rewrite_material_descriptor(&self, vk: &VkCore, key: u64) {
        let Some(entry) = self.materials.get(&key) else {
            return;
        };
        let view = entry
            .texture
            .and_then(|t| self.textures.get(&t))
            .or_else(|| self.textures.get(&TEXTURE_WHITE))
            .map(|t| t.view)
            .expect("white texture exists");
        let buffer_info = [vk::DescriptorBufferInfo::default()
            .buffer(entry.buffer.buffer)
            .offset(0)
            .range(entry.buffer.size)];
        let image_info = [vk::DescriptorImageInfo::default()
            .sampler(self.sampler)
            .image_view(view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(entry.descriptor)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&buffer_info),
            vk::WriteDescriptorSet::default()
                .dst_set(entry.descriptor)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&image_info),
        ];
        unsafe { vk.device.update_descriptor_sets(&writes, &[]) };
    }

    fn write_cull_descriptors(&self, vk: &VkCore) {
        let ptr =
            |b: &Option<GpuBuffer>| b.as_ref().map(|b| b.buffer).unwrap_or(vk::Buffer::null());
        let buffers = [
            ptr(&self.src_buffer),
            ptr(&self.visible_buffer),
            ptr(&self.cull_flags_buffer),
            ptr(&self.cull_slots_buffer),
            ptr(&self.batch_table_buffer),
            ptr(&self.indirect_buffer),
            ptr(&self.visible_shadow_buffer),
            ptr(&self.cull_flags_shadow_buffer),
            ptr(&self.cull_slots_shadow_buffer),
            ptr(&self.batch_table_shadow_buffer),
            ptr(&self.indirect_shadow_buffer),
            ptr(&self.cull_meta_buffer),
            ptr(&self.cull_sums_buffer),
            ptr(&self.cull_sums_shadow_buffer),
        ];
        let infos: Vec<vk::DescriptorBufferInfo> = buffers
            .iter()
            .map(|&buffer| {
                vk::DescriptorBufferInfo::default()
                    .buffer(buffer)
                    .offset(0)
                    .range(vk::WHOLE_SIZE)
            })
            .collect();
        let writes: Vec<vk::WriteDescriptorSet> = infos
            .iter()
            .enumerate()
            .map(|(i, info)| {
                vk::WriteDescriptorSet::default()
                    .dst_set(self.cull_set)
                    .dst_binding(i as u32)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(std::slice::from_ref(info))
            })
            .collect();
        unsafe { vk.device.update_descriptor_sets(&writes, &[]) };
    }

    fn ensure_cull_resources(
        &mut self,
        vk: &VkCore,
        cmd: vk::CommandBuffer,
        upload: Option<&[Mat4]>,
        batches: &[Batch],
        table_dirty: bool,
    ) -> Result<(), String> {
        if batches.len() > MAX_BATCHES {
            return Err(format!("too many draw batches ({})", batches.len()));
        }
        let needed_instances = match upload {
            Some(models) => std::mem::size_of_val(models) as u64,
            None => self.gpu_instance_cap,
        };
        if needed_instances == 0 {
            return Ok(());
        }
        let mut recreate_desc = !self.cull_descriptors_valid;
        if self.gpu_instance_cap < needed_instances || self.src_buffer.is_none() {
            let cap = needed_instances.max(4096).next_power_of_two();
            for old in [
                self.src_buffer.take(),
                self.src_staging.take(),
                self.visible_buffer.take(),
                self.cull_flags_buffer.take(),
                self.cull_slots_buffer.take(),
                self.visible_shadow_buffer.take(),
                self.cull_flags_shadow_buffer.take(),
                self.cull_slots_shadow_buffer.take(),
            ]
            .into_iter()
            .flatten()
            {
                old.destroy(&vk.device);
            }
            let dev = vk::MemoryPropertyFlags::DEVICE_LOCAL;
            let host =
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            self.src_buffer = Some(vk.create_buffer_size(
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
                dev,
                cap,
            )?);
            self.src_staging =
                Some(vk.create_buffer_size(vk::BufferUsageFlags::TRANSFER_SRC, host, cap)?);
            self.visible_buffer = Some(vk.create_buffer_size(
                vk::BufferUsageFlags::STORAGE_BUFFER
                    | vk::BufferUsageFlags::VERTEX_BUFFER
                    | vk::BufferUsageFlags::TRANSFER_DST,
                dev,
                cap,
            )?);
            let aux = (cap / 16).max(4);
            self.cull_flags_buffer =
                Some(vk.create_buffer_size(vk::BufferUsageFlags::STORAGE_BUFFER, dev, aux)?);
            self.cull_slots_buffer =
                Some(vk.create_buffer_size(vk::BufferUsageFlags::STORAGE_BUFFER, dev, aux)?);
            self.visible_shadow_buffer = Some(vk.create_buffer_size(
                vk::BufferUsageFlags::STORAGE_BUFFER
                    | vk::BufferUsageFlags::VERTEX_BUFFER
                    | vk::BufferUsageFlags::TRANSFER_DST,
                dev,
                cap,
            )?);
            self.cull_flags_shadow_buffer =
                Some(vk.create_buffer_size(vk::BufferUsageFlags::STORAGE_BUFFER, dev, aux)?);
            self.cull_slots_shadow_buffer =
                Some(vk.create_buffer_size(vk::BufferUsageFlags::STORAGE_BUFFER, dev, aux)?);
            self.gpu_instance_cap = cap;
            recreate_desc = true;
        }
        let table_bytes = (batches.len() * 16) as u64;
        if self.batch_table_cap < table_bytes || self.batch_table_buffer.is_none() {
            for old in [
                self.batch_table_buffer.take(),
                self.batch_table_shadow_buffer.take(),
            ]
            .into_iter()
            .flatten()
            {
                old.destroy(&vk.device);
            }
            let cap = table_bytes.max(64).next_power_of_two();
            let host =
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            self.batch_table_buffer =
                Some(vk.create_buffer_size(vk::BufferUsageFlags::STORAGE_BUFFER, host, cap)?);
            self.batch_table_shadow_buffer =
                Some(vk.create_buffer_size(vk::BufferUsageFlags::STORAGE_BUFFER, host, cap)?);
            self.batch_table_cap = cap;
            recreate_desc = true;
        }
        let indirect_bytes = (batches.len() * 20 * 2) as u64;
        if self.indirect_cap < indirect_bytes || self.indirect_buffer.is_none() {
            for old in [
                self.indirect_buffer.take(),
                self.indirect_shadow_buffer.take(),
            ]
            .into_iter()
            .flatten()
            {
                old.destroy(&vk.device);
            }
            let cap = indirect_bytes.max(64).next_power_of_two();
            let usage =
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::INDIRECT_BUFFER;
            self.indirect_buffer =
                Some(vk.create_buffer_size(usage, vk::MemoryPropertyFlags::DEVICE_LOCAL, cap)?);
            self.indirect_shadow_buffer =
                Some(vk.create_buffer_size(usage, vk::MemoryPropertyFlags::DEVICE_LOCAL, cap)?);
            self.indirect_cap = cap;
            recreate_desc = true;
        }
        let mut blocks = 0u32;
        let mut max_blocks = 0u32;
        for b in batches {
            let nb = b.count.div_ceil(1024);
            blocks += nb;
            max_blocks = max_blocks.max(nb);
        }
        let meta_bytes = (batches.len() * 16).max(16) as u64;
        if self
            .cull_meta_buffer
            .as_ref()
            .is_none_or(|b| b.size < meta_bytes)
        {
            if let Some(old) = self.cull_meta_buffer.take() {
                old.destroy(&vk.device);
            }
            self.cull_meta_buffer = Some(vk.create_buffer_size(
                vk::BufferUsageFlags::STORAGE_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                meta_bytes,
            )?);
            recreate_desc = true;
        }
        let sums_need = (blocks as u64 * 4).max(16);
        if sums_need > self.cull_sums_cap || self.cull_sums_buffer.is_none() {
            let cap = sums_need.next_power_of_two();
            for old in [
                self.cull_sums_buffer.take(),
                self.cull_sums_shadow_buffer.take(),
            ]
            .into_iter()
            .flatten()
            {
                old.destroy(&vk.device);
            }
            let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
            self.cull_sums_buffer =
                Some(vk.create_buffer_size(usage, vk::MemoryPropertyFlags::DEVICE_LOCAL, cap)?);
            self.cull_sums_shadow_buffer =
                Some(vk.create_buffer_size(usage, vk::MemoryPropertyFlags::DEVICE_LOCAL, cap)?);
            self.cull_sums_cap = cap;
            recreate_desc = true;
        }
        self.cull_max_blocks = max_blocks.max(1);
        if recreate_desc || !self.cull_descriptors_valid {
            self.write_cull_descriptors(vk);
            self.cull_descriptors_valid = true;
        }
        if table_dirty {
            let mut words: Vec<u32> = Vec::with_capacity(batches.len() * 4);
            for b in batches {
                words.extend_from_slice(&[b.index_count, b.start as u32, b.count, 0]);
            }
            for table in [&self.batch_table_buffer, &self.batch_table_shadow_buffer]
                .into_iter()
                .flatten()
            {
                table.write(&vk.device, bytemuck::cast_slice(&words));
            }
            if let Some(meta) = &self.cull_meta_buffer {
                let mut meta_words: Vec<u32> = Vec::with_capacity(batches.len() * 4);
                let mut block_base = 0u32;
                for b in batches {
                    let nb = b.count.div_ceil(1024);
                    meta_words.extend_from_slice(&[b.start as u32, b.count, block_base, nb]);
                    block_base += nb;
                }
                meta.write(&vk.device, bytemuck::cast_slice(&meta_words));
            }
        }
        if let Some(models) = upload {
            let size = std::mem::size_of_val(models) as u64;
            if let (Some(staging), Some(src)) = (&self.src_staging, &self.src_buffer) {
                staging.write(&vk.device, bytemuck::cast_slice(models));
                unsafe {
                    vk.device.cmd_copy_buffer(
                        cmd,
                        staging.buffer,
                        src.buffer,
                        &[vk::BufferCopy::default()
                            .src_offset(0)
                            .dst_offset(0)
                            .size(size)],
                    );
                }
            }
            cmd_buffer_barrier(
                vk,
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::AccessFlags::TRANSFER_WRITE,
                vk::AccessFlags::SHADER_READ,
            );
        }
        Ok(())
    }

    /// Records one GPU culling pass over all batches: frustum flags, per-batch prefix scan,
    /// compaction into the visible instance buffer and indirect draw commands.
    fn dispatch_cull(
        &self,
        vk: &VkCore,
        cmd: vk::CommandBuffer,
        set: vk::DescriptorSet,
        planes: &[Vec4; 6],
        light_planes: &[Vec4; 6],
        batches: &[Batch],
    ) {
        let plane_array: [[f32; 4]; 6] = std::array::from_fn(|i| planes[i].to_array());
        let light_plane_array: [[f32; 4]; 6] = std::array::from_fn(|i| light_planes[i].to_array());
        let set = [set];
        unsafe {
            vk.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.cull_pipeline_layout,
                0,
                &set,
                &[],
            );
            vk.device.cmd_bind_pipeline(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.cull_flags_pipeline,
            );
            for batch in batches {
                let push = CullPush {
                    planes: plane_array,
                    light_planes: light_plane_array,
                    center_radius: [batch.center.x, batch.center.y, batch.center.z, batch.radius],
                    start: batch.start as u32,
                    count: batch.count,
                    pad: [0; 2],
                };
                vk.device.cmd_push_constants(
                    cmd,
                    self.cull_pipeline_layout,
                    vk::ShaderStageFlags::COMPUTE,
                    0,
                    bytemuck::bytes_of(&push),
                );
                vk.device.cmd_dispatch(cmd, batch.count.div_ceil(256), 1, 1);
            }
        }
        cmd_buffer_barrier(
            vk,
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::AccessFlags::SHADER_WRITE,
            vk::AccessFlags::SHADER_READ,
        );
        let grid = (self.cull_max_blocks, batches.len() as u32);
        let blocks_push = |phase: u32| ScanPush {
            batch_count: phase,
            pad: [0; 3],
        };
        unsafe {
            vk.device.cmd_bind_pipeline(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.cull_scan_blocks_pipeline,
            );
            let push = blocks_push(0);
            vk.device.cmd_push_constants(
                cmd,
                self.cull_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(&push),
            );
            vk.device.cmd_dispatch(cmd, grid.0, grid.1, 1);
        }
        cmd_buffer_barrier(
            vk,
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::AccessFlags::SHADER_WRITE,
            vk::AccessFlags::SHADER_READ,
        );
        let totals_push = ScanPush {
            batch_count: batches.len() as u32,
            pad: [0; 3],
        };
        unsafe {
            vk.device.cmd_bind_pipeline(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.cull_scan_totals_pipeline,
            );
            vk.device.cmd_push_constants(
                cmd,
                self.cull_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(&totals_push),
            );
            vk.device.cmd_dispatch(cmd, 1, 1, 1);
        }
        cmd_buffer_barrier(
            vk,
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::AccessFlags::SHADER_WRITE,
            vk::AccessFlags::SHADER_READ,
        );
        unsafe {
            vk.device.cmd_bind_pipeline(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.cull_scan_blocks_pipeline,
            );
            let push = blocks_push(1);
            vk.device.cmd_push_constants(
                cmd,
                self.cull_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(&push),
            );
            vk.device.cmd_dispatch(cmd, grid.0, grid.1, 1);
        }
        cmd_buffer_barrier(
            vk,
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::AccessFlags::SHADER_WRITE,
            vk::AccessFlags::SHADER_READ,
        );
        unsafe {
            vk.device.cmd_bind_pipeline(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.cull_scatter_pipeline,
            );
            for batch in batches {
                let push = ScatterPush {
                    start: batch.start as u32,
                    count: batch.count,
                    pad: [0; 2],
                };
                vk.device.cmd_push_constants(
                    cmd,
                    self.cull_pipeline_layout,
                    vk::ShaderStageFlags::COMPUTE,
                    0,
                    bytemuck::bytes_of(&push),
                );
                vk.device.cmd_dispatch(cmd, batch.count.div_ceil(256), 1, 1);
            }
        }
        cmd_buffer_barrier(
            vk,
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::AccessFlags::SHADER_WRITE,
            vk::AccessFlags::SHADER_READ,
        );
        let fin_push = FinalizePush {
            batch_count: batches.len() as u32,
            cmd_offset: 0,
            pad: [0; 2],
        };
        unsafe {
            vk.device.cmd_bind_pipeline(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.cull_finalize_pipeline,
            );
            vk.device.cmd_push_constants(
                cmd,
                self.cull_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(&fin_push),
            );
            vk.device
                .cmd_dispatch(cmd, (batches.len() as u32).div_ceil(64), 1, 1);
        }
        cmd_buffer_barrier(
            vk,
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::VERTEX_INPUT | vk::PipelineStageFlags::DRAW_INDIRECT,
            vk::AccessFlags::SHADER_WRITE,
            vk::AccessFlags::VERTEX_ATTRIBUTE_READ | vk::AccessFlags::INDIRECT_COMMAND_READ,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        vk: &VkCore,
        cmd: vk::CommandBuffer,
        draws: &[DrawItem],
        light_dir: [f32; 3],
        light_color: [f32; 3],
        ambient: [f32; 3],
        camera: Option<CameraView>,
        draws_revision: Option<u64>,
        direct: Option<(vk::Framebuffer, vk::Extent2D)>,
        query_pool: vk::QueryPool,
    ) -> usize {
        let Some(scene_extent) = self.scene_target.as_ref().map(|t| t.extent) else {
            return 0;
        };
        let Some(out_extent) = self.output_target.as_ref().map(|t| t.extent) else {
            return 0;
        };
        let cpu_t0 = std::time::Instant::now();
        let eye = camera.map(|c| c.eye).unwrap_or(CAMERA_EYE);
        let aspect = scene_extent.width as f32 / scene_extent.height as f32;
        let (view, proj) = match camera {
            Some(camera) => (camera.view, camera.proj),
            None => (
                look_at_mat4(CAMERA_EYE, Vec3::ZERO, Vec3::Y),
                vulkan::perspective(45f32.to_radians(), aspect, 0.1, 100.0),
            ),
        };
        let view_proj = proj * view;
        let planes = frustum_planes(&view_proj);

        // Fingerprint of everything the instance list depends on: draws, camera, light
        // direction, resource epoch and debug skip flags. Four independent lanes keep the
        // per-word multiply from serialising over 1M draws.
        const FNV_OFFSET: u64 = 0xcbf29ce484222325;
        const FNV_PRIME: u64 = 0x100000001b3;
        let mut lanes = [FNV_OFFSET; 4];
        let mut n = 0usize;
        let fold = |v: u64, lanes: &mut [u64; 4], n: &mut usize| {
            let lane = &mut lanes[*n & 3];
            *lane = (*lane ^ v).wrapping_mul(FNV_PRIME);
            *n += 1;
        };
        match draws_revision {
            Some(rev) => {
                fold(rev, &mut lanes, &mut n);
                fold(draws.len() as u64, &mut lanes, &mut n);
            }
            None => {
                let draw_words: &[u64] = bytemuck::cast_slice(draws);
                for &v in draw_words {
                    fold(v, &mut lanes, &mut n);
                }
            }
        }
        for v in light_dir {
            fold(u64::from(v.to_bits()), &mut lanes, &mut n);
        }
        fold(self.resource_epoch, &mut lanes, &mut n);
        let skip_shadow = std::env::var_os("FABR_SKIP_SHADOW").is_some();
        let skip_main = std::env::var_os("FABR_SKIP_MAIN").is_some();
        let skip_post = std::env::var_os("FABR_SKIP_POST").is_some();
        fold(u64::from(skip_shadow), &mut lanes, &mut n);
        fold(u64::from(skip_main), &mut lanes, &mut n);
        fold(u64::from(skip_post), &mut lanes, &mut n);
        let fp = lanes[0]
            .wrapping_mul(FNV_PRIME)
            .wrapping_add(lanes[1].rotate_left(17))
            .wrapping_add(lanes[2].rotate_left(31))
            .wrapping_add(lanes[3].rotate_left(47));

        let cached_hit = self
            .instance_cache
            .as_ref()
            .is_some_and(|c| c.fingerprint == fp && c.epoch == self.resource_epoch);
        let batches: Vec<Batch>;
        let light_view_proj: Mat4;
        let mut upload: Option<Vec<Mat4>> = None;
        let cpu_t_cull;
        let cpu_t_sort;
        if cached_hit {
            let cache = self.instance_cache.as_ref().expect("cache hit");
            batches = cache.batches.clone();
            light_view_proj = cache.light_view_proj;
            cpu_t_cull = cpu_t0.elapsed().as_secs_f64() * 1000.0;
            cpu_t_sort = cpu_t_cull;
        } else {
            let mut new_batches: Vec<Batch> = Vec::new();
            let mut batch_index: HashMap<(u64, u64), usize> = HashMap::new();
            let mut depths: Vec<f32> = Vec::with_capacity(draws.len());
            let mut models: Vec<Mat4> = Vec::with_capacity(draws.len());
            let mut bounds_min = Vec3::splat(f32::INFINITY);
            let mut bounds_max = Vec3::splat(f32::NEG_INFINITY);
            let mut last_key: Option<(u64, u64)> = None;
            let mut last_mesh: Option<(ShaderKind, vk::DescriptorSet, u32, Vec3, f32)> = None;
            for draw in draws {
                let key = (draw.mesh, draw.material);
                let (shader, descriptor, index_count, center, radius) = match last_key {
                    Some(last) if last == key => last_mesh.expect("cached"),
                    _ => {
                        let Some(mesh) = self.meshes.get(&draw.mesh) else {
                            continue;
                        };
                        let Some(material) = self
                            .materials
                            .get(&draw.material)
                            .or_else(|| self.materials.get(&MATERIAL_DEFAULT))
                        else {
                            continue;
                        };
                        let cached = (
                            material.shader,
                            material.descriptor,
                            mesh.index_count,
                            mesh.center,
                            mesh.radius,
                        );
                        last_key = Some(key);
                        last_mesh = Some(cached);
                        cached
                    }
                };
                let m = &draw.model;
                let world_center = Vec3::new(
                    m.x_axis.x * center.x
                        + m.y_axis.x * center.y
                        + m.z_axis.x * center.z
                        + m.w_axis.x,
                    m.x_axis.y * center.x
                        + m.y_axis.y * center.y
                        + m.z_axis.y * center.z
                        + m.w_axis.y,
                    m.x_axis.z * center.x
                        + m.y_axis.z * center.y
                        + m.z_axis.z * center.z
                        + m.w_axis.z,
                );
                let axis_sq = |a: &Vec4| a.x * a.x + a.y * a.y + a.z * a.z;
                let scale_sq = axis_sq(&m.x_axis)
                    .max(axis_sq(&m.y_axis))
                    .max(axis_sq(&m.z_axis));
                let world_radius = radius * scale_sq.sqrt();
                bounds_min = bounds_min.min(world_center - Vec3::splat(world_radius));
                bounds_max = bounds_max.max(world_center + Vec3::splat(world_radius));
                let view_z = view.transform_point3(world_center).z;
                let slot = match batch_index.get(&key) {
                    Some(&slot) => slot,
                    None => {
                        new_batches.push(Batch {
                            mesh: draw.mesh,
                            shader,
                            descriptor,
                            index_count,
                            start: models.len(),
                            count: 0,
                            center,
                            radius,
                        });
                        batch_index.insert(key, new_batches.len() - 1);
                        new_batches.len() - 1
                    }
                };
                depths.push(view_z);
                models.push(draw.model);
                new_batches[slot].count += 1;
            }
            cpu_t_cull = cpu_t0.elapsed().as_secs_f64() * 1000.0;
            let dir = Vec3::from_array(light_dir).normalize_or_zero();
            let dir = if dir == Vec3::ZERO {
                Vec3::new(0.0, -1.0, 0.0)
            } else {
                dir
            };
            let light_up = if dir.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
            let center = if new_batches.is_empty() {
                Vec3::ZERO
            } else {
                (bounds_min + bounds_max) * 0.5
            };
            let light_view = look_at_mat4(center - dir * 90.0, center, light_up);
            let light_proj = vulkan::orthographic(-40.0, 40.0, -40.0, 40.0, 1.0, 200.0);
            light_view_proj = light_proj * light_view;

            let mut order: Vec<u32> = (0..models.len() as u32).collect();
            if models.len() > 1 {
                for batch in &new_batches {
                    let start = batch.start;
                    let end = start + batch.count as usize;
                    order[start..end].sort_unstable_by(|&a, &b| {
                        depths[b as usize].total_cmp(&depths[a as usize])
                    });
                }
            }
            let instances: Vec<Mat4> = order.iter().map(|&i| models[i as usize]).collect();
            cpu_t_sort = cpu_t0.elapsed().as_secs_f64() * 1000.0;
            upload = Some(instances);
            self.instance_cache = Some(InstanceCache {
                fingerprint: fp,
                epoch: self.resource_epoch,
                batches: new_batches.clone(),
                light_view_proj,
            });
            batches = new_batches;
        }

        if !batches.is_empty()
            && self
                .ensure_cull_resources(vk, cmd, upload.as_deref(), &batches, !cached_hit)
                .is_err()
        {
            return 0;
        }
        let cpu_t_upload = cpu_t0.elapsed().as_secs_f64() * 1000.0;

        let frame = FrameUniform {
            light_dir: [light_dir[0], light_dir[1], light_dir[2], 0.0],
            light_color: [light_color[0], light_color[1], light_color[2], 0.0],
            ambient: [ambient[0], ambient[1], ambient[2], 0.0],
            camera_pos: [eye.x, eye.y, eye.z, 1.0],
            light_view_proj: light_view_proj.to_cols_array_2d(),
        };
        self.frame_buffer
            .write(&vk.device, bytemuck::bytes_of(&frame));

        // GPU timestamps: 0 start, 1 after cull compute, 2 after shadow, 3 after main, 4 after post.
        let gpu_t = |cmd: vk::CommandBuffer, index: u32| unsafe {
            vk.device.cmd_write_timestamp(
                cmd,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                query_pool,
                index,
            );
        };
        gpu_t(cmd, 0);

        // ---- GPU frustum culling (compute) + indirect draw commands ----
        if !batches.is_empty() {
            let light_planes = frustum_planes(&light_view_proj);
            cmd_buffer_barrier(
                vk,
                cmd,
                vk::PipelineStageFlags::VERTEX_INPUT | vk::PipelineStageFlags::DRAW_INDIRECT,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::AccessFlags::VERTEX_ATTRIBUTE_READ | vk::AccessFlags::INDIRECT_COMMAND_READ,
                vk::AccessFlags::SHADER_WRITE,
            );
            self.dispatch_cull(vk, cmd, self.cull_set, &planes, &light_planes, &batches);
        }
        gpu_t(cmd, 1);
        let visible_buffer = self.visible_buffer.as_ref().map(|b| b.buffer);
        let indirect_buffer = self.indirect_buffer.as_ref().map(|b| b.buffer);
        let visible_shadow_buffer = self.visible_shadow_buffer.as_ref().map(|b| b.buffer);
        let indirect_shadow_buffer = self.indirect_shadow_buffer.as_ref().map(|b| b.buffer);

        // ---- Shadow depth pass ----
        if !batches.is_empty() && !skip_shadow {
            cmd_image_barrier(
                &vk.device,
                cmd,
                self.shadow_image,
                self.shadow_layout,
                vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL,
                vk::PipelineStageFlags::FRAGMENT_SHADER
                    | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
                vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                vk::AccessFlags::SHADER_READ,
                vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
                vk::ImageAspectFlags::DEPTH,
            );
            self.shadow_layout = vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL;
            let clear = [vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            }];
            let rp = vk::RenderPassBeginInfo::default()
                .render_pass(self.shadow_render_pass)
                .framebuffer(self.shadow_framebuffer)
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: self.shadow_extent,
                })
                .clear_values(&clear);
            let vp = vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: self.shadow_extent.width as f32,
                height: self.shadow_extent.height as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            };
            let sc = vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: self.shadow_extent,
            };
            let light_push = ScenePush {
                view_proj: light_view_proj.to_cols_array_2d(),
            };
            unsafe {
                vk.device
                    .cmd_begin_render_pass(cmd, &rp, vk::SubpassContents::INLINE);
                vk.device.cmd_bind_pipeline(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.shadow_pipeline,
                );
                vk.device.cmd_set_viewport(cmd, 0, &[vp]);
                vk.device.cmd_set_scissor(cmd, 0, &[sc]);
                vk.device.cmd_push_constants(
                    cmd,
                    self.pipeline_layout,
                    vk::ShaderStageFlags::VERTEX,
                    0,
                    bytemuck::bytes_of(&light_push),
                );
            }
            if let (Some(visible), Some(indirect)) = (visible_shadow_buffer, indirect_shadow_buffer)
            {
                for (bi, batch) in batches.iter().enumerate() {
                    let Some(mesh) = self.meshes.get(&batch.mesh) else {
                        continue;
                    };
                    let offset = (batch.start * std::mem::size_of::<Mat4>()) as u64;
                    unsafe {
                        vk.device.cmd_bind_vertex_buffers(
                            cmd,
                            0,
                            &[mesh.vertex_buffer.buffer],
                            &[0],
                        );
                        vk.device
                            .cmd_bind_vertex_buffers(cmd, 1, &[visible], &[offset]);
                        vk.device.cmd_bind_index_buffer(
                            cmd,
                            mesh.index_buffer.buffer,
                            0,
                            vk::IndexType::UINT32,
                        );
                        vk.device.cmd_draw_indexed_indirect(
                            cmd,
                            indirect,
                            (bi * std::mem::size_of::<vk::DrawIndexedIndirectCommand>()) as u64,
                            1,
                            std::mem::size_of::<vk::DrawIndexedIndirectCommand>() as u32,
                        );
                    }
                }
            }
            unsafe { vk.device.cmd_end_render_pass(cmd) };
            self.shadow_layout = vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL;
        }
        gpu_t(cmd, 2);

        // ---- HDR scene pass ----
        let push = ScenePush {
            view_proj: view_proj.to_cols_array_2d(),
        };
        {
            let Some(target) = self.scene_target.as_mut() else {
                return 0;
            };
            cmd_image_barrier(
                &vk.device,
                cmd,
                target.color_image,
                target.color_layout,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::AccessFlags::SHADER_READ,
                vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
                vk::ImageAspectFlags::COLOR,
            );
            target.color_layout = vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL;
            cmd_image_barrier(
                &vk.device,
                cmd,
                target.depth_image,
                target.depth_layout,
                vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
                vk::AccessFlags::empty(),
                vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
                vk::ImageAspectFlags::DEPTH,
            );
            target.depth_layout = vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL;
            let clear_values = [
                vk::ClearValue {
                    color: vk::ClearColorValue {
                        float32: [0.018, 0.02, 0.024, 1.0],
                    },
                },
                vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: 1.0,
                        stencil: 0,
                    },
                },
            ];
            let rp = vk::RenderPassBeginInfo::default()
                .render_pass(self.scene_render_pass)
                .framebuffer(target.framebuffer)
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: scene_extent,
                })
                .clear_values(&clear_values);
            let vp = vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: scene_extent.width as f32,
                height: scene_extent.height as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            };
            let sc = vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: scene_extent,
            };
            unsafe {
                vk.device
                    .cmd_begin_render_pass(cmd, &rp, vk::SubpassContents::INLINE);
                vk.device.cmd_set_viewport(cmd, 0, &[vp]);
                vk.device.cmd_set_scissor(cmd, 0, &[sc]);
                vk.device.cmd_push_constants(
                    cmd,
                    self.pipeline_layout,
                    vk::ShaderStageFlags::VERTEX,
                    0,
                    bytemuck::bytes_of(&push),
                );
            }
            let mut bound_shader: Option<ShaderKind> = None;
            if !skip_main && let (Some(visible), Some(indirect)) = (visible_buffer, indirect_buffer)
            {
                for (bi, batch) in batches.iter().enumerate() {
                    let Some(mesh) = self.meshes.get(&batch.mesh) else {
                        continue;
                    };
                    if bound_shader != Some(batch.shader) {
                        let pipeline = match batch.shader {
                            ShaderKind::Pbr => self.pbr_pipeline,
                            ShaderKind::Unlit => self.unlit_pipeline,
                            ShaderKind::Sprite => self.sprite_pipeline,
                        };
                        unsafe {
                            vk.device.cmd_bind_pipeline(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                pipeline,
                            );
                        }
                        bound_shader = Some(batch.shader);
                    }
                    let sets = [batch.descriptor, self.frame_set];
                    let offset = (batch.start * std::mem::size_of::<Mat4>()) as u64;
                    unsafe {
                        vk.device.cmd_bind_vertex_buffers(
                            cmd,
                            0,
                            &[mesh.vertex_buffer.buffer],
                            &[0],
                        );
                        vk.device
                            .cmd_bind_vertex_buffers(cmd, 1, &[visible], &[offset]);
                        vk.device.cmd_bind_index_buffer(
                            cmd,
                            mesh.index_buffer.buffer,
                            0,
                            vk::IndexType::UINT32,
                        );
                        vk.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.pipeline_layout,
                            0,
                            &sets,
                            &[],
                        );
                        vk.device.cmd_draw_indexed_indirect(
                            cmd,
                            indirect,
                            (bi * std::mem::size_of::<vk::DrawIndexedIndirectCommand>()) as u64,
                            1,
                            std::mem::size_of::<vk::DrawIndexedIndirectCommand>() as u32,
                        );
                    }
                }
            }
            unsafe { vk.device.cmd_end_render_pass(cmd) };
            target.color_layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        }
        gpu_t(cmd, 3);

        // ---- Post pass (ACES tonemap + gamma): offscreen output or direct swapchain ----
        {
            let (hdr_image, hdr_layout) = match &self.scene_target {
                Some(t) => (t.color_image, t.color_layout),
                None => return batches.len(),
            };
            cmd_image_barrier(
                &vk.device,
                cmd,
                hdr_image,
                hdr_layout,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
                vk::AccessFlags::SHADER_READ,
                vk::ImageAspectFlags::COLOR,
            );
            let (render_pass, pipeline, framebuffer, post_extent) = match direct {
                Some((framebuffer, extent)) => (
                    self.direct_post_render_pass,
                    self.direct_post_pipeline,
                    framebuffer,
                    extent,
                ),
                None => {
                    let Some(output) = self.output_target.as_ref() else {
                        return batches.len();
                    };
                    (
                        self.post_render_pass,
                        self.post_pipeline,
                        output.framebuffer,
                        out_extent,
                    )
                }
            };
            let clear = [vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [0.0, 0.0, 0.0, 1.0],
                },
            }];
            let rp = vk::RenderPassBeginInfo::default()
                .render_pass(render_pass)
                .framebuffer(framebuffer)
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: post_extent,
                })
                .clear_values(&clear);
            let vp = vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: post_extent.width as f32,
                height: post_extent.height as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            };
            let sc = vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: post_extent,
            };
            let sets = [self.post_set];
            unsafe {
                vk.device
                    .cmd_begin_render_pass(cmd, &rp, vk::SubpassContents::INLINE);
                vk.device
                    .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
                vk.device.cmd_set_viewport(cmd, 0, &[vp]);
                vk.device.cmd_set_scissor(cmd, 0, &[sc]);
                vk.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.post_pipeline_layout,
                    0,
                    &sets,
                    &[],
                );
                if !skip_post {
                    vk.device.cmd_draw(cmd, 3, 1, 0, 0);
                }
                vk.device.cmd_end_render_pass(cmd);
            }
        }
        gpu_t(cmd, 4);
        let cpu_t_end = cpu_t0.elapsed().as_secs_f64() * 1000.0;
        self.cpu_stats[0] += cpu_t_cull;
        self.cpu_stats[1] += cpu_t_sort - cpu_t_cull;
        self.cpu_stats[2] += cpu_t_upload - cpu_t_sort;
        self.cpu_stats[3] += cpu_t_end - cpu_t_upload;
        self.cpu_samples += 1;

        batches.len()
    }
}

fn cmd_buffer_barrier(
    vk: &VkCore,
    cmd: vk::CommandBuffer,
    src_stage: vk::PipelineStageFlags,
    dst_stage: vk::PipelineStageFlags,
    src_access: vk::AccessFlags,
    dst_access: vk::AccessFlags,
) {
    let barrier = vk::MemoryBarrier::default()
        .src_access_mask(src_access)
        .dst_access_mask(dst_access);
    unsafe {
        vk.device.cmd_pipeline_barrier(
            cmd,
            src_stage,
            dst_stage,
            vk::DependencyFlags::empty(),
            &[barrier],
            &[],
            &[],
        );
    }
}

fn create_compute_pipeline(
    device: &ash::Device,
    layout: vk::PipelineLayout,
    spv: &[u8],
) -> Result<vk::Pipeline, String> {
    let module = shader_module(device, spv)?;
    let stage = vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::COMPUTE)
        .module(module)
        .name(c"main");
    let info = vk::ComputePipelineCreateInfo::default()
        .stage(stage)
        .layout(layout);
    let pipeline =
        unsafe { device.create_compute_pipelines(vk::PipelineCache::null(), &[info], None) }
            .map_err(|(_, e)| format!("compute pipeline: {e}"))?[0];
    unsafe { device.destroy_shader_module(module, None) };
    Ok(pipeline)
}

fn normalize_plane(p: Vec4) -> Vec4 {
    let len = Vec3::new(p.x, p.y, p.z).length();
    if len > 0.0 { p / len } else { p }
}

/// Six inward-pointing frustum planes from a Vulkan clip matrix (NDC z 0..1).
#[cfg(test)]
fn sphere_in_frustum(planes: &[Vec4; 6], center: Vec3, radius: f32) -> bool {
    planes
        .iter()
        .all(|p| p.x * center.x + p.y * center.y + p.z * center.z + p.w >= -radius)
}

fn frustum_planes(view_proj: &Mat4) -> [Vec4; 6] {
    let row = |i: usize| {
        Vec4::new(
            view_proj.x_axis[i],
            view_proj.y_axis[i],
            view_proj.z_axis[i],
            view_proj.w_axis[i],
        )
    };
    let (r0, r1, r2, r3) = (row(0), row(1), row(2), row(3));
    [
        normalize_plane(r3 + r0),
        normalize_plane(r3 - r0),
        normalize_plane(r3 + r1),
        normalize_plane(r3 - r1),
        normalize_plane(r2),
        normalize_plane(r3 - r2),
    ]
}

fn descriptor_layout(
    device: &ash::Device,
    bindings: &[(u32, vk::DescriptorType)],
) -> Result<vk::DescriptorSetLayout, String> {
    let bindings: Vec<vk::DescriptorSetLayoutBinding> = bindings
        .iter()
        .map(|(binding, ty)| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(*binding)
                .descriptor_type(*ty)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
        })
        .collect();
    let info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
    unsafe { device.create_descriptor_set_layout(&info, None) }
        .map_err(|e| format!("descriptor set layout: {e}"))
}

fn allocate_set(
    device: &ash::Device,
    pool: vk::DescriptorPool,
    layout: vk::DescriptorSetLayout,
) -> Result<vk::DescriptorSet, String> {
    let layouts = [layout];
    let info = vk::DescriptorSetAllocateInfo::default()
        .descriptor_pool(pool)
        .set_layouts(&layouts);
    unsafe { device.allocate_descriptor_sets(&info) }
        .map(|sets| sets[0])
        .map_err(|e| format!("allocate descriptor set: {e}"))
}

fn create_image(
    vk: &VkCore,
    extent: vk::Extent2D,
    format: vk::Format,
    usage: vk::ImageUsageFlags,
) -> Result<(vk::Image, vk::DeviceMemory), String> {
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D {
            width: extent.width,
            height: extent.height,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let image =
        unsafe { vk.device.create_image(&info, None) }.map_err(|e| format!("create_image: {e}"))?;
    let req = unsafe { vk.device.get_image_memory_requirements(image) };
    let memory = vk.allocate(&req, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
    unsafe { vk.device.bind_image_memory(image, memory, 0) }
        .map_err(|e| format!("bind_image_memory: {e}"))?;
    Ok((image, memory))
}

fn create_view(
    device: &ash::Device,
    image: vk::Image,
    format: vk::Format,
    aspect: vk::ImageAspectFlags,
) -> Result<vk::ImageView, String> {
    let info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(
            vk::ImageSubresourceRange::default()
                .aspect_mask(aspect)
                .base_mip_level(0)
                .level_count(1)
                .base_array_layer(0)
                .layer_count(1),
        );
    unsafe { device.create_image_view(&info, None) }.map_err(|e| format!("image view: {e}"))
}

fn create_scene_render_pass(device: &ash::Device) -> Result<vk::RenderPass, String> {
    let color = vk::AttachmentDescription::default()
        .format(HDR_FORMAT)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
        .final_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
    let depth = vk::AttachmentDescription::default()
        .format(DEPTH_FORMAT)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::DONT_CARE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL)
        .final_layout(vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL);
    let attachments = [color, depth];
    let color_ref = [vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
    let depth_ref = vk::AttachmentReference::default()
        .attachment(1)
        .layout(vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL);
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color_ref)
        .depth_stencil_attachment(&depth_ref)];
    let deps = [vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
        )
        .dst_stage_mask(
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
        )
        .src_access_mask(vk::AccessFlags::empty())
        .dst_access_mask(
            vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
        )];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&attachments)
        .subpasses(&subpass)
        .dependencies(&deps);
    unsafe { device.create_render_pass(&info, None) }.map_err(|e| format!("scene render pass: {e}"))
}

fn create_post_render_pass(
    device: &ash::Device,
    format: vk::Format,
    final_layout: vk::ImageLayout,
) -> Result<vk::RenderPass, String> {
    let color = vk::AttachmentDescription::default()
        .format(format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(final_layout);
    let attachments = [color];
    let color_ref = [vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color_ref)];
    let deps = [vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .src_access_mask(vk::AccessFlags::empty())
        .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&attachments)
        .subpasses(&subpass)
        .dependencies(&deps);
    unsafe { device.create_render_pass(&info, None) }.map_err(|e| format!("post render pass: {e}"))
}

fn create_shadow_render_pass(device: &ash::Device) -> Result<vk::RenderPass, String> {
    let depth = vk::AttachmentDescription::default()
        .format(SHADOW_FORMAT)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL)
        .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
    let attachments = [depth];
    let depth_ref = vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL);
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .depth_stencil_attachment(&depth_ref)];
    let deps = [vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
        .dst_stage_mask(vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
        .src_access_mask(vk::AccessFlags::empty())
        .dst_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&attachments)
        .subpasses(&subpass)
        .dependencies(&deps);
    unsafe { device.create_render_pass(&info, None) }
        .map_err(|e| format!("shadow render pass: {e}"))
}

fn create_framebuffer(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    views: &[vk::ImageView],
    extent: vk::Extent2D,
) -> Result<vk::Framebuffer, String> {
    let info = vk::FramebufferCreateInfo::default()
        .render_pass(render_pass)
        .attachments(views)
        .width(extent.width)
        .height(extent.height)
        .layers(1);
    unsafe { device.create_framebuffer(&info, None) }.map_err(|e| format!("framebuffer: {e}"))
}

#[allow(clippy::too_many_arguments)]
fn write_frame_descriptor(
    device: &ash::Device,
    set: vk::DescriptorSet,
    buffer: vk::Buffer,
    buffer_size: u64,
    shadow_sampler: vk::Sampler,
    shadow_view: vk::ImageView,
) {
    let buffer_info = [vk::DescriptorBufferInfo::default()
        .buffer(buffer)
        .offset(0)
        .range(buffer_size)];
    let image_info = [vk::DescriptorImageInfo::default()
        .sampler(shadow_sampler)
        .image_view(shadow_view)
        .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let writes = [
        vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .buffer_info(&buffer_info),
        vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(1)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&image_info),
    ];
    unsafe { device.update_descriptor_sets(&writes, &[]) };
}

/// Depth-only pipeline for the directional shadow map (no colour attachments).
fn create_depth_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    vert_spv: &[u8],
    frag_spv: &[u8],
) -> Result<vk::Pipeline, String> {
    let vert = shader_module(device, vert_spv)?;
    let frag = shader_module(device, frag_spv)?;
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vert)
            .name(c"main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(frag)
            .name(c"main"),
    ];
    let binding = vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(std::mem::size_of::<fabr_asset::MeshVertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX);
    let box_pos = vk::VertexInputAttributeDescription::default()
        .location(0)
        .binding(0)
        .format(vk::Format::R32G32B32_SFLOAT)
        .offset(0);
    let instance_binding = vk::VertexInputBindingDescription::default()
        .binding(1)
        .stride(std::mem::size_of::<Mat4>() as u32)
        .input_rate(vk::VertexInputRate::INSTANCE);
    let attrs = [
        box_pos,
        vk::VertexInputAttributeDescription::default()
            .location(3)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(4)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(16),
        vk::VertexInputAttributeDescription::default()
            .location(5)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(32),
        vk::VertexInputAttributeDescription::default()
            .location(6)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(48),
    ];
    let bindings = [binding, instance_binding];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::BACK)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0)
        .depth_bias_enable(true)
        .depth_bias_constant_factor(1.25)
        .depth_bias_slope_factor(1.75);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(vk::CompareOp::LESS);
    let color_blends: [vk::PipelineColorBlendAttachmentState; 0] = [];
    let color_blend_state =
        vk::PipelineColorBlendStateCreateInfo::default().attachments(&color_blends);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&rasterizer)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth_stencil)
        .color_blend_state(&color_blend_state)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0);
    let pipeline =
        unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) }
            .map_err(|(_, e)| format!("shadow pipeline: {e}"))?[0];
    unsafe {
        device.destroy_shader_module(vert, None);
        device.destroy_shader_module(frag, None);
    }
    Ok(pipeline)
}

/// Alpha-blended, depth-test/no-write pipeline for 2D sprites.
fn create_sprite_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    vert_spv: &[u8],
    frag_spv: &[u8],
) -> Result<vk::Pipeline, String> {
    let vert = shader_module(device, vert_spv)?;
    let frag = shader_module(device, frag_spv)?;
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vert)
            .name(c"main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(frag)
            .name(c"main"),
    ];
    let binding = vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(std::mem::size_of::<fabr_asset::MeshVertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX);
    let attrs = [
        vk::VertexInputAttributeDescription::default()
            .location(0)
            .binding(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(1)
            .binding(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(12),
        vk::VertexInputAttributeDescription::default()
            .location(2)
            .binding(0)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(24),
    ];
    let instance_binding = vk::VertexInputBindingDescription::default()
        .binding(1)
        .stride(std::mem::size_of::<Mat4>() as u32)
        .input_rate(vk::VertexInputRate::INSTANCE);
    let attrs = [
        attrs[0],
        attrs[1],
        attrs[2],
        vk::VertexInputAttributeDescription::default()
            .location(3)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(4)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(16),
        vk::VertexInputAttributeDescription::default()
            .location(5)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(32),
        vk::VertexInputAttributeDescription::default()
            .location(6)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(48),
    ];
    let bindings = [binding, instance_binding];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(false)
        .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
    let color_blend = vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::RGBA)
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .alpha_blend_op(vk::BlendOp::ADD);
    let color_blends = [color_blend];
    let color_blend_state =
        vk::PipelineColorBlendStateCreateInfo::default().attachments(&color_blends);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&rasterizer)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth_stencil)
        .color_blend_state(&color_blend_state)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0);
    let pipeline =
        unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) }
            .map_err(|(_, e)| format!("sprite pipeline: {e}"))?[0];
    unsafe {
        device.destroy_shader_module(vert, None);
        device.destroy_shader_module(frag, None);
    }
    Ok(pipeline)
}

/// Fullscreen-triangle pipeline for the post-process pass.
fn create_fullscreen_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    vert_spv: &[u8],
    frag_spv: &[u8],
) -> Result<vk::Pipeline, String> {
    let vert = shader_module(device, vert_spv)?;
    let frag = shader_module(device, frag_spv)?;
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vert)
            .name(c"main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(frag)
            .name(c"main"),
    ];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let color_blend = vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::RGBA)
        .blend_enable(false);
    let color_blends = [color_blend];
    let color_blend_state =
        vk::PipelineColorBlendStateCreateInfo::default().attachments(&color_blends);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&rasterizer)
        .multisample_state(&multisample)
        .color_blend_state(&color_blend_state)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0);
    let pipeline =
        unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) }
            .map_err(|(_, e)| format!("post pipeline: {e}"))?[0];
    unsafe {
        device.destroy_shader_module(vert, None);
        device.destroy_shader_module(frag, None);
    }
    Ok(pipeline)
}

fn create_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    vert_spv: &[u8],
    frag_spv: &[u8],
) -> Result<vk::Pipeline, String> {
    let vert = shader_module(device, vert_spv)?;
    let frag = shader_module(device, frag_spv)?;

    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vert)
            .name(c"main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(frag)
            .name(c"main"),
    ];
    let binding = vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(std::mem::size_of::<fabr_asset::MeshVertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX);
    let attrs = [
        vk::VertexInputAttributeDescription::default()
            .location(0)
            .binding(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(1)
            .binding(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(12),
        vk::VertexInputAttributeDescription::default()
            .location(2)
            .binding(0)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(24),
    ];
    let instance_binding = vk::VertexInputBindingDescription::default()
        .binding(1)
        .stride(std::mem::size_of::<Mat4>() as u32)
        .input_rate(vk::VertexInputRate::INSTANCE);
    let attrs = [
        attrs[0],
        attrs[1],
        attrs[2],
        vk::VertexInputAttributeDescription::default()
            .location(3)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(4)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(16),
        vk::VertexInputAttributeDescription::default()
            .location(5)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(32),
        vk::VertexInputAttributeDescription::default()
            .location(6)
            .binding(1)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(48),
    ];
    let bindings = [binding, instance_binding];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(vk::CompareOp::LESS);
    let color_blend = vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::RGBA)
        .blend_enable(false);
    let color_blends = [color_blend];
    let color_blend_state =
        vk::PipelineColorBlendStateCreateInfo::default().attachments(&color_blends);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);

    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&rasterizer)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth_stencil)
        .color_blend_state(&color_blend_state)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0);
    let pipeline =
        unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) }
            .map_err(|(_, e)| format!("scene pipeline: {e}"))?[0];
    unsafe {
        device.destroy_shader_module(vert, None);
        device.destroy_shader_module(frag, None);
    }
    Ok(pipeline)
}

fn shader_module(device: &ash::Device, words: &[u8]) -> Result<vk::ShaderModule, String> {
    if !words.len().is_multiple_of(4) {
        return Err("shader SPIR-V length is not a multiple of 4".to_owned());
    }
    let code: Vec<u32> = words
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    let info = vk::ShaderModuleCreateInfo::default().code(&code);
    unsafe { device.create_shader_module(&info, None) }.map_err(|e| format!("shader module: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fabr_math::camera::rh::proj::vulkan;

    #[test]
    fn frustum_culls_behind_and_keeps_visible_spheres() {
        let view = look_at_mat4(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y);
        let proj = vulkan::perspective(60f32.to_radians(), 16.0 / 9.0, 0.1, 100.0);
        let planes = frustum_planes(&(proj * view));
        assert!(sphere_in_frustum(&planes, Vec3::ZERO, 0.5));
        assert!(sphere_in_frustum(&planes, Vec3::new(0.0, 0.0, 4.0), 0.5));
        assert!(
            !sphere_in_frustum(&planes, Vec3::new(0.0, 0.0, 6.0), 0.5),
            "behind camera"
        );
        assert!(
            !sphere_in_frustum(&planes, Vec3::new(50.0, 0.0, 0.0), 0.5),
            "far right"
        );
        let far_planes =
            frustum_planes(&(vulkan::perspective(60f32.to_radians(), 1.0, 0.1, 10.0) * view));
        assert!(
            !sphere_in_frustum(&far_planes, Vec3::new(0.0, 0.0, -20.0), 0.5),
            "beyond far plane"
        );
    }
}
