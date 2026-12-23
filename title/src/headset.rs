//! title.sh vr: the PSVR2 through OpenXR, as FaceShip's own VR mode reaches a headset. The runtime is
//! PS5XR (from Ghost-VR), linked in. First a colour to each eye, then coloured squares that stay where
//! they are in the room, whichever way the head turns. No shader: every square is a clear.
use ash::vk::{self, Handle};
use openxr as xr;
use std::ffi::{c_char, c_int};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;
const VIEWS: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
/// The format FaceShip's VR mode asks for.
const FORMAT: vk::Format = vk::Format::R8G8B8A8_SRGB;
const EYES: Duration = Duration::from_secs(12);
const ROOM: Duration = Duration::from_secs(30);
/// Not one new frame for this long: something is stuck.
const STUCK: u64 = 30;

/// PS5XR's ps5xr_host_config.
#[repr(C)]
struct Host { config: *const c_char, owns_pad: c_int, owns_tv: c_int, shutdown_on_destroy: c_int, release_display: Option<extern "C" fn() -> c_int> }
extern "C" {
    fn ps5xr_set_host(host: *const Host);
    fn ps5xr_host_shutdown();
    fn ps5xr_log_tail(to: *mut c_char, size: usize) -> usize;
}
extern "system" {
    fn vk_icdGetInstanceProcAddr(instance: vk::Instance, name: *const c_char) -> vk::PFN_vkVoidFunction;
    fn xrGetInstanceProcAddr(instance: xr::sys::Instance, name: *const c_char, function: *mut Option<xr::sys::pfn::VoidFunction>) -> xr::sys::Result;
}

static BEAT: AtomicU64 = AtomicU64::new(0);

fn keep_log() {
    let mut text = vec![0u8; 65536];
    let n = unsafe { ps5xr_log_tail(text.as_mut_ptr().cast(), text.len()) };
    let _ = std::fs::write("/app0/ps5xr.log", &text[..n]);
}

pub fn run(say: &mut dyn FnMut(String)) -> c_int {
    // Keeps PS5XR's log on the disk, and ends the title if it hangs.
    std::thread::spawn(|| {
        let (mut last, mut since) = (0, 0);
        loop {
            std::thread::sleep(Duration::from_secs(1));
            keep_log();
            let now = BEAT.load(Relaxed);
            since = if now == last { since + 1 } else { 0 };
            last = now;
            if since >= STUCK {
                crate::klog("headset test: stuck, closing");
                std::thread::spawn(|| unsafe { ps5xr_host_shutdown() });
                std::thread::sleep(Duration::from_secs(4));
                keep_log();
                crate::catchReturnFromMain(1);
            }
        }
    });
    let host = Host { config: c"/app0/ps5xr.ini".as_ptr(), owns_pad: 0, owns_tv: 0, shutdown_on_destroy: 0, release_display: None };
    unsafe { ps5xr_set_host(&host); }
    let got = show(say);
    say(match &got { Ok(s) => format!("PASS headset: {s}"), Err(e) => format!("FAIL headset: {e}") });
    // The console's head tracker faults if the title ends with it running.
    unsafe { ps5xr_host_shutdown(); }
    say("headset let go".into());
    keep_log();
    got.is_err() as c_int
}

fn xe<T>(call: &str, r: xr::Result<T>) -> R<T> { r.map_err(|e| format!("{call}: {e}")) }
fn ve<T>(call: &str, r: Result<T, vk::Result>) -> R<T> { r.map_err(|e| format!("{call}: {e:?}")) }

struct Eye { chain: xr::Swapchain<xr::Vulkan>, images: Vec<(vk::Image, vk::ImageView)> }

