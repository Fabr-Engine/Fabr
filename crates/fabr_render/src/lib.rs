//! Fabr's Vulkan renderer: swapchain, offscreen scene target and the egui painter.

pub mod gpu;
pub mod scene;
pub mod swapchain;
pub mod ui;

use ash::vk;
use egui::ClippedPrimitive;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::gpu::{GpuBuffer, VkCore, cmd_image_barrier};
use crate::scene::ScenePass;
use crate::swapchain::Swapchain;
use crate::ui::UiPass;

/// Texture id under which the 3D viewport image is exposed to egui.
pub const VIEWPORT_TEXTURE_ID: egui::TextureId = egui::TextureId::User(1);

pub use scene::{
    CameraView, DrawItem, MATERIAL_DEFAULT, MESH_CUBE, MESH_PLANE, MESH_QUAD, MESH_SPHERE,
    TEXTURE_WHITE,
};

const CLEAR_COLOR: [f32; 4] = [0.043, 0.045, 0.05, 1.0];

pub struct FrameRequest<'a> {
    pub primitives: &'a [ClippedPrimitive],
    pub textures_delta: &'a egui::TexturesDelta,
    pub pixels_per_point: f32,
    pub viewport_pixels: Option<(u32, u32)>,
    pub draws: &'a [DrawItem],
    /// Draw-list change counter. When `Some` and unchanged, the renderer skips re-hashing
    /// and re-culling the draws. `None` hashes the list itself (editor).
    pub draws_revision: Option<u64>,
    pub light_dir: [f32; 3],
    pub light_color: [f32; 3],
    pub ambient: [f32; 3],
    pub camera: Option<CameraView>,
    pub capture: bool,
}

pub struct FrameCapture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct Renderer {
    vk: VkCore,
    swapchain: Swapchain,
    ui: UiPass,
    scene: ScenePass,
    fence: vk::Fence,
    sem_acquire: vk::Semaphore,
    sem_render: vk::Semaphore,
    cmd: vk::CommandBuffer,
    capture_buffer: Option<GpuBuffer>,
    capture_cap: u64,
    width: u32,
    height: u32,
    last_pre_present_ms: f64,
    last_draw_calls: usize,
    direct: bool,
    query_pool: vk::QueryPool,
    timestamp_period_ns: f32,
    gpu_stats: [f64; 5],
    gpu_samples: u64,
    pending_queries: bool,
    pub device_name: String,
}

/// Average per-frame timings collected since the last `take_pass_stats` call.
#[derive(Clone, Copy, Debug, Default)]
pub struct PassStats {
    pub gpu_cull_ms: f64,
    pub gpu_shadow_ms: f64,
    pub gpu_main_ms: f64,
    pub gpu_post_ms: f64,
    pub gpu_total_ms: f64,
    pub cpu_setup_ms: f64,
    pub cpu_sort_ms: f64,
    pub cpu_upload_ms: f64,
    pub cpu_record_ms: f64,
    pub samples: u64,
}

impl Renderer {
    pub fn new<W: HasDisplayHandle + HasWindowHandle>(
        window: &W,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        Self::new_with_mode(window, width, height, false)
    }

    /// Player-mode renderer: post-processed frame goes straight into the swapchain image,
    /// skipping the offscreen output target and the egui UI pass.
    pub fn new_direct<W: HasDisplayHandle + HasWindowHandle>(
        window: &W,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        Self::new_with_mode(window, width, height, true)
    }

