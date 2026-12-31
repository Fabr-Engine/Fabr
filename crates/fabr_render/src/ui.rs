//! egui painter on the raw Vulkan layer.

use std::collections::HashMap;
use std::ops::Range;

use ash::vk;
use egui::epaint::{ImageData, ImageDelta, Primitive, Vertex};
use egui::{ClippedPrimitive, TextureId};

use crate::gpu::{GpuBuffer, VkCore, cmd_image_barrier};

const TEXTURE_FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
const MAX_TEXTURES: u32 = 64;

struct UiTexture {
    size: [usize; 2],
    pixels: Vec<u8>,
    dirty: bool,
    image: Option<vk::Image>,
    memory: Option<vk::DeviceMemory>,
    view: Option<vk::ImageView>,
    descriptor: vk::DescriptorSet,
    layout: vk::ImageLayout,
    gpu_size: [u32; 2],
}

struct ExternalTexture {
    view: vk::ImageView,
    descriptor: vk::DescriptorSet,
}

struct DrawRange {
    indices: Range<u32>,
    clip: egui::Rect,
    texture: TextureId,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct UiPush {
    screen: [f32; 2],
}

pub struct UiPass {
    render_pass: vk::RenderPass,
    set_layout: vk::DescriptorSetLayout,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    sampler: vk::Sampler,
    pool: vk::DescriptorPool,
    textures: HashMap<TextureId, UiTexture>,
    external: HashMap<TextureId, ExternalTexture>,
    vertex_buffer: Option<GpuBuffer>,
    vertex_cap: u64,
    index_buffer: Option<GpuBuffer>,
    index_cap: u64,
}

impl UiPass {
    pub fn new(vk: &VkCore, format: vk::Format) -> Result<Self, String> {
        let bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
        let set_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        let set_layout = unsafe { vk.device.create_descriptor_set_layout(&set_info, None) }
            .map_err(|e| format!("ui descriptor layout: {e}"))?;

        let push_range = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX)
            .offset(0)
            .size(std::mem::size_of::<UiPush>() as u32);
        let set_layouts = [set_layout];
        let push_ranges = [push_range];
        let layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&set_layouts)
            .push_constant_ranges(&push_ranges);
        let pipeline_layout = unsafe { vk.device.create_pipeline_layout(&layout_info, None) }
            .map_err(|e| format!("ui pipeline layout: {e}"))?;

        let pool_sizes = [vk::DescriptorPoolSize {
            ty: vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            descriptor_count: MAX_TEXTURES,
        }];
        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(MAX_TEXTURES)
            .pool_sizes(&pool_sizes);
        let pool = unsafe { vk.device.create_descriptor_pool(&pool_info, None) }
            .map_err(|e| format!("ui descriptor pool: {e}"))?;

        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        let sampler = unsafe { vk.device.create_sampler(&sampler_info, None) }
            .map_err(|e| format!("ui sampler: {e}"))?;

        let render_pass = create_ui_render_pass(&vk.device, format)?;
        let pipeline = create_ui_pipeline(&vk.device, render_pass, pipeline_layout)?;

