//! Red, green, blue, then a fade, each frame cleared by the GPU and shown through VK_KHR_display.
use crate::tests::R;
use ash::{khr, vk};
use std::ffi::{c_char, CStr};
use std::time::Instant;

extern "system" {
    // RADV's, linked in.
    fn vk_icdGetInstanceProcAddr(instance: vk::Instance, name: *const c_char) -> vk::PFN_vkVoidFunction;
}
/// Turns a Vulkan error into text that names the call.
fn at<T>(call: &str, r: Result<T, vk::Result>) -> Result<T, String> { r.map_err(|x| format!("{call}: {x:?}")) }

const PER_COLOUR: u64 = 90;
const FADE: u64 = 240;

pub fn colours() -> R {
    unsafe {
        let entry = ash::Entry::from_static_fn(ash::StaticFn { get_instance_proc_addr: vk_icdGetInstanceProcAddr });
        let app = vk::ApplicationInfo::default().application_name(c"FaceShip test").api_version(vk::API_VERSION_1_3);
        let extensions = [khr::surface::NAME.as_ptr(), khr::display::NAME.as_ptr()];
        let instance = at("vkCreateInstance", entry.create_instance(
            &vk::InstanceCreateInfo::default().application_info(&app).enabled_extension_names(&extensions), None))?;
        let gpu = *at("vkEnumeratePhysicalDevices", instance.enumerate_physical_devices())?.first().ok_or("no GPU")?;
        let name = CStr::from_ptr(instance.get_physical_device_properties(gpu).device_name.as_ptr()).to_string_lossy().into_owned();
        let family = instance.get_physical_device_queue_family_properties(gpu).iter()
            .position(|f| f.queue_flags.contains(vk::QueueFlags::GRAPHICS)).ok_or("no graphics queue")? as u32;

        let displays = khr::display::Instance::new(&entry, &instance);
        let surfaces = khr::surface::Instance::new(&entry, &instance);
        let display = at("displays", displays.get_physical_device_display_properties(gpu))?.first().ok_or("no display")?.display;
        let modes = at("modes", displays.get_display_mode_properties(gpu, display))?;
        let mode = modes.first().ok_or("no display mode")?;
        let size = mode.parameters.visible_region;
        let surface = at("vkCreateDisplayPlaneSurfaceKHR", displays.create_display_plane_surface(
            &vk::DisplaySurfaceCreateInfoKHR::default().display_mode(mode.display_mode).image_extent(size)
                .transform(vk::SurfaceTransformFlagsKHR::IDENTITY).alpha_mode(vk::DisplayPlaneAlphaFlagsKHR::OPAQUE), None))?;
        if !at("surface support", surfaces.get_physical_device_surface_support(gpu, family, surface))? { return Err("the queue cannot present".into()); }
        let caps = at("surface capabilities", surfaces.get_physical_device_surface_capabilities(gpu, surface))?;
        if !caps.supported_usage_flags.contains(vk::ImageUsageFlags::TRANSFER_DST) { return Err("the screen's images cannot be cleared".into()); }
        let formats = at("surface formats", surfaces.get_physical_device_surface_formats(gpu, surface))?;
        // A plain 8-bit format, so the colours are what they are called.
        let format = *formats.iter().find(|f| matches!(f.format, vk::Format::B8G8R8A8_UNORM | vk::Format::R8G8B8A8_UNORM
            | vk::Format::B8G8R8A8_SRGB | vk::Format::R8G8B8A8_SRGB)).or(formats.first()).ok_or("no surface format")?;

        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&priorities)];
        let extensions = [khr::swapchain::NAME.as_ptr()];
        let device = at("vkCreateDevice", instance.create_device(gpu,
            &vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_extension_names(&extensions), None))?;
        let queue = device.get_device_queue(family, 0);
        let chains = khr::swapchain::Device::new(&instance, &device);
        let most = if caps.max_image_count == 0 { u32::MAX } else { caps.max_image_count };
        let chain = at("vkCreateSwapchainKHR", chains.create_swapchain(&vk::SwapchainCreateInfoKHR::default()
            .surface(surface).min_image_count(3.max(caps.min_image_count).min(most)).image_format(format.format)
            .image_color_space(format.color_space).image_extent(size).image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::TRANSFER_DST).image_sharing_mode(vk::SharingMode::EXCLUSIVE)
            .pre_transform(caps.current_transform).composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(vk::PresentModeKHR::FIFO).clipped(true), None))?;
        let images = at("swapchain images", chains.get_swapchain_images(chain))?;

        let pool = at("command pool", device.create_command_pool(&vk::CommandPoolCreateInfo::default()
            .queue_family_index(family).flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER), None))?;
        let cmd = at("command buffer", device.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default().command_pool(pool).command_buffer_count(1)))?[0];
        let fence = at("fence", device.create_fence(&Default::default(), None))?;
        let acquired = at("semaphore", device.create_semaphore(&Default::default(), None))?;
        // One for each image: a present may still be waiting on the last frame's.
        let drawn = images.iter().map(|_| at("semaphore", device.create_semaphore(&Default::default(), None)))
            .collect::<Result<Vec<_>, _>>()?;
        let range = vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1);

        let total = PER_COLOUR * 3 + FADE;
        let start = Instant::now();
        for frame in 0..total {
            let colour = match frame / PER_COLOUR {
                0 => [1.0, 0.0, 0.0, 1.0],
                1 => [0.0, 1.0, 0.0, 1.0],
                2 => [0.0, 0.0, 1.0, 1.0],
                _ => { let t = (frame - PER_COLOUR * 3) as f32 / FADE as f32; [t, t, 1.0, 1.0] }
            };
            let (i, _) = at("acquire", chains.acquire_next_image(chain, 5_000_000_000, acquired, vk::Fence::null()))?;
            let image = images[i as usize];
            at("begin", device.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT)))?;
            let barrier = |from, to, src, dst, src_stage, dst_stage| device.cmd_pipeline_barrier(cmd, src_stage, dst_stage,
                vk::DependencyFlags::empty(), &[], &[], &[vk::ImageMemoryBarrier::default().image(image).subresource_range(range)
                    .old_layout(from).new_layout(to).src_access_mask(src).dst_access_mask(dst)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED).dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)]);
            barrier(vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::AccessFlags::empty(),
                vk::AccessFlags::TRANSFER_WRITE, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::TRANSFER);
            device.cmd_clear_color_image(cmd, image, vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &vk::ClearColorValue { float32: colour }, &[range]);
            barrier(vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::PRESENT_SRC_KHR, vk::AccessFlags::TRANSFER_WRITE,
                vk::AccessFlags::empty(), vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::BOTTOM_OF_PIPE);
            at("end", device.end_command_buffer(cmd))?;
            let (waits, stages, cmds, signals) = ([acquired], [vk::PipelineStageFlags::TRANSFER], [cmd], [drawn[i as usize]]);
            at("submit", device.queue_submit(queue, &[vk::SubmitInfo::default().wait_semaphores(&waits)
                .wait_dst_stage_mask(&stages).command_buffers(&cmds).signal_semaphores(&signals)], fence))?;
            let (swapchains, indices) = ([chain], [i]);
            at("present", chains.queue_present(queue, &vk::PresentInfoKHR::default().wait_semaphores(&signals)
                .swapchains(&swapchains).image_indices(&indices)))?;
            at("wait", device.wait_for_fences(&[fence], true, 5_000_000_000))?;
            at("reset", device.reset_fences(&[fence]))?;
        }
        let seconds = start.elapsed().as_secs_f64();

        at("idle", device.device_wait_idle())?;
        for s in drawn.iter().chain([&acquired]) { device.destroy_semaphore(*s, None); }
        device.destroy_fence(fence, None);
        device.destroy_command_pool(pool, None);
        chains.destroy_swapchain(chain, None);
        device.destroy_device(None);
        surfaces.destroy_surface(surface, None);
        instance.destroy_instance(None);
        Ok(format!("{name}, {}x{} at {:.2} Hz, {:?}: {total} frames in {seconds:.2} s ({:.1} a second)", size.width, size.height,
            mode.parameters.refresh_rate as f64 / 1000.0, format.format, total as f64 / seconds))
    }
}
