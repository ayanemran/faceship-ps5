//! What is asked of Windows itself.

use std::ffi::c_void;
use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const NO_WINDOW: u32 = 0x0800_0000;

#[repr(C)]
struct Memory {
    length: u32,
    load: u32,
    total: u64,
    rest: [u64; 6],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalMemoryStatusEx(m: *mut Memory) -> i32;
    fn GetDiskFreeSpaceExW(folder: *const u16, free: *mut u64, total: *mut u64, all_free: *mut u64) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(window: *mut c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
}
#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptGenRandom(algorithm: *mut c_void, out: *mut u8, length: u32, flags: u32) -> i32;
}

/// What this program is called on the project's page.
pub const NAME: &str = "FaceShip-PS5-Installer.exe";

pub fn home() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("FaceShip-PS5"))
}

/// The file the player opened.
pub fn program() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn message(text: &str) {
    // SAFETY: both strings end with a zero and outlive the call.
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide("FaceShip for PS5").as_ptr(), 0x30) };
}

pub fn random_key() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    // SAFETY: the buffer has the length given; 2 asks for the system's own generator.
    if unsafe { BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), 16, 2) } != 0 {
        return Err("Windows gave no random numbers.".into());
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn memory_gb() -> u64 {
    let mut m = Memory { length: size_of::<Memory>() as u32, load: 0, total: 0, rest: [0; 6] };
    // SAFETY: the structure is the one asked for, with its length filled in.
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 { 8 } else { m.total >> 30 }
}

pub fn free_gb(folder: &Path) -> u64 {
    let (mut free, mut total, mut all) = (0, 0, 0);
    // SAFETY: the path ends with a zero; the three numbers are written.
    if unsafe { GetDiskFreeSpaceExW(wide(&folder.to_string_lossy()).as_ptr(), &mut free, &mut total, &mut all) } == 0 { u64::MAX } else { free >> 30 }
}

/// Held open for as long as the installer runs; none if another has it.
pub fn only_one(lock: &Path) -> Option<File> {
    File::options().write(true).create(true).truncate(false).share_mode(0).open(lock).ok()
}

/// Where the build may look for the system's own programs.
pub fn programs() -> Vec<PathBuf> {
    vec![system("")]
}

/// A page or file from the internet: what it says, or, with `to`, put in that file.
pub fn fetch(url: &str, to: Option<&Path>) -> Result<Vec<u8>, String> {
    let mut c = quiet(system("curl.exe"));
    c.args(["-fsSL", "--connect-timeout", "10"]);
    match to {
        Some(to) => c.args(["--retry", "3", "-o"]).arg(to),
        None => c.args(["--max-time", "20"]),
    };
    let out = c.arg(url).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(out.stdout) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

fn system(program: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join(program)
}

/// A command that opens no black window.
pub fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.creation_flags(NO_WINDOW).stdin(Stdio::null());
    c
}

/// Stops a program and all it started.
pub fn stop(id: u32) {
    let _ = quiet(system("taskkill.exe")).args(["/T", "/F", "/PID", &id.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// The page, as a window of its own: Edge, which Windows has; else the player's browser.
pub fn show(url: &str, home: &Path) {
    for base in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Some(base) = std::env::var_os(base) else { continue };
        let edge = Path::new(&base).join("Microsoft\\Edge\\Application\\msedge.exe");
        let own = format!("--user-data-dir={}", home.join("window").display());
        if edge.is_file() && Command::new(edge).args([&format!("--app={url}"), "--window-size=760,1000", "--no-first-run", &own]).spawn().is_ok() {
            return;
        }
    }
    let _ = quiet(system("rundll32.exe")).args(["url.dll,FileProtocolHandler", url]).spawn();
}

/// Windows' own window for choosing a file or folder: the path, or nothing if it was closed.
pub fn pick(what: &str) -> Result<Option<String>, String> {
    let file = "$d = New-Object System.Windows.Forms.OpenFileDialog -Property @{Title = 'Your disc image of Super Mario Galaxy 2'; Filter = 'Disc image (*.rvz;*.wia)|*.rvz;*.wia'}";
    let folder = |text: &str| format!("$d = New-Object System.Windows.Forms.FolderBrowserDialog -Property @{{Description = '{text}'; ShowNewFolderButton = $false}}");
    let (make, path) = match what {
        "image" => (file.to_string(), "FileName"),
        "faceship" => (folder("The folder FaceShip is in on this PC"), "SelectedPath"),
        "pack" => (folder("The folder of the HD texture pack (hd, then pack)"), "SelectedPath"),
        _ => return Err("Unknown.".into()),
    };
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; [Console]::OutputEncoding = [Text.Encoding]::UTF8\n\
         $top = New-Object System.Windows.Forms.Form -Property @{{TopMost = $true; ShowInTaskbar = $false}}\n\
         {make}\nif ($d.ShowDialog($top) -eq 'OK') {{ [Console]::Write($d.{path}) }}"
    );
    let out = quiet(system("WindowsPowerShell\\v1.0\\powershell.exe")).args(["-NoProfile", "-STA", "-Command", &script]).output();
    let out = out.map_err(|e| format!("Windows' file window did not open ({e}). Type the path instead."))?;
    Ok(Some(String::from_utf8_lossy(&out.stdout).trim_start_matches('\u{feff}').trim().to_string()))
}