fn show(say: &mut dyn FnMut(String)) -> R<String> {
    unsafe {
        let entry = xe("OpenXR", xr::Entry::from_get_instance_proc_addr(xrGetInstanceProcAddr, &()))?;
        let has = xe("extensions", entry.enumerate_extensions())?;
        if !has.khr_vulkan_enable2 { return Err("no Vulkan in the runtime".into()); }
        let mut want = xr::ExtensionSet::default();
        want.khr_vulkan_enable2 = true;
        want.khr_convert_timespec_time = has.khr_convert_timespec_time;
        want.khr_composition_layer_cylinder = has.khr_composition_layer_cylinder;
        let app = xr::ApplicationInfo { application_name: "FaceShip headset test", application_version: 1, engine_name: "sb4-recomp",
            engine_version: 1, api_version: xr::Version::new(1, 0, 0) };
        let instance = xe("instance", entry.create_instance(&app, &want, &[], &()))?;
        say(format!("OpenXR started (curved screens: {}, clock: {})", has.khr_composition_layer_cylinder, has.khr_convert_timespec_time));
        let system = xe("find the headset", instance.system(xr::FormFactor::HEAD_MOUNTED_DISPLAY))?;
        let sizes = xe("views", instance.enumerate_view_configuration_views(system, VIEWS))?;
        let (w, h) = (sizes[0].recommended_image_rect_width, sizes[0].recommended_image_rect_height);
        say(format!("headset found: {w}x{h} an eye, at most {}x{}", sizes[0].max_image_rect_width, sizes[0].max_image_rect_height));
        xe("Vulkan requirements", instance.graphics_requirements::<xr::Vulkan>(system))?;

        let vk_entry = ash::Entry::from_static_fn(ash::StaticFn { get_instance_proc_addr: vk_icdGetInstanceProcAddr });
        let gipa = vk_entry.static_fn().get_instance_proc_addr;
        let info = vk::ApplicationInfo::default().application_name(c"FaceShip headset test").api_version(vk::API_VERSION_1_3);
        let info = vk::InstanceCreateInfo::default().application_info(&info);
        let raw = xe("Vulkan instance", instance.create_vulkan_instance(system, std::mem::transmute(gipa), (&raw const info).cast()))?
            .map_err(|e| format!("Vulkan instance: {e}"))?;
        let vki = ash::Instance::load(vk_entry.static_fn(), vk::Instance::from_raw(raw as u64));
        let gpu = vk::PhysicalDevice::from_raw(xe("GPU", instance.vulkan_graphics_device(system, vki.handle().as_raw() as _))? as u64);
        let family = vki.get_physical_device_queue_family_properties(gpu).iter()
            .position(|f| f.queue_flags.contains(vk::QueueFlags::GRAPHICS)).ok_or("no graphics queue")? as u32;
        let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&[1.0])];
        let mut newer = vk::PhysicalDeviceVulkan13Features::default().dynamic_rendering(true);
        let info = vk::DeviceCreateInfo::default().queue_create_infos(&queues).push_next(&mut newer);
        let raw = xe("Vulkan device", instance.create_vulkan_device(system, std::mem::transmute(gipa), gpu.as_raw() as _, (&raw const info).cast()))?
            .map_err(|e| format!("Vulkan device: {e}"))?;
        let device = ash::Device::load(vki.fp_v1_0(), vk::Device::from_raw(raw as u64));
        let queue = device.get_device_queue(family, 0);
        BEAT.fetch_add(1, Relaxed);

        let info = xr::vulkan::SessionCreateInfo { instance: vki.handle().as_raw() as _, physical_device: gpu.as_raw() as _,
            device: device.handle().as_raw() as _, queue_family_index: family, queue_index: 0 };
        let (session, mut waiter, mut stream) = xe("session", instance.create_session::<xr::Vulkan>(system, &info))?;
        say("session made".into());
        let formats = xe("formats", session.enumerate_swapchain_formats())?;
        if !formats.contains(&(FORMAT.as_raw() as u32)) { return Err("no sRGB pictures".into()); }
        let space = xe("space", session.create_reference_space(xr::ReferenceSpaceType::LOCAL, xr::Posef::IDENTITY))?;
        let range = vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1);
        let mut eyes = Vec::new();
        for _ in 0..2 {
            let chain = xe("swapchain", session.create_swapchain(&xr::SwapchainCreateInfo { create_flags: xr::SwapchainCreateFlags::EMPTY,
                usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT | xr::SwapchainUsageFlags::TRANSFER_DST, format: FORMAT.as_raw() as u32,
                sample_count: 1, width: w, height: h, face_count: 1, array_size: 1, mip_count: 1 }))?;
            let mut images = Vec::new();
            for raw in xe("images", chain.enumerate_images())? {
                let image = vk::Image::from_raw(raw as u64);
                let view = ve("image view", device.create_image_view(&vk::ImageViewCreateInfo::default().image(image)
                    .view_type(vk::ImageViewType::TYPE_2D).format(FORMAT).subresource_range(range), None))?;
                images.push((image, view));
            }
            eyes.push(Eye { chain, images });
        }
        let pool = ve("command pool", device.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(family)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER), None))?;
        let cmd = ve("command buffer", device.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).command_buffer_count(1)))?[0];
        let fence = ve("fence", device.create_fence(&Default::default(), None))?;

        let mut events = xr::EventDataBuffer::new();
        let (mut running, mut asked_to_end) = (false, false);
        let (mut started, mut placed): (Option<Instant>, Option<Placed>) = (None, None);
        let (mut shown, mut untracked, mut slowest) = (0u64, 0u64, Duration::ZERO);
        let mut last = Instant::now();
        let waiting = Instant::now();
        loop {
            while let Some(event) = xe("events", instance.poll_event(&mut events))? {
                if let xr::Event::SessionStateChanged(change) = event {
                    say(format!("session is {:?}", change.state()));
                    match change.state() {
                        xr::SessionState::READY => { xe("begin", session.begin(VIEWS))?; running = true; }
                        xr::SessionState::STOPPING => { xe("end", session.end())?; running = false; }
                        xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => {
                            return if asked_to_end { Ok(report(shown, untracked, slowest, started)) } else { Err("the console ended the session".into()) };
                        }
                        _ => {}
                    }
                }
            }
            if !running {
                if waiting.elapsed() > Duration::from_secs(60) && started.is_none() { return Err("the headset never became ready".into()); }
                if asked_to_end && last.elapsed() > Duration::from_secs(5) { return Ok(report(shown, untracked, slowest, started)); }
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            let state = xe("wait for a frame", waiter.wait())?;
            xe("begin a frame", stream.begin())?;
            BEAT.fetch_add(1, Relaxed);
            let time = state.predicted_display_time;
            let (flags, views) = xe("eyes", session.locate_views(VIEWS, time, &space))?;
            let tracked = flags.contains(xr::ViewStateFlags::ORIENTATION_VALID) && views.len() == 2;
            if !state.should_render || !tracked {
                untracked += (state.should_render && !tracked) as u64;
                xe("end a frame", stream.end(time, xr::EnvironmentBlendMode::OPAQUE, &[]))?;
                continue;
            }
            let start = *started.get_or_insert_with(|| { last = Instant::now(); Instant::now() });
            let at = start.elapsed();
            if shown > 90 { slowest = slowest.max(last.elapsed()); } // the first second settles
            last = Instant::now();
            if at > EYES && placed.is_none() {
                placed = Some(Placed::new(&views));
                say(format!("room starts; eyes {:.1} mm apart, view {:?}", distance(views[0].pose.position, views[1].pose.position) * 1000.0, views[0].fov));
            }

            ve("begin", device.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT)))?;
            for (i, eye) in eyes.iter_mut().enumerate() {
                let index = xe("take an image", eye.chain.acquire_image())?;
                xe("wait for an image", eye.chain.wait_image(xr::Duration::INFINITE))?;
                let (_, view) = eye.images[index as usize];
                let (back, squares) = match &placed {
                    None => (if i == 0 { [0.6, 0.0, 0.0, 1.0] } else { [0.0, 0.0, 0.8, 1.0] }, Vec::new()),
                    Some(p) => ([0.02, 0.02, 0.03, 1.0], p.seen(&views[i], w, h)),
                };
                let target = [vk::RenderingAttachmentInfo::default().image_view(view).image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                    .load_op(vk::AttachmentLoadOp::CLEAR).store_op(vk::AttachmentStoreOp::STORE)
                    .clear_value(vk::ClearValue { color: vk::ClearColorValue { float32: back } })];
                let area = vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: w, height: h } };
                device.cmd_begin_rendering(cmd, &vk::RenderingInfo::default().render_area(area).layer_count(1).color_attachments(&target));
                for (rect, colour) in squares {
                    device.cmd_clear_attachments(cmd, &[vk::ClearAttachment { aspect_mask: vk::ImageAspectFlags::COLOR, color_attachment: 0,
                        clear_value: vk::ClearValue { color: vk::ClearColorValue { float32: colour } } }],
                        &[vk::ClearRect { rect, base_array_layer: 0, layer_count: 1 }]);
                }
                device.cmd_end_rendering(cmd);
            }
            ve("end", device.end_command_buffer(cmd))?;
            ve("submit", device.queue_submit(queue, &[vk::SubmitInfo::default().command_buffers(&[cmd])], fence))?;
            ve("wait", device.wait_for_fences(&[fence], true, 5_000_000_000))?;
            ve("reset", device.reset_fences(&[fence]))?;
            for eye in &mut eyes { xe("hand back an image", eye.chain.release_image())?; }
            let whole = xr::Rect2Di { offset: xr::Offset2Di { x: 0, y: 0 }, extent: xr::Extent2Di { width: w as i32, height: h as i32 } };
            let pictures = [0, 1].map(|i| xr::CompositionLayerProjectionView::new().pose(views[i].pose).fov(views[i].fov)
                .sub_image(xr::SwapchainSubImage::new().swapchain(&eyes[i].chain).image_rect(whole).image_array_index(0)));
            let layer = xr::CompositionLayerProjection::new().space(&space).views(&pictures);
            xe("end a frame", stream.end(time, xr::EnvironmentBlendMode::OPAQUE, &[&layer]))?;
            shown += 1;
            if shown == 1 { say("first picture sent to the headset".into()); }
            if at > EYES + ROOM && !asked_to_end {
                asked_to_end = true;
                say("done, ending".into());
                xe("ask to end", session.request_exit())?;
            }
        }
    }
}

