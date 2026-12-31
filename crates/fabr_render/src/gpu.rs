//! Vulkan instance, device and memory helpers.

use ash::{Device, Entry, Instance, vk};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

pub struct VkCore {
    pub entry: Entry,
    pub instance: Instance,
    pub surface_fn: ash::khr::surface::Instance,
    pub surface: vk::SurfaceKHR,
    pub physical_device: vk::PhysicalDevice,
    pub device: Device,
    pub queue_family: u32,
    pub queue: vk::Queue,
    pub swapchain_fn: ash::khr::swapchain::Device,
    pub command_pool: vk::CommandPool,
    pub surface_format: vk::SurfaceFormatKHR,
    pub present_mode: vk::PresentModeKHR,
    pub device_name: String,
}

impl VkCore {
    pub fn new<W: HasDisplayHandle + HasWindowHandle>(window: &W) -> Result<Self, String> {
        let entry = unsafe { Entry::load() }.map_err(|e| format!("vulkan loader: {e}"))?;

        let app_name = c"Fabr";
        let engine_name = c"Fabr";
        let app_info = vk::ApplicationInfo::default()
            .application_name(app_name)
            .engine_name(engine_name)
            .application_version(vk::make_api_version(0, 0, 1, 0))
            .engine_version(vk::make_api_version(0, 0, 1, 0))
            .api_version(vk::make_api_version(0, 1, 3, 0));

        let display_raw = window
            .display_handle()
            .map_err(|e| format!("display handle: {e}"))?
            .as_raw();
        let window_raw = window
            .window_handle()
            .map_err(|e| format!("window handle: {e}"))?
            .as_raw();

        let extensions = ash_window::enumerate_required_extensions(display_raw)
            .map_err(|e| format!("surface extensions: {e}"))?;
        let extension_ptrs: Vec<*const std::ffi::c_char> = extensions.to_vec();

        let instance_info = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_extension_names(&extension_ptrs);
        let instance = unsafe { entry.create_instance(&instance_info, None) }
            .map_err(|e| format!("create_instance: {e}"))?;

        let surface_fn = ash::khr::surface::Instance::new(&entry, &instance);
        let surface =
            unsafe { ash_window::create_surface(&entry, &instance, display_raw, window_raw, None) }
                .map_err(|e| format!("create_surface: {e}"))?;

        let physical_device = pick_physical_device(&instance, &surface_fn, surface)?;
        let device_name = unsafe {
            let props = instance.get_physical_device_properties(physical_device);
            props
                .device_name_as_c_str()
                .map(|c| c.to_string_lossy().into_owned())
                .unwrap_or_default()
        };

        let queue_family = pick_queue_family(&instance, &surface_fn, physical_device, surface)?;

        let formats =
            unsafe { surface_fn.get_physical_device_surface_formats(physical_device, surface) }
                .map_err(|e| format!("surface formats: {e}"))?;
        let surface_format = pick_surface_format(&formats)?;

        let present_modes = unsafe {
            surface_fn.get_physical_device_surface_present_modes(physical_device, surface)
        }
        .map_err(|e| format!("present modes: {e}"))?;
        let requested = std::env::var("FABR_PRESENT").unwrap_or_default();
        let present_mode = match requested.as_str() {
            "immediate" if present_modes.contains(&vk::PresentModeKHR::IMMEDIATE) => {
                vk::PresentModeKHR::IMMEDIATE
            }
            "fifo" => vk::PresentModeKHR::FIFO,
            _ if present_modes.contains(&vk::PresentModeKHR::MAILBOX) => {
                vk::PresentModeKHR::MAILBOX
            }
            _ => vk::PresentModeKHR::FIFO,
        };

        let priorities = [1.0f32];
        let queue_info = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family)
            .queue_priorities(&priorities)];
        let device_extensions = [ash::khr::swapchain::NAME.as_ptr()];
        let device_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queue_info)
            .enabled_extension_names(&device_extensions);
        let device = unsafe { instance.create_device(physical_device, &device_info, None) }
            .map_err(|e| format!("create_device: {e}"))?;

        let queue = unsafe { device.get_device_queue(queue_family, 0) };
        let swapchain_fn = ash::khr::swapchain::Device::new(&instance, &device);

        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(queue_family)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        let command_pool = unsafe { device.create_command_pool(&pool_info, None) }
            .map_err(|e| format!("create_command_pool: {e}"))?;

        Ok(Self {
            entry,
            instance,
            surface_fn,
            surface,
            physical_device,
            device,
            queue_family,
            queue,
            swapchain_fn,
            command_pool,
            surface_format,
            present_mode,
            device_name,
        })
    }

    pub fn find_memory_type(
        &self,
        type_bits: u32,
        properties: vk::MemoryPropertyFlags,
    ) -> Result<u32, String> {
        let props = unsafe {
            self.instance
                .get_physical_device_memory_properties(self.physical_device)
        };
        for i in 0..props.memory_type_count {
            let wanted = (type_bits & (1 << i)) != 0;
            let has = props.memory_types[i as usize]
                .property_flags
                .contains(properties);
            if wanted && has {
                return Ok(i);
            }
        }
        Err(format!("no memory type for {properties:?}"))
    }

    pub fn allocate(
        &self,
        requirements: &vk::MemoryRequirements,
        properties: vk::MemoryPropertyFlags,
    ) -> Result<vk::DeviceMemory, String> {
        let index = self.find_memory_type(requirements.memory_type_bits, properties)?;
        let info = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size)
            .memory_type_index(index);
        unsafe { self.device.allocate_memory(&info, None) }
            .map_err(|e| format!("allocate_memory: {e}"))
    }

    pub fn create_buffer(
        &self,
        usage: vk::BufferUsageFlags,
        properties: vk::MemoryPropertyFlags,
        data: &[u8],
    ) -> Result<GpuBuffer, String> {
        let out = self.create_buffer_size(usage, properties, data.len() as u64)?;
        if !data.is_empty() && properties.contains(vk::MemoryPropertyFlags::HOST_VISIBLE) {
            out.write(&self.device, data);
        }
        Ok(out)
    }

    pub fn create_buffer_size(
        &self,
        usage: vk::BufferUsageFlags,
        properties: vk::MemoryPropertyFlags,
        size: vk::DeviceSize,
    ) -> Result<GpuBuffer, String> {
        let info = vk::BufferCreateInfo::default()
            .size(size.max(1))
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let buffer = unsafe { self.device.create_buffer(&info, None) }
            .map_err(|e| format!("create_buffer: {e}"))?;
        let req = unsafe { self.device.get_buffer_memory_requirements(buffer) };
        let memory = self.allocate(&req, properties)?;
        unsafe { self.device.bind_buffer_memory(buffer, memory, 0) }
            .map_err(|e| format!("bind_buffer_memory: {e}"))?;
        Ok(GpuBuffer {
            buffer,
            memory,
            size: size.max(1),
            capacity: size.max(1),
        })
    }

    /// Allocates a command buffer, records `f` into it, submits it and waits for completion.
    pub fn run_once<T>(&self, f: impl FnOnce(vk::CommandBuffer) -> T) -> Result<T, String> {
        let alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let cmd = unsafe { self.device.allocate_command_buffers(&alloc) }
            .map_err(|e| format!("allocate_command_buffers: {e}"))?[0];
        let begin = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        unsafe { self.device.begin_command_buffer(cmd, &begin) }
            .map_err(|e| format!("begin_command_buffer: {e}"))?;
        let value = f(cmd);
        unsafe { self.device.end_command_buffer(cmd) }
            .map_err(|e| format!("end_command_buffer: {e}"))?;
        let cmds = [cmd];
        let submit = vk::SubmitInfo::default().command_buffers(&cmds);
        unsafe {
            self.device
                .queue_submit(self.queue, &[submit], vk::Fence::null())
        }
        .map_err(|e| format!("queue_submit: {e}"))?;
        unsafe { self.device.queue_wait_idle(self.queue) }
            .map_err(|e| format!("queue_wait_idle: {e}"))?;
        unsafe { self.device.free_command_buffers(self.command_pool, &cmds) };
        Ok(value)
    }
}

