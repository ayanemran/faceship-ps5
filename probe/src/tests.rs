//! Checks on a console what FaceShip needs of Rust's std there. Each line is PASS or FAIL.
//! Shared by the payload (main.rs) and the title (../title).
use std::cell::Cell;
use std::io::{Read, Seek, SeekFrom};
use std::sync::{atomic::{AtomicU32, Ordering}, mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub type R = Result<String, String>;
pub fn e<T: std::fmt::Display>(x: T) -> String { x.to_string() }

fn guest_memory() -> R {
    // As crates/runtime/src/mem.rs does: 4 GB reserved, two pieces made usable.
    const SPACE: usize = 1 << 32;
    unsafe {
        let p = libc::mmap(std::ptr::null_mut(), SPACE, libc::PROT_NONE, libc::MAP_PRIVATE | libc::MAP_ANON, -1, 0);
        if p == libc::MAP_FAILED { return Err(format!("reserve: {}", std::io::Error::last_os_error())); }
        for (at, len) in [(0usize, 24usize << 20), (0x1000_0000, 64 << 20)] {
            let q = (p as *mut u8).add(at);
            if libc::mprotect(q.cast(), len, libc::PROT_READ | libc::PROT_WRITE) != 0 {
                return Err(format!("commit: {}", std::io::Error::last_os_error()));
            }
            for i in (0..len).step_by(16384) { q.add(i).write_volatile(0xA5); }
            if q.add(len - 16384).read_volatile() != 0xA5 { return Err("read back".into()); }
        }
        Ok(format!("4 GB reserved at {p:p}, 88 MB used"))
    }
}
/// The folder the file test may write in: a payload has /data, a title its own folder.
pub static FOLDER: std::sync::OnceLock<&str> = std::sync::OnceLock::new();
fn files() -> R {
    let dir = std::path::Path::new(FOLDER.get().unwrap());
    std::fs::create_dir_all(dir).map_err(e)?;
    let f = dir.join("a.bin");
    let data: Vec<u8> = (0..1_000_000u32).map(|i| i as u8).collect();
    std::fs::write(&f, &data).map_err(e)?;
    let len = std::fs::metadata(&f).map_err(e)?.len();
    if len != 1_000_000 { return Err(format!("metadata says {len} bytes (struct stat does not match)")); }
    let names: Vec<_> = std::fs::read_dir(dir).map_err(e)?.filter_map(|x| x.ok()).map(|x| x.file_name()).collect();
    if !names.iter().any(|n| n == "a.bin") { return Err(format!("read_dir gave {names:?} (struct dirent does not match)")); }
    let mut h = std::fs::File::open(&f).map_err(e)?;
    h.seek(SeekFrom::Start(500_000)).map_err(e)?;
    let mut b = [0u8; 16];
    h.read_exact(&mut b).map_err(e)?;
    if b[..] != data[500_000..500_016] { return Err("wrong bytes after a seek".into()); }
    let g = dir.join("b.bin");
    std::fs::rename(&f, &g).map_err(e)?;
    std::fs::remove_file(&g).map_err(e)?;
    Ok("write, stat, list, seek, rename, delete".into())
}
thread_local!(static T: Cell<u32> = const { Cell::new(1) });
fn threads() -> R {
    let n = Arc::new(AtomicU32::new(0));
    let hs: Vec<_> = (0..8).map(|i| { let n = n.clone();
        std::thread::Builder::new().name(format!("t{i}")).stack_size(8 << 20).spawn(move || {
            T.with(|t| { t.set(t.get() + i); n.fetch_add(t.get(), Ordering::SeqCst); });
        }) }).collect::<Result<_, _>>().map_err(e)?;
    for h in hs { h.join().map_err(|_| "a thread panicked")?; }
    let got = n.load(Ordering::SeqCst);
    if got != 36 || T.with(|t| t.get()) != 1 { return Err(format!("thread locals are shared ({got})")); }
    let pair = Arc::new((Mutex::new(false), Condvar::new()));
    let p2 = pair.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || { *p2.0.lock().unwrap() = true; p2.1.notify_all(); tx.send(7).unwrap(); });
    let g = pair.0.lock().unwrap();
    let (_g, late) = pair.1.wait_timeout_while(g, Duration::from_secs(2), |d| !*d).unwrap();
    if late.timed_out() || rx.recv_timeout(Duration::from_secs(2)) != Ok(7) { return Err("wait timed out".into()); }
    Ok(format!("8 threads, locals, condvar; {} cores", std::thread::available_parallelism().map_or(0, |x| x.get())))
}
fn unwind() -> R {
    match std::panic::catch_unwind(|| { if std::hint::black_box(true) { panic!("on purpose") } }) {
        Err(_) => Ok("a panic was caught".into()),
        Ok(()) => Err("no panic".into()),
    }
}
fn clock() -> R {
    let t = Instant::now();
    std::thread::sleep(Duration::from_millis(100));
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    if !(95.0..150.0).contains(&ms) { return Err(format!("slept {ms:.1} ms for 100")); }
    Ok(format!("slept {ms:.1} ms for 100"))
}
fn hashing() -> R {
    // A HashMap takes its seed from the system.
    let m: std::collections::HashMap<u32, u32> = (0..1000).map(|i| (i, i * 2)).collect();
    if m[&500] != 1000 { return Err("wrong value".into()); }
    Ok("a map of 1000".into())
}
fn big_heap() -> R {
    let mut held: Vec<Vec<u8>> = Vec::new();
    for _ in 0..32 {
        let mut v: Vec<u8> = Vec::new();
        if v.try_reserve_exact(64 << 20).is_err() { break; }
        v.resize(64 << 20, 1);
        held.push(v);
    }
    let mb = held.len() * 64;
    if mb < 1024 { return Err(format!("only {mb} MB could be allocated")); }
    Ok(format!("{mb} MB allocated and written (stops at 2048)"))
}
fn program() -> R {
    let year = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(e)?.as_secs() / 31_556_952 + 1970;
    let exe = std::env::current_exe().map_or_else(|x| format!("unknown ({x})"), |p| p.display().to_string());
    Ok(format!("year {year}, program {exe}, v3 processor {}", std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") && std::is_x86_feature_detected!("movbe")))
}
/// Runs each test, a panic counted as a failure. Returns how many failed.
pub fn run(tests: &[(&str, &dyn Fn() -> R)], say: &mut dyn FnMut(String)) -> usize {
    let mut failed = 0;
    for (name, f) in tests {
        say(format!("RUN  {name}"));
        let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| Err(format!("panicked: {}",
            p.downcast_ref::<String>().map(|s| s.as_str()).or(p.downcast_ref::<&str>().copied()).unwrap_or("?").replace('\n', " "))));
        match got { Ok(s) => say(format!("PASS {name}: {s}")), Err(s) => { failed += 1; say(format!("FAIL {name}: {s}")) } }
    }
    failed
}
pub const TESTS: [(&str, &dyn Fn() -> R); 8] = [("panics", &unwind), ("clock", &clock), ("hashing", &hashing), ("files", &files),
    ("threads", &threads), ("program", &program), ("guest memory", &guest_memory), ("big heap", &big_heap)];
