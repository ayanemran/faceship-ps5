//! `title.sh code`: may a title run code it made itself? In memory (`code.c`), and as a program file
//! it writes and asks the console to open. Then the console could build the game with no PC.
//! The answers go to /app0/faceship-code.log, which the program it opens adds to.
use std::ffi::{c_char, c_int, CStr};
use std::io::Write;

extern "C" {
    fn title_code_tests(say: extern "C" fn(*const c_char)) -> c_int;
    fn sceSystemServiceLoadExec(path: *const c_char, argv: *const *const c_char) -> c_int;
}
const LOG: &str = "/app0/faceship-code.log";
/// There while an unchanged copy is being opened.
const COPYING: &str = "/app0/faceship-copying";
/// The program file it makes differs from its own in this mark's last letter.
static MARK: [u8; 24] = *b"faceship-program-mark-A\0";

fn mark() -> u8 {
    // SAFETY: a plain read, which the compiler must not work out beforehand: the file is changed.
    unsafe { std::ptr::read_volatile(&MARK[22]) }
}
/// Each line is on the disk before the next thing is tried.
fn note(line: &str) {
    super::klog(line);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(LOG) {
        let _ = writeln!(file, "{line}");
        let _ = file.sync_all();
    }
}
extern "C" fn note_c(line: *const c_char) {
    // SAFETY: code.c's own text.
    note(&unsafe { CStr::from_ptr(line) }.to_string_lossy());
}
/// Asks the console to open `file` in this program's place. It comes back only if refused.
fn open(file: &CStr) {
    // SAFETY: plain calls. The console ends this program a moment after it says yes.
    let said = unsafe { sceSystemServiceLoadExec(file.as_ptr(), std::ptr::null()) };
    note(&format!("the console answered {said:#010x}"));
    if said == 0 {
        std::thread::sleep(std::time::Duration::from_secs(20));
        note("NO: it said yes, but this program was still here 20 s later");
    }
}

pub fn run(_say: &mut dyn FnMut(String)) -> c_int {
    match mark() {
        b'A' if std::fs::remove_file(COPYING).is_ok() => {
            note("YES: a copied program file: it was opened and runs (or the title was started a third time)");
            return shown();
        }
        b'A' => {}
        _ => { note("YES: a changed program file: it was opened and runs"); return shown(); }
    }
    // A run before this one that never came to the changed file: an unchanged one is tried.
    let before = std::fs::read_to_string(LOG).unwrap_or_default();
    if before.contains("trying: a changed") && !before.contains("YES: a changed") && !before.contains("trying: a copied") {
        note("trying: a copied program file");
        match std::fs::copy("/app0/eboot.bin", "/app0/made.bin").and_then(|_| std::fs::write(COPYING, b"x")) {
            Err(e) => note(&format!("NO: it cannot be copied: {e}")),
            Ok(()) => open(c"/app0/made.bin"),
        }
        let _ = std::fs::remove_file(COPYING);
        return shown();
    }
    let _ = std::fs::remove_file(LOG);
    note("FaceShip code test starts");
    // SAFETY: the tests keep to memory of their own.
    let good = unsafe { title_code_tests(note_c) };
    note(&format!("code in memory: {good} of 4 ways work"));
    match std::fs::read("/app0/eboot.bin") {
        Err(e) => note(&format!("NO: its own program file cannot be read: {e}")),
        Ok(own) => {
            note(&format!("its own program file: {} bytes, begins {:02x?}", own.len(), &own[..4]));
            let mut made = own;
            let places: Vec<usize> = (0..made.len() - 24).filter(|&i| made[i] == b'f' && made[i..i + 22] == MARK[..22] && made[i + 22] == b'A').collect();
            note(&format!("the mark is there {} time(s)", places.len()));
            for &at in &places { made[at + 22] = b'B'; }
            match std::fs::write("/app0/made.bin", &made) {
                Err(e) => note(&format!("NO: a program file cannot be written: {e}")),
                Ok(()) if places.is_empty() => note("NO: nothing to change, so nothing to try"),
                Ok(()) => { note("trying: a changed program file"); open(c"/app0/made.bin"); }
            }
        }
    }
    note("FaceShip code test ends");
    shown()
}
/// Colours on the screen, so that the player sees it ran.
fn shown() -> c_int {
    if let Err(e) = super::screen::colours() { note(&format!("info: no colours: {e}")); }
    note("FaceShip title test ends");
    0
}
