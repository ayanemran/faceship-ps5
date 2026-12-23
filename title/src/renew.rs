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
    let file = update::fetch(update::LATEST, |_| true).and_then(|a| update::read_release(&a, |n| n.ends_with(".exe")));
    let file = match file { Ok(f) => f, Err(e) => return note(&format!("NO: GitHub was not asked: {e}")) };
    note(&format!("YES: GitHub answered: version {}, {} bytes", file.version, file.size));
    let start = Instant::now();
    match update::download(&file, |_| true) {
        Ok(b) => { let s = start.elapsed().as_secs_f32(); note(&format!("YES: downloaded and checked: {} bytes in {s:.1} s, {:.1} MB/s", b.len(), b.len() as f32 / 1e6 / s)) }
        Err(e) => note(&format!("NO: the download: {e}")),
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
