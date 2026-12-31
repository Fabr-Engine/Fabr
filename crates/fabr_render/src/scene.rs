//! Offscreen scene target and the lit mesh pass.

use ash::vk;
use fabr_math::camera::rh::{proj::vulkan, view::look_at_mat4};
use fabr_math::{Mat4, Vec3};

use crate::gpu::{GpuBuffer, VkCore, cmd_image_barrier};

pub const COLOR_FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
pub const DEPTH_FORMAT: vk::Format = vk::Format::D32_SFLOAT;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CubeVertex {
    pos: [f32; 3],
    normal: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ScenePush {
    mvp: [[f32; 4]; 4],
    color: [f32; 4],
    light: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimitiveKind {
    Cube,
    Sphere,
    Plane,
}

impl PrimitiveKind {
    const ALL: [PrimitiveKind; 3] = [
        PrimitiveKind::Cube,
        PrimitiveKind::Sphere,
        PrimitiveKind::Plane,
    ];

    fn slot(self) -> usize {
        match self {
            PrimitiveKind::Cube => 0,
            PrimitiveKind::Sphere => 1,
            PrimitiveKind::Plane => 2,
        }
    }
}

/// One mesh instance for the scene pass. `model` is the world matrix.
pub struct DrawItem {
    pub primitive: PrimitiveKind,
    pub model: Mat4,
    pub color: [f32; 4],
}

struct GpuMesh {
    vertex_buffer: GpuBuffer,
    index_buffer: GpuBuffer,
    index_count: u32,
}

pub struct ViewportTarget {
    pub extent: vk::Extent2D,
    pub color_image: vk::Image,
    color_memory: vk::DeviceMemory,
    pub color_view: vk::ImageView,
    depth_image: vk::Image,
    depth_memory: vk::DeviceMemory,
    depth_view: vk::ImageView,
    framebuffer: vk::Framebuffer,
    color_layout: vk::ImageLayout,
    depth_layout: vk::ImageLayout,
}

pub struct ScenePass {
    render_pass: vk::RenderPass,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    meshes: [GpuMesh; 3],
    pub target: Option<ViewportTarget>,
    pub sampler: vk::Sampler,
}

impl ScenePass {
    pub fn new(vk: &VkCore) -> Result<Self, String> {
        let render_pass = create_render_pass(&vk.device)?;
        let (pipeline_layout, pipeline) = create_pipeline(&vk.device, render_pass)?;

        let mut meshes = Vec::with_capacity(3);
        for kind in PrimitiveKind::ALL {
            let (vertices, indices) = match kind {
                PrimitiveKind::Cube => cube_mesh(),
                PrimitiveKind::Sphere => sphere_mesh(24, 16),
                PrimitiveKind::Plane => plane_mesh(1.0),
            };
            let vertex_buffer = vk.create_buffer(
                vk::BufferUsageFlags::VERTEX_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                bytemuck::cast_slice(&vertices),
            )?;
            let index_buffer = vk.create_buffer(
                vk::BufferUsageFlags::INDEX_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                bytemuck::cast_slice(&indices),
            )?;
            meshes.push(GpuMesh {
                vertex_buffer,
                index_buffer,
                index_count: indices.len() as u32,
            });
        }
        let Ok(meshes) = <[GpuMesh; 3]>::try_from(meshes) else {
            return Err("primitive mesh table is incomplete".to_owned());
        };

        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        let sampler = unsafe { vk.device.create_sampler(&sampler_info, None) }
            .map_err(|e| format!("scene sampler: {e}"))?;

        Ok(Self {
            render_pass,
            pipeline_layout,
            pipeline,
            meshes,
            target: None,
            sampler,
        })
    }

    /// Makes sure the offscreen target exists at the requested pixel size.
    pub fn ensure_target(&mut self, vk: &VkCore, width: u32, height: u32) -> Result<(), String> {
        let width = width.max(16);
        let height = height.max(16);
        if let Some(t) = &self.target
            && t.extent.width == width
            && t.extent.height == height
        {
            return Ok(());
        }
        if let Some(old) = self.target.take() {
            unsafe {
                vk.device
                    .device_wait_idle()
                    .map_err(|e| format!("wait idle: {e}"))?;
                vk.device.destroy_framebuffer(old.framebuffer, None);
                vk.device.destroy_image_view(old.color_view, None);
                vk.device.destroy_image_view(old.depth_view, None);
                vk.device.destroy_image(old.color_image, None);
                vk.device.destroy_image(old.depth_image, None);
                vk.device.free_memory(old.color_memory, None);
                vk.device.free_memory(old.depth_memory, None);
            }
        }
        let extent = vk::Extent2D { width, height };
        let (color_image, color_memory) = create_image(
            vk,
            extent,
            COLOR_FORMAT,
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
            COLOR_FORMAT,
            vk::ImageAspectFlags::COLOR,
        )?;
        let depth_view = create_view(
            &vk.device,
            depth_image,
            DEPTH_FORMAT,
            vk::ImageAspectFlags::DEPTH,
        )?;
        let attachments = [color_view, depth_view];
        let fb_info = vk::FramebufferCreateInfo::default()
            .render_pass(self.render_pass)
            .attachments(&attachments)
            .width(extent.width)
            .height(extent.height)
            .layers(1);
        let framebuffer = unsafe { vk.device.create_framebuffer(&fb_info, None) }
            .map_err(|e| format!("viewport framebuffer: {e}"))?;

        self.target = Some(ViewportTarget {
            extent,
            color_image,
            color_memory,
            color_view,
            depth_image,
            depth_memory,
            depth_view,
            framebuffer,
            color_layout: vk::ImageLayout::UNDEFINED,
            depth_layout: vk::ImageLayout::UNDEFINED,
        });
        Ok(())
    }

    pub fn record(
        &mut self,
        vk: &VkCore,
        cmd: vk::CommandBuffer,
        draws: &[DrawItem],
        light_dir: [f32; 3],
    ) {
        let Some(target) = self.target.as_mut() else {
            return;
        };
        let extent = target.extent;

        cmd_image_barrier(
            &vk.device,
            cmd,
            target.color_image,
            target.color_layout,
            vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::AccessFlags::empty(),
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
                    float32: [0.055, 0.06, 0.07, 1.0],
                },
            },
            vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            },
        ];
        let rp_begin = vk::RenderPassBeginInfo::default()
            .render_pass(self.render_pass)
            .framebuffer(target.framebuffer)
            .render_area(vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent,
            })
            .clear_values(&clear_values);

        let aspect = extent.width as f32 / extent.height as f32;
        let view = look_at_mat4(Vec3::new(1.9, 1.35, 2.5), Vec3::ZERO, Vec3::Y);
        let proj = vulkan::perspective(45f32.to_radians(), aspect, 0.1, 100.0);
        let view_proj = proj * view;
        let to_light = -Vec3::from_array(light_dir).normalize_or_zero();

        let viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: extent.width as f32,
            height: extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let scissor = vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent,
        };

        unsafe {
            vk.device
                .cmd_begin_render_pass(cmd, &rp_begin, vk::SubpassContents::INLINE);
            vk.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            vk.device.cmd_set_viewport(cmd, 0, &[viewport]);
            vk.device.cmd_set_scissor(cmd, 0, &[scissor]);
        }

        for draw in draws {
            let mesh = &self.meshes[draw.primitive.slot()];
            let mvp = view_proj * draw.model;
            let push = ScenePush {
                mvp: mvp.to_cols_array_2d(),
                color: draw.color,
                light: [to_light.x, to_light.y, to_light.z, 0.0],
            };
            unsafe {
                vk.device
                    .cmd_bind_vertex_buffers(cmd, 0, &[mesh.vertex_buffer.buffer], &[0]);
                vk.device.cmd_bind_index_buffer(
                    cmd,
                    mesh.index_buffer.buffer,
                    0,
                    vk::IndexType::UINT32,
                );
                vk.device.cmd_push_constants(
                    cmd,
                    self.pipeline_layout,
                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                    0,
                    bytemuck::bytes_of(&push),
                );
                vk.device
                    .cmd_draw_indexed(cmd, mesh.index_count, 1, 0, 0, 0);
            }
        }

        unsafe { vk.device.cmd_end_render_pass(cmd) };

        // The render pass leaves the colour image in SHADER_READ_ONLY_OPTIMAL.
        target.color_layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
    }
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

