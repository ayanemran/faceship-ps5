//! The probe as an installed title: the same tests in a title's sandbox, then colours on the screen
//! through ash and the linked-in RADV driver. title.sh links it.
use std::ffi::{c_char, c_int, CString};
use std::io::Write;
#[path = "../../probe/src/tests.rs"]
mod tests;
mod memory;
#[cfg(feature = "code")]
mod made;
#[cfg(feature = "update")]
mod renew;
#[cfg(feature = "vr")]
mod headset;
mod screen;

extern "C" {
    fn sceKernelDebugOutText(channel: c_int, text: *const c_char) -> c_int;
    fn sceSystemServiceHideSplashScreen() -> c_int;
    fn sceSystemServiceLoadExec(path: *const c_char, argv: *const *const c_char) -> c_int;
    fn ps5_klog_capture_stderr(prefix: *const c_char) -> c_int;
}
/// A line to the console's system log.
fn klog(s: &str) {
    if let Ok(c) = CString::new(format!("[faceship] {s}\n")) { unsafe { sceKernelDebugOutText(0, c.as_ptr()); } }
}

/// Called by PS5_Vulkan's app_crt.cpp.
#[no_mangle]
pub extern "C" fn main(_argc: c_int, _argv: *const *const c_char) -> c_int {
    // The driver's own messages go to the system log too.
    unsafe { ps5_klog_capture_stderr(c"[faceship:stderr] ".as_ptr()); }
    let mut log = std::fs::File::create("/app0/faceship-title.log").ok();
    let mut say = |s: String| { klog(&s);
        if let Some(f) = log.as_mut() { let _ = writeln!(f, "{s}"); } };
    say("FaceShip title test starts".into());
    #[cfg(feature = "code")]
    return made::run(&mut say);
    #[cfg(feature = "update")]
    return renew::run();
    #[cfg(feature = "vr")]
    { unsafe { sceSystemServiceHideSplashScreen(); } return headset::run(&mut say); }
    #[allow(unreachable_code)]
    { others(&mut say) }
}

fn others(mut say: &mut dyn FnMut(String)) -> c_int {
    let hidden = unsafe { sceSystemServiceHideSplashScreen() };
    say(format!("splash screen dismissed: {hidden}"));
    let _ = tests::FOLDER.set("/app0/faceship-probe");
    std::panic::set_hook(Box::new(|_| {}));
    say(format!("info: memory: {}", memory::budgets()));
    // The payload's guest memory test uses mmap, which a title is refused.
    let mut list = tests::TESTS;
    for t in &mut list { if t.0 == "guest memory" { t.1 = &memory::guest_memory; } }
    let mut failed = tests::run(&list, &mut say);
    say(format!("info: memory: {}", memory::budgets()));
    // Where saves and settings could go; not a failure either way.
    for dir in ["/data", "/app0", "/download0", "/temp0", "/savedata0"] {
        let file = format!("{dir}/faceship-write-test");
        let got = std::fs::write(&file, b"x").and_then(|_| std::fs::remove_file(&file));
        say(format!("info: writing in {dir}: {}", got.map_or_else(|x| x.to_string(), |_| "allowed".into())));
    }
    failed += tests::run(&[("screen", &screen::colours)], &mut say);
    say(format!("FaceShip title test ends: {failed} failed"));
    0
}

/// app_crt.cpp calls this after main. exit() makes the console report a crash; asking the system to
/// end the title does not (found by PS5_MarioGalaxy). It closes a moment later, so wait for it.
#[no_mangle]
pub extern "C" fn catchReturnFromMain(_status: c_int) {
    let got = unsafe { sceSystemServiceLoadExec(c"exit".as_ptr(), std::ptr::null()) };
    klog(&format!("asked the system to close the title: {got}"));
    loop { std::thread::sleep(std::time::Duration::from_millis(100)); }
}