fn report(shown: u64, untracked: u64, slowest: Duration, started: Option<Instant>) -> String {
    let seconds = started.map_or(0.0, |s| s.elapsed().as_secs_f64());
    format!("{shown} pictures in {seconds:.1} s ({:.1} a second), longest wait {:.1} ms, {untracked} without tracking",
        shown as f64 / seconds.max(0.001), slowest.as_secs_f64() * 1000.0)
}

fn distance(a: xr::Vector3f, b: xr::Vector3f) -> f32 { ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt() }
/// `v` turned by the quaternion.
fn turn(q: xr::Quaternionf, v: [f32; 3]) -> [f32; 3] {
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let u = [q.x, q.y, q.z];
    let t = cross(u, v).map(|x| x * 2.0);
    let c = cross(u, t);
    [0, 1, 2].map(|i| v[i] + q.w * t[i] + c[i])
}

/// The squares, about where the head was and the way it faced as the room began: right, up, back
/// (metres), half their side, and their colour.
const SQUARES: [([f32; 3], f32, [f32; 3]); 9] = [
    ([0.0, 0.0, -3.0], 0.5, [0.0, 0.7, 0.0]),      // ahead: green
    ([-3.0, 0.0, 0.0], 0.5, [0.8, 0.0, 0.0]),      // left: red
    ([3.0, 0.0, 0.0], 0.5, [0.0, 0.1, 1.0]),       // right: blue
    ([0.0, 0.0, 3.0], 0.5, [0.9, 0.7, 0.0]),       // behind: yellow
    ([0.0, 3.0, -0.3], 0.5, [0.8, 0.8, 0.8]),      // above: white
    ([0.0, -1.6, -0.6], 0.3, [0.5, 0.0, 0.7]),     // below: purple
    ([-0.35, -0.35, -0.8], 0.05, [1.0, 1.0, 1.0]), // three small white ones, near to far
    ([0.0, -0.7, -1.8], 0.05, [1.0, 1.0, 1.0]),
    ([1.6, -0.7, -4.0], 0.05, [1.0, 1.0, 1.0]),
];