fn create_render_pass(device: &ash::Device) -> Result<vk::RenderPass, String> {
    let color = vk::AttachmentDescription::default()
        .format(COLOR_FORMAT)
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

fn create_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
) -> Result<(vk::PipelineLayout, vk::Pipeline), String> {
    let vert_spv = include_bytes!(concat!(env!("OUT_DIR"), "/cube.vert.spv"));
    let frag_spv = include_bytes!(concat!(env!("OUT_DIR"), "/cube.frag.spv"));
    let vert = shader_module(device, vert_spv)?;
    let frag = shader_module(device, frag_spv)?;

    let vert_info = vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::VERTEX)
        .module(vert)
        .name(c"main");
    let frag_info = vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::FRAGMENT)
        .module(frag)
        .name(c"main");

    let binding = vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(std::mem::size_of::<CubeVertex>() as u32)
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
    ];
    let bindings = [binding];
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
    let color_blend_attachments = [color_blend];
    let color_blend_state =
        vk::PipelineColorBlendStateCreateInfo::default().attachments(&color_blend_attachments);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);

    let push_range = vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
        .offset(0)
        .size(std::mem::size_of::<ScenePush>() as u32);
    let push_ranges = [push_range];
    let layout_info = vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&push_ranges);
    let pipeline_layout = unsafe { device.create_pipeline_layout(&layout_info, None) }
        .map_err(|e| format!("scene pipeline layout: {e}"))?;

    let stages = [vert_info, frag_info];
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
        .layout(pipeline_layout)
        .render_pass(render_pass)
        .subpass(0);
    let pipeline =
        unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) }
            .map_err(|(_, e)| format!("scene pipeline: {e}"))?[0];

    unsafe {
        device.destroy_shader_module(vert, None);
        device.destroy_shader_module(frag, None);
    }
    Ok((pipeline_layout, pipeline))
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