impl Drop for VkCore {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_command_pool(self.command_pool, None);
            self.device.destroy_device(None);
            self.surface_fn.destroy_surface(self.surface, None);
            self.instance.destroy_instance(None);
        }
    }
}

pub struct GpuBuffer {
    pub buffer: vk::Buffer,
    pub memory: vk::DeviceMemory,
    pub size: vk::DeviceSize,
    pub capacity: vk::DeviceSize,
}

impl GpuBuffer {
    pub fn write(&self, device: &Device, data: &[u8]) {
        let map = unsafe {
            device.map_memory(
                self.memory,
                0,
                data.len() as vk::DeviceSize,
                vk::MemoryMapFlags::empty(),
            )
        }
        .expect("map_memory");
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), map.cast::<u8>(), data.len()) };
        unsafe { device.unmap_memory(self.memory) };
    }

    pub fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_buffer(self.buffer, None);
            device.free_memory(self.memory, None);
        }
    }
}

fn pick_physical_device(
    instance: &Instance,
    surface_fn: &ash::khr::surface::Instance,
    surface: vk::SurfaceKHR,
) -> Result<vk::PhysicalDevice, String> {
    let devices = unsafe { instance.enumerate_physical_devices() }
        .map_err(|e| format!("enumerate_physical_devices: {e}"))?;
    let mut best: Option<(vk::PhysicalDevice, u32)> = None;
    for pd in devices {
        let props = unsafe { instance.get_physical_device_properties(pd) };
        let queue_families = unsafe { instance.get_physical_device_queue_family_properties(pd) };
        let has_present = queue_families.iter().enumerate().any(|(i, q)| {
            q.queue_flags.contains(vk::QueueFlags::GRAPHICS)
                && unsafe {
                    surface_fn
                        .get_physical_device_surface_support(pd, i as u32, surface)
                        .unwrap_or(false)
                }
        });
        if !has_present {
            continue;
        }
        let score = match props.device_type {
            vk::PhysicalDeviceType::DISCRETE_GPU => 2,
            vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
            _ => 0,
        };
        if best.is_none_or(|(_, s)| score > s) {
            best = Some((pd, score));
        }
    }
    best.map(|(pd, _)| pd)
        .ok_or_else(|| "no Vulkan device with a graphics queue that can present".to_owned())
}