struct Placed { squares: Vec<([f32; 3], f32, [f32; 4])> }
impl Placed {
    fn new(views: &[xr::View]) -> Placed {
        let (a, b) = (views[0].pose, views[1].pose);
        let middle = [(a.position.x + b.position.x) / 2.0, (a.position.y + b.position.y) / 2.0, (a.position.z + b.position.z) / 2.0];
        let ahead = turn(a.orientation, [0.0, 0.0, -1.0]);
        let (sin, cos) = (-ahead[0]).atan2(-ahead[2]).sin_cos();
        let squares = SQUARES.iter().map(|&([x, y, z], half, [r, g, b])|
            ([middle[0] + x * cos + z * sin, middle[1] + y, middle[2] - x * sin + z * cos], half, [r, g, b, 1.0])).collect();
        Placed { squares }
    }

    /// Where each square is in an eye's picture, the furthest first.
    fn seen(&self, view: &xr::View, w: u32, h: u32) -> Vec<(vk::Rect2D, [f32; 4])> {
        let (p, q) = (view.pose.position, view.pose.orientation);
        let back = xr::Quaternionf { x: -q.x, y: -q.y, z: -q.z, w: q.w };
        let (left, right, up, down) = (view.fov.angle_left.tan(), view.fov.angle_right.tan(), view.fov.angle_up.tan(), view.fov.angle_down.tan());
        let mut found: Vec<_> = self.squares.iter().filter_map(|&(at, half, colour)| {
            let [x, y, z] = turn(back, [at[0] - p.x, at[1] - p.y, at[2] - p.z]);
            let depth = -z;
            if depth < 0.1 { return None; }
            let across = |t: f32| ((t - left) / (right - left) * w as f32).clamp(0.0, w as f32) as i32;
            let along = |t: f32| ((up - t) / (up - down) * h as f32).clamp(0.0, h as f32) as i32;
            let (x0, x1) = (across((x - half) / depth), across((x + half) / depth));
            let (y0, y1) = (along((y + half) / depth), along((y - half) / depth));
            (x1 > x0 && y1 > y0).then(|| (depth, vk::Rect2D { offset: vk::Offset2D { x: x0, y: y0 },
                extent: vk::Extent2D { width: (x1 - x0) as u32, height: (y1 - y0) as u32 } }, colour))
        }).collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.into_iter().map(|(_, rect, colour)| (rect, colour)).collect()
    }
}