        Ok(Self {
            render_pass,
            set_layout,
            pipeline_layout,
            pipeline,
            sampler,
            pool,
            textures: HashMap::new(),
            external: HashMap::new(),
            vertex_buffer: None,
            vertex_cap: 0,
            index_buffer: None,
            index_cap: 0,
        })
    }

    pub fn render_pass(&self) -> vk::RenderPass {
        self.render_pass
    }

    pub fn apply_delta(
        &mut self,
        vk: &VkCore,
        id: TextureId,
        delta: ImageDelta,
    ) -> Result<(), String> {
        let ImageDelta { image, pos, .. } = delta;
        let ImageData::Color(color_image) = image;
        let size = color_image.resolution();
        let raw = color_image.as_raw();

        let entry = match self.textures.get_mut(&id) {
            Some(t) => t,
            None => {
                let descriptor = self.allocate_set(vk)?;
                self.textures.insert(
                    id,
                    UiTexture {
                        size: [0, 0],
                        pixels: Vec::new(),
                        dirty: true,
                        image: None,
                        memory: None,
                        view: None,
                        descriptor,
                        layout: vk::ImageLayout::UNDEFINED,
                        gpu_size: [0, 0],
                    },
                );
                self.textures.get_mut(&id).expect("just inserted")
            }
        };

        match pos {
            None => {
                entry.size = size;
                entry.pixels.clear();
                entry.pixels.extend_from_slice(raw);
            }
            Some([px, py]) => {
                let [pw, ph] = size;
                let (fw, fh) = (entry.size[0], entry.size[1]);
                if px + pw > fw || py + ph > fh {
                    return Err(format!(
                        "egui partial texture update {id:?}: patch {size:?} at ({px},{py}) outside {fw}x{fh}"
                    ));
                }
                let src_stride = pw * 4;
                let dst_stride = fw * 4;
                for row in 0..ph {
                    let src = row * src_stride;
                    let dst = (py + row) * dst_stride + px * 4;
                    entry.pixels[dst..dst + src_stride]
                        .copy_from_slice(&raw[src..src + src_stride]);
                }
            }
        }
        entry.dirty = true;
        Ok(())
    }

    pub fn free(&mut self, vk: &VkCore, id: TextureId) {
        if let Some(t) = self.textures.remove(&id) {
            unsafe {
                if let Some(view) = t.view {
                    vk.device.destroy_image_view(view, None);
                }
                if let Some(image) = t.image {
                    vk.device.destroy_image(image, None);
                }
                if let Some(memory) = t.memory {
                    vk.device.free_memory(memory, None);
                }
            }
        }
    }

    /// Points a user texture id at an image view owned by the caller (e.g. the viewport colour image).
    pub fn set_external(
        &mut self,
        vk: &VkCore,
        id: TextureId,
        view: vk::ImageView,
    ) -> Result<(), String> {
        if let Some(e) = self.external.get_mut(&id) {
            if e.view == view {
                return Ok(());
            }
            e.view = view;
            write_descriptor(&vk.device, self.sampler, e.descriptor, view);
            return Ok(());
        }
        let descriptor = self.allocate_set(vk)?;
        write_descriptor(&vk.device, self.sampler, descriptor, view);
        self.external
            .insert(id, ExternalTexture { view, descriptor });
        Ok(())
    }

    fn allocate_set(&self, vk: &VkCore) -> Result<vk::DescriptorSet, String> {
        let layouts = [self.set_layout];
        let info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(self.pool)
            .set_layouts(&layouts);
        unsafe { vk.device.allocate_descriptor_sets(&info) }
            .map(|sets| sets[0])
            .map_err(|e| format!("allocate descriptor set: {e}"))
    }

    fn flush_textures(&mut self, vk: &VkCore) -> Result<(), String> {
        for tex in self.textures.values_mut() {
            if !tex.dirty {
                continue;
            }
            let [w, h] = tex.size;
            if w == 0 || h == 0 {
                continue;
            }
            let needs_new = tex.image.is_none() || tex.gpu_size != [w as u32, h as u32];
            if needs_new || tex.view.is_none() {
                if let Some(view) = tex.view.take() {
                    unsafe { vk.device.destroy_image_view(view, None) };
                }
                if let Some(image) = tex.image.take() {
                    unsafe { vk.device.destroy_image(image, None) };
                }
                if let Some(memory) = tex.memory.take() {
                    unsafe { vk.device.free_memory(memory, None) };
                }
                let info = vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(TEXTURE_FORMAT)
                    .extent(vk::Extent3D {
                        width: w as u32,
                        height: h as u32,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE);
                let image = unsafe { vk.device.create_image(&info, None) }
                    .map_err(|e| format!("ui texture image: {e}"))?;
                let req = unsafe { vk.device.get_image_memory_requirements(image) };
                let memory = vk.allocate(&req, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
                unsafe { vk.device.bind_image_memory(image, memory, 0) }
                    .map_err(|e| format!("ui texture bind: {e}"))?;
                let view_info = vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(TEXTURE_FORMAT)
                    .subresource_range(
                        vk::ImageSubresourceRange::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .base_mip_level(0)
                            .level_count(1)
                            .base_array_layer(0)
                            .layer_count(1),
                    );
                let view = unsafe { vk.device.create_image_view(&view_info, None) }
                    .map_err(|e| format!("ui texture view: {e}"))?;
                tex.image = Some(image);
                tex.memory = Some(memory);
                tex.view = Some(view);
                tex.layout = vk::ImageLayout::UNDEFINED;
                tex.gpu_size = [w as u32, h as u32];
                write_descriptor(&vk.device, self.sampler, tex.descriptor, view);
            }

            // Upload the whole texture from a host-visible staging buffer.
            let staging = vk.create_buffer(
                vk::BufferUsageFlags::TRANSFER_SRC,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                &tex.pixels,
            )?;
            let image = tex.image.expect("texture image");
            let old_layout = tex.layout;
            let region = vk::BufferImageCopy::default()
                .buffer_offset(0)
                .buffer_row_length(0)
                .buffer_image_height(0)
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .mip_level(0)
                        .base_array_layer(0)
                        .layer_count(1),
                )
                .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
                .image_extent(vk::Extent3D {
                    width: w as u32,
                    height: h as u32,
                    depth: 1,
                });
            let device = &vk.device;
            vk.run_once(|cmd| {
                cmd_image_barrier(
                    device,
                    cmd,
                    image,
                    old_layout,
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
            tex.layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
            tex.dirty = false;
        }
        Ok(())
    }

    fn grow_buffer(
        vk: &VkCore,
        slot: &mut Option<GpuBuffer>,
        cap: &mut u64,
        usage: vk::BufferUsageFlags,
        needed: u64,
    ) -> Result<(), String> {
        if *cap >= needed && slot.is_some() {
            return Ok(());
        }
        if let Some(old) = slot.take() {
            old.destroy(&vk.device);
        }
        let cap_new = needed.max(1024).next_power_of_two();
        let buffer = vk.create_buffer(
            usage,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            &vec![0u8; cap_new as usize],
        )?;
        *slot = Some(buffer);
        *cap = cap_new;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        vk: &VkCore,
        cmd: vk::CommandBuffer,
        framebuffer: vk::Framebuffer,
        extent: vk::Extent2D,
        primitives: &[ClippedPrimitive],
        pixels_per_point: f32,
        clear_color: [f32; 4],
    ) -> Result<(), String> {
        self.flush_textures(vk)?;

        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut draws: Vec<DrawRange> = Vec::new();
        for clipped in primitives {
            let Primitive::Mesh(mesh) = &clipped.primitive else {
                continue;
            };
            if mesh.indices.is_empty() || clipped.clip_rect.width() <= 0.0 {
                continue;
            }
            let base = vertices.len() as u32;
            vertices.extend_from_slice(&mesh.vertices);
            let start = indices.len() as u32;
            indices.extend(mesh.indices.iter().map(|i| i + base));
            draws.push(DrawRange {
                indices: start..indices.len() as u32,
                clip: clipped.clip_rect,
                texture: mesh.texture_id,
            });
        }

        let clear = [vk::ClearValue {
            color: vk::ClearColorValue {
                float32: clear_color,
            },
        }];
        let info = vk::RenderPassBeginInfo::default()
            .render_pass(self.render_pass)
            .framebuffer(framebuffer)
            .render_area(vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent,
            })
            .clear_values(&clear);
        if draws.is_empty() {
            unsafe {
                vk.device
                    .cmd_begin_render_pass(cmd, &info, vk::SubpassContents::INLINE);
                vk.device.cmd_end_render_pass(cmd);
            }
            return Ok(());
        }

        Self::grow_buffer(
            vk,
            &mut self.vertex_buffer,
            &mut self.vertex_cap,
            vk::BufferUsageFlags::VERTEX_BUFFER,
            (vertices.len() * std::mem::size_of::<Vertex>()) as u64,
        )?;
        Self::grow_buffer(
            vk,
            &mut self.index_buffer,
            &mut self.index_cap,
            vk::BufferUsageFlags::INDEX_BUFFER,
            (indices.len() * 4) as u64,
        )?;
        let vb = self.vertex_buffer.as_ref().expect("vertex buffer");
        let ib = self.index_buffer.as_ref().expect("index buffer");
        vb.write(&vk.device, bytemuck::cast_slice(&vertices));
        ib.write(&vk.device, bytemuck::cast_slice(&indices));

        let viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: extent.width as f32,
            height: extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let push = UiPush {
            screen: [
                extent.width as f32 / pixels_per_point,
                extent.height as f32 / pixels_per_point,
            ],
        };

        unsafe {
            vk.device
                .cmd_begin_render_pass(cmd, &info, vk::SubpassContents::INLINE);
            vk.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            vk.device.cmd_set_viewport(cmd, 0, &[viewport]);
            vk.device
                .cmd_bind_vertex_buffers(cmd, 0, &[vb.buffer], &[0]);
            vk.device
                .cmd_bind_index_buffer(cmd, ib.buffer, 0, vk::IndexType::UINT32);
            vk.device.cmd_push_constants(
                cmd,
                self.pipeline_layout,
                vk::ShaderStageFlags::VERTEX,
                0,
                bytemuck::bytes_of(&push),
            );
        }

        for draw in &draws {
            let descriptor = if let Some(e) = self.external.get(&draw.texture) {
                Some(e.descriptor)
            } else {
                self.textures.get(&draw.texture).map(|t| t.descriptor)
            };
            let Some(descriptor) = descriptor else {
                continue;
            };
            let x0 = (draw.clip.min.x * pixels_per_point).floor().max(0.0);
            let y0 = (draw.clip.min.y * pixels_per_point).floor().max(0.0);
            let x1 = (draw.clip.max.x * pixels_per_point)
                .ceil()
                .min(extent.width as f32);
            let y1 = (draw.clip.max.y * pixels_per_point)
                .ceil()
                .min(extent.height as f32);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let scissor = vk::Rect2D {
                offset: vk::Offset2D {
                    x: x0 as i32,
                    y: y0 as i32,
                },
                extent: vk::Extent2D {
                    width: (x1 - x0) as u32,
                    height: (y1 - y0) as u32,
                },
            };
            unsafe {
                vk.device.cmd_set_scissor(cmd, 0, &[scissor]);
                vk.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.pipeline_layout,
                    0,
                    &[descriptor],
                    &[],
                );
                vk.device.cmd_draw_indexed(
                    cmd,
                    draw.indices.end - draw.indices.start,
                    1,
                    draw.indices.start,
                    0,
                    0,
                );
            }
        }

        unsafe { vk.device.cmd_end_render_pass(cmd) };
        Ok(())
    }
}

impl Drop for UiPass {
    fn drop(&mut self) {
        // Vulkan objects are torn down when the process exits; device teardown in VkCore drops them.
    }
}

fn create_ui_render_pass(
    device: &ash::Device,
    format: vk::Format,
) -> Result<vk::RenderPass, String> {
    let attachment = vk::AttachmentDescription::default()
        .format(format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL);
    let color_ref = [vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color_ref)];
    let attachments = [attachment];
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
    unsafe { device.create_render_pass(&info, None) }.map_err(|e| format!("ui render pass: {e}"))
}