fn cube_mesh() -> (Vec<CubeVertex>, Vec<u32>) {
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        (
            [1.0, 0.0, 0.0],
            [
                [0.5, -0.5, -0.5],
                [0.5, -0.5, 0.5],
                [0.5, 0.5, 0.5],
                [0.5, 0.5, -0.5],
            ],
        ),
        (
            [-1.0, 0.0, 0.0],
            [
                [-0.5, -0.5, 0.5],
                [-0.5, -0.5, -0.5],
                [-0.5, 0.5, -0.5],
                [-0.5, 0.5, 0.5],
            ],
        ),
        (
            [0.0, 1.0, 0.0],
            [
                [-0.5, 0.5, -0.5],
                [0.5, 0.5, -0.5],
                [0.5, 0.5, 0.5],
                [-0.5, 0.5, 0.5],
            ],
        ),
        (
            [0.0, -1.0, 0.0],
            [
                [-0.5, -0.5, 0.5],
                [0.5, -0.5, 0.5],
                [0.5, -0.5, -0.5],
                [-0.5, -0.5, -0.5],
            ],
        ),
        (
            [0.0, 0.0, 1.0],
            [
                [-0.5, -0.5, 0.5],
                [0.5, -0.5, 0.5],
                [0.5, 0.5, 0.5],
                [-0.5, 0.5, 0.5],
            ],
        ),
        (
            [0.0, 0.0, -1.0],
            [
                [0.5, -0.5, -0.5],
                [-0.5, -0.5, -0.5],
                [-0.5, 0.5, -0.5],
                [0.5, 0.5, -0.5],
            ],
        ),
    ];
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (normal, corners) in faces {
        let base = vertices.len() as u32;
        for pos in corners {
            vertices.push(CubeVertex { pos, normal });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (vertices, indices)
}

fn plane_mesh(size: f32) -> (Vec<CubeVertex>, Vec<u32>) {
    let h = size * 0.5;
    let n = [0.0, 1.0, 0.0];
    let vertices = vec![
        CubeVertex {
            pos: [-h, 0.0, -h],
            normal: n,
        },
        CubeVertex {
            pos: [-h, 0.0, h],
            normal: n,
        },
        CubeVertex {
            pos: [h, 0.0, h],
            normal: n,
        },
        CubeVertex {
            pos: [h, 0.0, -h],
            normal: n,
        },
    ];
    (vertices, vec![0, 1, 2, 0, 2, 3])
}

fn sphere_mesh(slices: u32, stacks: u32) -> (Vec<CubeVertex>, Vec<u32>) {
    let radius = 0.5;
    let mut vertices = Vec::new();
    for stack in 0..=stacks {
        let phi = std::f32::consts::PI * (stack as f32 / stacks as f32);
        let y = phi.cos();
        let ring = phi.sin();
        for slice in 0..=slices {
            let theta = std::f32::consts::TAU * (slice as f32 / slices as f32);
            let normal = [ring * theta.cos(), y, ring * theta.sin()];
            vertices.push(CubeVertex {
                pos: [normal[0] * radius, normal[1] * radius, normal[2] * radius],
                normal,
            });
        }
    }
    let mut indices = Vec::new();
    let stride = slices + 1;
    for stack in 0..stacks {
        for slice in 0..slices {
            let a = stack * stride + slice;
            let b = a + stride;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    (vertices, indices)
}
