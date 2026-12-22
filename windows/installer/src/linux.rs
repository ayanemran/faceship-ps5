//! What is asked of Linux itself; the same questions as windows.rs answers.

use std::fs::File;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What this program is called on the project's page.
pub const NAME: &str = "FaceShip-PS5-Installer.AppImage";

pub fn home() -> Option<PathBuf> {
    let set = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    Some(set("XDG_DATA_HOME").or_else(|| Some(set("HOME")?.join(".local/share")))?.join("faceship-ps5"))
}

/// The file the player opened: the AppImage this runs from, or this program.
pub fn program() -> std::io::Result<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()).map_or_else(std::env::current_exe, Ok)
}

fn there(name: &str) -> bool {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d.join(name).is_file())
}

pub fn message(text: &str) {
    eprintln!("{text}");
    let _ = if there("zenity") {
        quiet("zenity").args(["--error", "--no-markup", "--title=FaceShip for PS5", "--text", text]).status()
    } else {
        quiet("kdialog").args(["--title", "FaceShip for PS5", "--error", text]).status()
    };
}

pub fn random_key() -> Result<String, String> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).map_err(|e| format!("Linux gave no random numbers: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The memory a build may use: what is free now, as a Steam Deck's games and desktop share it.
pub fn memory_gb() -> u64 {
    let all = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kb = all.lines().find_map(|l| l.strip_prefix("MemAvailable:")?.split_whitespace().next()?.parse::<u64>().ok());
    kb.map_or(8, |kb| kb >> 20)
}

pub fn free_gb(folder: &Path) -> u64 {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else { return u64::MAX };
    // SAFETY: all zeros is a valid value of this plain structure.
    let mut about: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the path ends with a zero and the structure is the one asked for.
    if unsafe { libc::statvfs(path.as_ptr(), &mut about) } == 0 { (about.f_bavail * about.f_frsize) >> 30 } else { u64::MAX }
}

/// Held for as long as the installer runs; none if another has it.
pub fn only_one(lock: &Path) -> Option<File> {
    let file = File::options().write(true).create(true).truncate(false).open(lock).ok()?;
    file.try_lock().is_ok().then_some(file)
}

/// Where the build may look for the system's own programs.
pub fn programs() -> Vec<PathBuf> {
    vec!["/usr/bin".into(), "/bin".into()]
}

/// A command with nobody at its keyboard, in a group of its own (see `stop`).
pub fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.process_group(0).stdin(Stdio::null());
    c
}

/// Stops a program and all it started.
pub fn stop(id: u32) {
    // SAFETY: only sends a signal, to the group `quiet` made.
    unsafe { libc::kill(-(id as i32), libc::SIGTERM) };
}

/// A page or file from the internet: what it says, or, with `to`, put in that file.
pub fn fetch(url: &str, to: Option<&Path>) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent("faceship-ps5-installer")
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let mut answer = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut from = answer.body_mut().as_reader();
    let mut said = Vec::new();
    match to {
        Some(to) => File::create(to).and_then(|mut f| std::io::copy(&mut from, &mut f)).map(|_| ()),
        None => std::io::copy(&mut from, &mut said).map(|_| ()),
    }
    .map_err(|e| e.to_string())?;
    Ok(said)
}

/// The page, in the player's browser. Its address is printed too, for where none opens.
pub fn show(url: &str, _home: &Path) {
    println!("The installer's page: {url}");
    for browser in ["xdg-open", "firefox", "google-chrome", "chromium"] {
        if there(browser) && quiet(browser).arg(url).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok() {
            return;
        }
    }
}

/// The desktop's own window for choosing a file or folder: the path, "" if it was closed, or none
/// where there is no such window: the page then shows its own (see `browse`).
pub fn pick(what: &str) -> Result<Option<String>, String> {
    let (file, title) = match what {
        "image" => (true, "Your disc image of Super Mario Galaxy 2"),
        "faceship" => (false, "The folder FaceShip is in on this PC"),
        "pack" => (false, "The folder of the HD texture pack (hd, then pack)"),
        _ => return Err("Unknown.".into()),
    };
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let mut command = if there("zenity") {
        let mut c = quiet("zenity");
        c.args(["--file-selection", "--title", title]);
        c.arg(if file { "--file-filter=Disc image | *.rvz *.wia *.RVZ *.WIA" } else { "--directory" });
        c
    } else if there("kdialog") {
        let mut c = quiet("kdialog");
        c.args(["--title", title, if file { "--getopenfilename" } else { "--getexistingdirectory" }, &home]);
        if file {
            c.arg("Disc image (*.rvz *.wia *.RVZ *.WIA)");
        }
        c
    } else {
        return Ok(None);
    };
    let Ok(out) = command.output() else { return Ok(None) };
    match out.status.code() {
        Some(0) => Ok(Some(String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').to_string())),
        Some(1) => Ok(Some(String::new())), // closed, or Cancel
        _ => Ok(None),
    }
}