    fn new_with_mode<W: HasDisplayHandle + HasWindowHandle>(
        window: &W,
        width: u32,
        height: u32,
        direct: bool,
    ) -> Result<Self, String> {
        let vk = VkCore::new(window)?;
        let ui = UiPass::new(&vk, vk.surface_format.format)?;
        let scene = ScenePass::new(&vk, vk.surface_format.format)?;
        let swapchain = Swapchain::new(
            &vk,
            width,
            height,
            if direct {
                scene.direct_render_pass()
            } else {
                ui.render_pass()
            },
        )?;

        let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        let fence = unsafe { vk.device.create_fence(&fence_info, None) }
            .map_err(|e| format!("create_fence: {e}"))?;
        let sem_info = vk::SemaphoreCreateInfo::default();
        let sem_acquire = unsafe { vk.device.create_semaphore(&sem_info, None) }
            .map_err(|e| format!("create_semaphore: {e}"))?;
        let sem_render = unsafe { vk.device.create_semaphore(&sem_info, None) }
            .map_err(|e| format!("create_semaphore: {e}"))?;

        let alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(vk.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let cmd = unsafe { vk.device.allocate_command_buffers(&alloc) }
            .map_err(|e| format!("allocate_command_buffers: {e}"))?[0];

        let query_info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(5);
        let query_pool = unsafe { vk.device.create_query_pool(&query_info, None) }
            .map_err(|e| format!("query pool: {e}"))?;
        let timestamp_period_ns = unsafe {
            vk.instance
                .get_physical_device_properties(vk.physical_device)
        }
        .limits
        .timestamp_period;
        let device_name = vk.device_name.clone();
        Ok(Self {
            vk,
            swapchain,
            ui,
            scene,
            fence,
            sem_acquire,
            sem_render,
            cmd,
            capture_buffer: None,
            capture_cap: 0,
            width,
            height,
            last_pre_present_ms: 0.0,
            last_draw_calls: 0,
            direct,
            query_pool,
            timestamp_period_ns,
            gpu_stats: [0.0; 5],
            gpu_samples: 0,
            pending_queries: false,
            device_name,
        })
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    pub fn present_mode(&self) -> String {
        format!("{:?}", self.vk.present_mode)
    }

    /// Milliseconds spent in the last frame up to (not including) `queue_present`:
    /// fence wait, asset sync, acquire, command recording and submit.
    pub fn last_pre_present_ms(&self) -> f64 {
        self.last_pre_present_ms
    }

    /// Draw calls issued by the last frame's scene pass (instanced batches after culling).
    pub fn last_draw_calls(&self) -> usize {
        self.last_draw_calls
    }

    /// Averages GPU per-pass (timestamp queries) and CPU per-phase timings since the last
    /// call, then resets the accumulators.
    pub fn take_pass_stats(&mut self) -> PassStats {
        let mut stats = PassStats::default();
        if self.gpu_samples > 0 {
            let n = self.gpu_samples as f64;
            stats.gpu_cull_ms = self.gpu_stats[0] / n;
            stats.gpu_shadow_ms = self.gpu_stats[1] / n;
            stats.gpu_main_ms = self.gpu_stats[2] / n;
            stats.gpu_post_ms = self.gpu_stats[3] / n;
            stats.gpu_total_ms = self.gpu_stats[4] / n;
            stats.samples = self.gpu_samples;
        }
        self.gpu_stats = [0.0; 5];
        self.gpu_samples = 0;
        let cpu = self.scene.take_cpu_stats();
        stats.cpu_setup_ms = cpu[0];
        stats.cpu_sort_ms = cpu[1];
        stats.cpu_upload_ms = cpu[2];
        stats.cpu_record_ms = cpu[3];
        stats
    }

    pub fn size(&self) -> (u32, u32) {
        (self.swapchain.extent.width, self.swapchain.extent.height)
    }

    pub fn sync_mesh(&mut self, key: u64, mesh: &fabr_asset::MeshData) -> Result<(), String> {
        self.wait_idle()?;
        self.scene.sync_mesh(&self.vk, key, mesh)
    }

    pub fn remove_mesh(&mut self, key: u64) {
        if self.wait_idle().is_ok() {
            self.scene.remove_mesh(&self.vk, key);
        }
    }

    pub fn sync_texture(
        &mut self,
        key: u64,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), String> {
        self.wait_idle()?;
        self.scene.sync_texture(&self.vk, key, width, height, rgba)
    }

    pub fn remove_texture(&mut self, key: u64) {
        if self.wait_idle().is_ok() {
            self.scene.remove_texture(&self.vk, key);
        }
    }

    pub fn sync_material(
        &mut self,
        key: u64,
        material: &fabr_asset::Material,
        texture: Option<u64>,
    ) -> Result<(), String> {
        self.wait_idle()?;
        self.scene.sync_material(&self.vk, key, material, texture)
    }

    /// Waits for the device once, then uploads a batch of materials (first-frame setup).
    pub fn sync_materials(
        &mut self,
        items: &[(u64, &fabr_asset::Material, Option<u64>)],
    ) -> Result<(), String> {
        self.wait_idle()?;
        for (key, material, texture) in items {
            self.scene
                .sync_material(&self.vk, *key, material, *texture)?;
        }
        Ok(())
    }

    pub fn remove_material(&mut self, key: u64) {
        if self.wait_idle().is_ok() {
            self.scene.remove_material(&self.vk, key);
        }
    }

    pub fn wait_idle(&self) -> Result<(), String> {
        unsafe { self.vk.device.device_wait_idle() }.map_err(|e| format!("wait idle: {e}"))
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.width = width;
        self.height = height;
        let _ = self.recreate_swapchain();
    }

    fn recreate_swapchain(&mut self) -> Result<(), String> {
        unsafe { self.vk.device.device_wait_idle() }.map_err(|e| format!("wait idle: {e}"))?;
        self.swapchain.destroy(&self.vk);
        let render_pass = if self.direct {
            self.scene.direct_render_pass()
        } else {
            self.ui.render_pass()
        };
        self.swapchain = Swapchain::new(&self.vk, self.width, self.height, render_pass)?;
        Ok(())
    }

    fn ensure_capture_buffer(&mut self, bytes: u64) -> Result<(), String> {
        if self.capture_cap >= bytes && self.capture_buffer.is_some() {
            return Ok(());
        }
        if let Some(old) = self.capture_buffer.take() {
            old.destroy(&self.vk.device);
        }
        let buffer = self.vk.create_buffer(
            vk::BufferUsageFlags::TRANSFER_DST,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            &vec![0u8; bytes as usize],
        )?;
        self.capture_buffer = Some(buffer);
        self.capture_cap = bytes;
        Ok(())
    }

    pub fn render(&mut self, req: FrameRequest<'_>) -> Result<Option<FrameCapture>, String> {
        let trace = std::env::var("FABR_RENDER_TRACE").is_ok();
        let t0 = std::time::Instant::now();
        if self.pending_queries {
            let mut ticks = [0u64; 5];
            let read = unsafe {
                self.vk.device.get_query_pool_results(
                    self.query_pool,
                    0,
                    &mut ticks,
                    vk::QueryResultFlags::empty(),
                )
            };
            if read.is_ok() {
                let ms = |a: u64, b: u64| {
                    (b.saturating_sub(a) as f64) * f64::from(self.timestamp_period_ns) / 1e6
                };
                self.gpu_stats[0] += ms(ticks[0], ticks[1]);
                self.gpu_stats[1] += ms(ticks[1], ticks[2]);
                self.gpu_stats[2] += ms(ticks[2], ticks[3]);
                self.gpu_stats[3] += ms(ticks[3], ticks[4]);
                self.gpu_stats[4] += ms(ticks[0], ticks[4]);
                self.gpu_samples += 1;
            }
            self.pending_queries = false;
        }
        unsafe {
            self.vk
                .device
                .wait_for_fences(&[self.fence], true, u64::MAX)
                .map_err(|e| format!("wait_for_fences: {e}"))?;
            self.vk
                .device
                .reset_fences(&[self.fence])
                .map_err(|e| format!("reset_fences: {e}"))?;
        }
        let t_wait = t0.elapsed().as_secs_f64() * 1000.0;

        for (id, deltas) in &req.textures_delta.set {
            for delta in deltas {
                self.ui.apply_delta(&self.vk, *id, delta.clone())?;
            }
        }
        for id in &req.textures_delta.free {
            self.ui.free(&self.vk, *id);
        }

        if let Some((w, h)) = req.viewport_pixels {
            self.scene.ensure_target(&self.vk, w, h)?;
            if let Some(view) = self.scene.output_view() {
                self.ui.set_external(&self.vk, VIEWPORT_TEXTURE_ID, view)?;
            }
        }

        let t_assets = t0.elapsed().as_secs_f64() * 1000.0;
        let (image_index, suboptimal) = match unsafe {
            self.vk.swapchain_fn.acquire_next_image(
                self.swapchain.handle,
                u64::MAX,
                self.sem_acquire,
                vk::Fence::null(),
            )
        } {
            Ok((index, sub)) => (index, sub),
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.recreate_swapchain()?;
                return Ok(None);
            }
            Err(e) => return Err(format!("acquire_next_image: {e}")),
        };

        let t_acquire = t0.elapsed().as_secs_f64() * 1000.0;
        let extent = self.swapchain.extent;
        let image = self.swapchain.images[image_index as usize];
        let framebuffer = self.swapchain.framebuffers[image_index as usize];

        unsafe {
            self.vk
                .device
                .reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())
                .map_err(|e| format!("reset_command_buffer: {e}"))?;
            let begin = vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.vk
                .device
                .begin_command_buffer(self.cmd, &begin)
                .map_err(|e| format!("begin_command_buffer: {e}"))?;
            self.vk
                .device
                .cmd_reset_query_pool(self.cmd, self.query_pool, 0, 5);
        }

        self.last_draw_calls = 0;
        if self.direct {
            self.last_draw_calls = self.scene.record(
                &self.vk,
                self.cmd,
                req.draws,
                req.light_dir,
                req.light_color,
                req.ambient,
                req.camera,
                req.draws_revision,
                Some((framebuffer, extent)),
                self.query_pool,
            );
            self.pending_queries = true;
        } else {
            if req.viewport_pixels.is_some() {
                self.last_draw_calls = self.scene.record(
                    &self.vk,
                    self.cmd,
                    req.draws,
                    req.light_dir,
                    req.light_color,
                    req.ambient,
                    req.camera,
                    req.draws_revision,
                    None,
                    self.query_pool,
                );
                self.pending_queries = true;
            }
            self.ui.record(
                &self.vk,
                self.cmd,
                framebuffer,
                extent,
                req.primitives,
                req.pixels_per_point,
                CLEAR_COLOR,
            )?;
        }

        // The UI render pass leaves the swapchain image in TRANSFER_SRC_OPTIMAL.
        if req.capture {
            let bytes = u64::from(extent.width) * u64::from(extent.height) * 4;
            self.ensure_capture_buffer(bytes)?;
            let buffer = self.capture_buffer.as_ref().expect("capture buffer");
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
                    width: extent.width,
                    height: extent.height,
                    depth: 1,
                });
            unsafe {
                self.vk.device.cmd_copy_image_to_buffer(
                    self.cmd,
                    image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    buffer.buffer,
                    &[region],
                );
            }
        }

        cmd_image_barrier(
            &self.vk.device,
            self.cmd,
            image,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            vk::ImageLayout::PRESENT_SRC_KHR,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::BOTTOM_OF_PIPE,
            vk::AccessFlags::TRANSFER_READ,
            vk::AccessFlags::empty(),
            vk::ImageAspectFlags::COLOR,
        );

        unsafe {
            self.vk
                .device
                .end_command_buffer(self.cmd)
                .map_err(|e| format!("end_command_buffer: {e}"))?;
        }

        let t_record = t0.elapsed().as_secs_f64() * 1000.0;
        let wait_stage = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
        let wait_sems = [self.sem_acquire];
        let cmd_bufs = [self.cmd];
        let signal_sems = [self.sem_render];
        let submit = vk::SubmitInfo::default()
            .wait_semaphores(&wait_sems)
            .wait_dst_stage_mask(&wait_stage)
            .command_buffers(&cmd_bufs)
            .signal_semaphores(&signal_sems);
        unsafe {
            self.vk
                .device
                .queue_submit(self.vk.queue, &[submit], self.fence)
                .map_err(|e| format!("queue_submit: {e}"))?;
        }

        let t_submit = t0.elapsed().as_secs_f64() * 1000.0;
        let swapchains = [self.swapchain.handle];
        let indices = [image_index];
        let present_wait = [self.sem_render];
        let present_info = vk::PresentInfoKHR::default()
            .wait_semaphores(&present_wait)
            .swapchains(&swapchains)
            .image_indices(&indices);
        let present_result = unsafe {
            self.vk
                .swapchain_fn
                .queue_present(self.vk.queue, &present_info)
        };

        let t_present = t0.elapsed().as_secs_f64() * 1000.0;
        self.last_pre_present_ms = t_submit;
        if trace {
            eprintln!(
                "TRACE wait={:.2} assets={:.2} acquire={:.2} record={:.2} submit={:.2} present={:.2}",
                t_wait,
                t_assets - t_wait,
                t_acquire - t_assets,
                t_record - t_acquire,
                t_submit - t_record,
                t_present - t_submit
            );
        }
        let mut capture = None;
        if req.capture {
            unsafe {
                self.vk
                    .device
                    .wait_for_fences(&[self.fence], true, u64::MAX)
                    .map_err(|e| format!("wait_for_fences: {e}"))?;
            }
            let buffer = self.capture_buffer.as_ref().expect("capture buffer");
            let len = (u64::from(extent.width) * u64::from(extent.height) * 4) as usize;
            let map = unsafe {
                self.vk
                    .device
                    .map_memory(buffer.memory, 0, len as u64, vk::MemoryMapFlags::empty())
            }
            .map_err(|e| format!("map capture buffer: {e}"))?;
            let bytes = unsafe { std::slice::from_raw_parts(map.cast::<u8>(), len) }.to_vec();
            unsafe { self.vk.device.unmap_memory(buffer.memory) };
            capture = Some(FrameCapture {
                width: extent.width,
                height: extent.height,
                rgba: convert_to_rgba(&bytes, self.swapchain.format),
            });
        }

        match present_result {
            Ok(sub) if sub || suboptimal => {
                let _ = self.recreate_swapchain();
            }
            Ok(_) => {}
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) | Err(vk::Result::SUBOPTIMAL_KHR) => {
                let _ = self.recreate_swapchain();
            }
            Err(e) => return Err(format!("queue_present: {e}")),
        }

        Ok(capture)
    }
}

fn convert_to_rgba(bytes: &[u8], format: vk::Format) -> Vec<u8> {
    let bgr = matches!(
        format,
        vk::Format::B8G8R8A8_UNORM | vk::Format::B8G8R8A8_SRGB
    );
    if !bgr {
        return bytes.to_vec();
    }
    let mut out = bytes.to_vec();
    for px in out.as_chunks_mut::<4>().0.iter_mut() {
        px.swap(0, 2);
    }
    out
}
