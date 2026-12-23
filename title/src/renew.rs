//! `title.sh update`: can a title reach GitHub, and put another program in its own place? What it
//! finds is in /app0/faceship-update.log. title.sh puts the same program with another mark beside it
//! (eboot.new), so that the one that opens can tell which it is.
use std::ffi::c_int;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

extern "C" {
    fn sceSystemServiceLoadExec(path: *const std::ffi::c_char, argv: *const *const std::ffi::c_char) -> c_int;
}
const LOG: &str = "/app0/faceship-update.log";
const APP: &str = "/app0";
static MARK: [u8; 24] = *b"faceship-update-mark--A\0";

fn mark() -> char {
    // SAFETY: a plain read, which the compiler must not work out beforehand: title.sh changes the file.
    unsafe { std::ptr::read_volatile(&MARK[22]) as char }
}
fn note(line: &str) {
    super::klog(line);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(LOG) {
        let _ = writeln!(file, "{line}");
        let _ = file.sync_all();
    }
}
/// The title is opened again. It comes back only if that is refused.
fn again() {
    // SAFETY: a plain call. The console ends this program a moment after it says yes.
    let said = unsafe { sceSystemServiceLoadExec(c"/app0/eboot.bin".as_ptr(), std::ptr::null()) };
    note(&format!("the console answered {said:#010x}"));
    if said == 0 { std::thread::sleep(std::time::Duration::from_secs(20)); note("NO: this program was still here 20 s later"); }
}

fn network() {
    let start = Instant::now();
    match std::net::ToSocketAddrs::to_socket_addrs(&("github.com", 443)) {
        Ok(a) => note(&format!("info: the usual name lookup: {:?}", a.collect::<Vec<_>>())),
        Err(e) => note(&format!("info: the usual name lookup: {e}")),
    }
    for host in ["github.com", "api.github.com"] { note(&format!("the system's name lookup: {host}: {:?}", update::look_up(host))); }
    note(&format!("info: {:.1} s; the clock says {:?}", start.elapsed().as_secs_f32(), std::time::UNIX_EPOCH.elapsed().map(|d| d.as_secs())));
    steps();
    talk();
    extern "C" { fn getrandom(to: *mut u8, size: usize, flags: u32) -> isize; }
    let (mut a, mut b) = ([0u8; 64], [0u8; 64]);
    // SAFETY: both are as long as it is told.
    let got = unsafe { [getrandom(a.as_mut_ptr(), 64, 0), getrandom(b.as_mut_ptr(), 64, 0)] };
    let different = |x: &[u8; 64]| x.iter().collect::<std::collections::BTreeSet<_>>().len();
    note(&format!("info: random numbers: {got:?} bytes, {} and {} different ones, {}", different(&a), different(&b), if a == b { "NO: twice the same" } else { "not the same" }));
    let file = update::fetch(update::LATEST, |_| true).and_then(|a| update::read_release(&a, |n| n.ends_with(".exe")));
    let file = match file { Ok(f) => f, Err(e) => return note(&format!("NO: GitHub was not asked: {e}")) };
    note(&format!("YES: GitHub answered: version {}, {} bytes", file.version, file.size));
    let start = Instant::now();
    match update::download(&file, |_| true) {
        Ok(b) => { let s = start.elapsed().as_secs_f32(); note(&format!("YES: downloaded and checked: {} bytes in {s:.1} s, {:.1} MB/s", b.len(), b.len() as f32 / 1e6 / s)) }
        Err(e) => note(&format!("NO: the download: {e}")),
    }
}

/// Which of the ways to a connection the console allows.
fn steps() {
    extern "C" {
        fn sceNetSocket(name: *const std::ffi::c_char, family: c_int, kind: c_int, protocol: c_int) -> c_int;
        fn sceNetConnect(socket: c_int, to: *const u8, size: u32) -> c_int;
        fn sceNetSocketClose(socket: c_int) -> c_int;
    }
    let Some(ip) = update::look_up("github.com").ok().and_then(|a| a.first().copied()) else { return };
    let ip = ip.octets();
    let to = [16, 2, 443u16.to_be_bytes()[0], 443u16.to_be_bytes()[1], ip[0], ip[1], ip[2], ip[3], 0, 0, 0, 0, 0, 0, 0, 0u8];
    let why = |n: c_int| if n >= 0 { "yes".to_string() } else { format!("no, {n:#x}, {}", std::io::Error::last_os_error()) };
    // SAFETY: plain calls; `to` is a whole address of 16 bytes.
    unsafe {
        for (name, kind) in [("plain", libc::SOCK_STREAM), ("plain, close-on-exec", libc::SOCK_STREAM | libc::SOCK_CLOEXEC)] {
            let s = libc::socket(libc::AF_INET, kind, 0);
            note(&format!("info: {name} socket: {}", why(s)));
            if s >= 0 { note(&format!("info: {name} connect: {}", why(libc::connect(s, to.as_ptr().cast(), 16)))); libc::close(s); }
        }
        let s = sceNetSocket(c"steps".as_ptr(), 2, 1, 0);
        note(&format!("info: the system's socket: {}", why(s)));
        if s >= 0 { note(&format!("info: plain connect on it: {}", why(libc::connect(s, to.as_ptr().cast(), 16)))); sceNetSocketClose(s); }
        let s = sceNetSocket(c"steps".as_ptr(), 2, 1, 0);
        if s >= 0 { note(&format!("info: the system's connect: {}", why(sceNetConnect(s, to.as_ptr(), 16)))); sceNetSocketClose(s); }
    }
}