fn create_ui_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
) -> Result<vk::Pipeline, String> {
    let vert_spv = include_bytes!(concat!(env!("OUT_DIR"), "/ui.vert.spv"));
    let frag_spv = include_bytes!(concat!(env!("OUT_DIR"), "/ui.frag.spv"));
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
        .stride(std::mem::size_of::<Vertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX);
    let attrs = [
        vk::VertexInputAttributeDescription::default()
            .location(0)
            .binding(0)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(1)
            .binding(0)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(8),
        vk::VertexInputAttributeDescription::default()
            .location(2)
            .binding(0)
            .format(vk::Format::R8G8B8A8_UNORM)
            .offset(16),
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
    let color_blend = vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::RGBA)
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::ONE)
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
        .color_blend_state(&color_blend_state)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0);
    let pipeline =
        unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) }
            .map_err(|(_, e)| format!("ui pipeline: {e}"))?[0];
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

fn write_descriptor(
    device: &ash::Device,
    sampler: vk::Sampler,
    set: vk::DescriptorSet,
    view: vk::ImageView,
) {
    let images = [vk::DescriptorImageInfo::default()
        .sampler(sampler)
        .image_view(view)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let writes = [vk::WriteDescriptorSet::default()
        .dst_set(set)
        .dst_binding(0)
        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
        .image_info(&images)];
    unsafe { device.update_descriptor_sets(&writes, &[]) };
}