fn pick_queue_family(
    instance: &Instance,
    surface_fn: &ash::khr::surface::Instance,
    pd: vk::PhysicalDevice,
    surface: vk::SurfaceKHR,
) -> Result<u32, String> {
    let queue_families = unsafe { instance.get_physical_device_queue_family_properties(pd) };
    for (i, q) in queue_families.iter().enumerate() {
        if !q.queue_flags.contains(vk::QueueFlags::GRAPHICS) {
            continue;
        }
        let present = unsafe {
            surface_fn
                .get_physical_device_surface_support(pd, i as u32, surface)
                .unwrap_or(false)
        };
        if present {
            return Ok(i as u32);
        }
    }
    Err("no graphics+present queue family".to_owned())
}

fn pick_surface_format(formats: &[vk::SurfaceFormatKHR]) -> Result<vk::SurfaceFormatKHR, String> {
    let prefs = [
        vk::Format::B8G8R8A8_UNORM,
        vk::Format::R8G8B8A8_UNORM,
        vk::Format::B8G8R8A8_SRGB,
        vk::Format::R8G8B8A8_SRGB,
    ];
    for want in prefs {
        if let Some(f) = formats.iter().find(|f| f.format == want) {
            return Ok(*f);
        }
    }
    formats
        .first()
        .copied()
        .ok_or_else(|| "no surface formats".to_owned())
}

/// Full-image layout transition barrier.
#[allow(clippy::too_many_arguments)]
pub fn cmd_image_barrier(
    device: &Device,
    cmd: vk::CommandBuffer,
    image: vk::Image,
    old_layout: vk::ImageLayout,
    new_layout: vk::ImageLayout,
    src_stage: vk::PipelineStageFlags,
    dst_stage: vk::PipelineStageFlags,
    src_access: vk::AccessFlags,
    dst_access: vk::AccessFlags,
    aspect: vk::ImageAspectFlags,
) {
    let barrier = vk::ImageMemoryBarrier::default()
        .old_layout(old_layout)
        .new_layout(new_layout)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(
            vk::ImageSubresourceRange::default()
                .aspect_mask(aspect)
                .base_mip_level(0)
                .level_count(1)
                .base_array_layer(0)
                .layer_count(1),
        )
        .src_access_mask(src_access)
        .dst_access_mask(dst_access);
    unsafe {
        device.cmd_pipeline_barrier(
            cmd,
            src_stage,
            dst_stage,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[barrier],
        );
    }
}