/// A few bytes to a server and back, by each of the ways there are to send and receive.
fn talk() {
    extern "C" {
        fn sceNetSocket(name: *const std::ffi::c_char, family: c_int, kind: c_int, protocol: c_int) -> c_int;
        fn sceNetConnect(socket: c_int, to: *const u8, size: u32) -> c_int;
        fn sceNetSend(socket: c_int, from: *const u8, size: usize, flags: c_int) -> c_int;
        fn sceNetRecv(socket: c_int, to: *mut u8, size: usize, flags: c_int) -> c_int;
        fn sceNetSocketClose(socket: c_int) -> c_int;
    }
    let Some(ip) = update::look_up("github.com").ok().and_then(|a| a.first().copied()) else { return };
    let ip = ip.octets();
    let to = [16, 2, 0, 80, ip[0], ip[1], ip[2], ip[3], 0, 0, 0, 0, 0, 0, 0, 0u8];
    let ask = b"HEAD / HTTP/1.1\r\nHost: github.com\r\nConnection: close\r\n\r\n";
    // SAFETY: plain calls on buffers of the sizes they are given.
    unsafe {
        for (name, flags) in [("the system's, at once", 0x80), ("the system's, waiting", 0), ("plain, at once", 0x80), ("plain, waiting", 0)] {
            let system = name.starts_with("the");
            let s = sceNetSocket(c"talk".as_ptr(), 2, 1, 0);
            if s < 0 || sceNetConnect(s, to.as_ptr(), 16) < 0 { note(&format!("info: {name}: no connection")); continue }
            let mut into = [0u8; 256];
            let sent = if system { sceNetSend(s, ask.as_ptr(), ask.len(), flags) } else { libc::send(s, ask.as_ptr().cast(), ask.len(), flags) as c_int };
            let start = Instant::now();
            let mut got = -1;
            while got < 0 && start.elapsed().as_secs() < 3 {
                got = if system { sceNetRecv(s, into.as_mut_ptr(), 256, flags) } else { libc::recv(s, into.as_mut_ptr().cast(), 256, flags) as c_int };
                if got < 0 && (flags == 0 || start.elapsed().as_millis() == 0) { note(&format!("info: {name}: at first {got:#x}, {}", std::io::Error::last_os_error())); }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            note(&format!("info: {name}: sent {sent}, got {got}: {:?}", String::from_utf8_lossy(&into[..got.clamp(0, 30) as usize])));
            sceNetSocketClose(s);
        }
    }
}

pub fn run() -> c_int {
    let before = std::fs::read_to_string(LOG).unwrap_or_default();
    let (swapped, undone) = (before.contains("trying: the new program"), before.contains("trying: the earlier program"));
    match (mark(), swapped, undone) {
        ('A', false, _) => {
            let _ = std::fs::remove_file(LOG);
            note("FaceShip update test starts");
            if let Err(e) = std::panic::catch_unwind(network) { note(&format!("NO: the network test broke off: {:?}", e.downcast_ref::<String>())); }
            match update::swap(Path::new(APP)) {
                Ok(()) => { note("trying: the new program"); again(); }
                Err(e) => note(&format!("NO: {e}")),
            }
        }
        ('B', _, false) => {
            note("YES: the new program was opened in the old one's place");
            match update::undo(Path::new(APP)) {
                Ok(()) => { note("trying: the earlier program"); again(); }
                Err(e) => note(&format!("NO: {e}")),
            }
        }
        ('A', true, true) => note("YES: the earlier program was put back and opened"),
        ('A', true, false) => note("NO: the program was replaced, but the old one was opened"),
        (m, ..) => note(&format!("NO: the wrong program was opened: {m}")),
    }
    if let Err(e) = super::screen::colours() { note(&format!("info: no colours: {e}")); }
    note("FaceShip update test ends");
    0
}
