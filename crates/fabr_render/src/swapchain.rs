//! Swapchain and framebuffer management.

use ash::vk;

use crate::gpu::VkCore;

pub struct Swapchain {
    pub handle: vk::SwapchainKHR,
    pub images: Vec<vk::Image>,
    pub views: Vec<vk::ImageView>,
    pub framebuffers: Vec<vk::Framebuffer>,
    pub extent: vk::Extent2D,
    pub format: vk::Format,
}

impl Swapchain {
    pub fn new(
        vk: &VkCore,
        width: u32,
        height: u32,
        render_pass: vk::RenderPass,
    ) -> Result<Self, String> {
        let caps = unsafe {
            vk.surface_fn
                .get_physical_device_surface_capabilities(vk.physical_device, vk.surface)
        }
        .map_err(|e| format!("surface capabilities: {e}"))?;

        let extent = if caps.current_extent.width != u32::MAX
            && caps.current_extent.height != u32::MAX
        {
            caps.current_extent
        } else {
            vk::Extent2D {
                width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
                height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height),
            }
        };
        let extent = vk::Extent2D {
            width: extent.width.max(1),
            height: extent.height.max(1),
        };

        let mut image_count = caps.min_image_count + 1;
        if caps.max_image_count > 0 {
            image_count = image_count.min(caps.max_image_count);
        }

        let composite_alpha = if caps
            .supported_composite_alpha
            .contains(vk::CompositeAlphaFlagsKHR::OPAQUE)
        {
            vk::CompositeAlphaFlagsKHR::OPAQUE
        } else if !caps.supported_composite_alpha.is_empty() {
            caps.supported_composite_alpha
        } else {
            vk::CompositeAlphaFlagsKHR::OPAQUE
        };

        let mut usage = vk::ImageUsageFlags::COLOR_ATTACHMENT;
        if caps
            .supported_usage_flags
            .contains(vk::ImageUsageFlags::TRANSFER_SRC)
        {
            usage |= vk::ImageUsageFlags::TRANSFER_SRC;
        }

        let info = vk::SwapchainCreateInfoKHR::default()
            .surface(vk.surface)
            .min_image_count(image_count)
            .image_format(vk.surface_format.format)
            .image_color_space(vk.surface_format.color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(usage)
            .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
            .pre_transform(caps.current_transform)
            .composite_alpha(composite_alpha)
            .present_mode(vk.present_mode)
            .clipped(true);
        let handle = unsafe { vk.swapchain_fn.create_swapchain(&info, None) }
            .map_err(|e| format!("create_swapchain: {e}"))?;

        let images = unsafe { vk.swapchain_fn.get_swapchain_images(handle) }
            .map_err(|e| format!("get_swapchain_images: {e}"))?;

        let mut views = Vec::with_capacity(images.len());
        for image in &images {
            let view_info = vk::ImageViewCreateInfo::default()
                .image(*image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(vk.surface_format.format)
                .subresource_range(
                    vk::ImageSubresourceRange::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .base_mip_level(0)
                        .level_count(1)
                        .base_array_layer(0)
                        .layer_count(1),
                );
            let view = unsafe { vk.device.create_image_view(&view_info, None) }
                .map_err(|e| format!("swapchain image view: {e}"))?;
            views.push(view);
        }

        let mut framebuffers = Vec::with_capacity(views.len());
        for view in &views {
            let attachments = [*view];
            let fb_info = vk::FramebufferCreateInfo::default()
                .render_pass(render_pass)
                .attachments(&attachments)
                .width(extent.width)
                .height(extent.height)
                .layers(1);
            let fb = unsafe { vk.device.create_framebuffer(&fb_info, None) }
                .map_err(|e| format!("swapchain framebuffer: {e}"))?;
            framebuffers.push(fb);
        }

        Ok(Self {
            handle,
            images,
            views,
            framebuffers,
            extent,
            format: vk.surface_format.format,
        })
    }

    pub fn destroy(&mut self, vk: &VkCore) {
        unsafe {
            for fb in self.framebuffers.drain(..) {
                vk.device.destroy_framebuffer(fb, None);
            }
            for view in self.views.drain(..) {
                vk.device.destroy_image_view(view, None);
            }
            vk.swapchain_fn.destroy_swapchain(self.handle, None);
        }
    }
}
