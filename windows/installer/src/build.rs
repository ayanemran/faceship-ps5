//! The build, step by step. What is done already is not done again, so pressing Build a second time
//! carries on where it stopped.

use crate::{ftp, system};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Tools, driver and FaceShip's source, as windows/make-exe.sh packed them.
static PACK: &[u8] = include_bytes!(env!("FACESHIP_PACK"));
const PACK_SHA256: &str = env!("FACESHIP_PACK_SHA256");

/// Rust with its own linker, from Rust's own site: no other compiler is needed. (On Linux the kit's `cc`
/// stands between the two: see linux/cc.)
const RUST: &str = "1.97.0";
#[cfg(windows)]
const RUST_PARTS: [(&str, &str); 5] = include!("rust-parts.in");
#[cfg(unix)]
const RUST_PARTS: [(&str, &str); 4] = include!("rust-parts-linux.in");
#[cfg(windows)]
const HOST: &str = "x86_64-pc-windows-gnu";
#[cfg(unix)]
const HOST: &str = "x86_64-unknown-linux-gnu";
const TARGET: &str = "x86_64-unknown-freebsd";
const EXE: &str = std::env::consts::EXE_SUFFIX;
type Done<T> = Result<T, String>;

const STOPPED: &str = "Stopped. Press Build to carry on from here.";

struct Step {
    id: &'static str,
    name: &'static str,
    state: &'static str,
    seconds: u64,
}

#[derive(Default)]
struct Now {
    running: bool,
    stopping: bool,
    child: Option<u32>,
    steps: Vec<Step>,
    lines: Vec<String>,
    error: String,
    done: String,
}

struct Plan {
    /// An RVZ file, or the `extracted` folder of a PC's FaceShip.
    game: PathBuf,
    ready: bool,
    hd: Option<PathBuf>,
    make_hd: bool,
    console: String,
}

pub struct Builder {
    home: PathBuf,
    updated: bool,
    now: Mutex<Now>,
}

fn at(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

fn remove(folder: &Path) -> Done<()> {
    if folder.exists() { fs::remove_dir_all(folder).map_err(at(folder)) } else { Ok(()) }
}

fn is_galaxy_2(folder: &Path) -> bool {
    folder.join("sys/main.dol").is_file() && fs::read(folder.join("sys/boot.bin")).is_ok_and(|b| b.starts_with(b"SB4"))
}

/// The folder of a PC's FaceShip (once called Starship), also from the one it is in.
fn faceship_folder(text: &str) -> Done<PathBuf> {
    if text.is_empty() {
        return Err("Choose the folder FaceShip is in on your PC.".into());
    }
    let f = Path::new(text);
    let mut tried = vec![f.to_path_buf(), f.join("FaceShip"), f.join("Starship")];
    tried.extend(f.parent().map(Path::to_path_buf));
    tried.into_iter().find(|f| is_galaxy_2(&f.join("extracted"))).ok_or_else(|| {
        "FaceShip's game files are not in that folder. Choose the one that has the folder extracted in it, or use your disc image.".into()
    })
}

impl Builder {
    pub fn new(home: PathBuf, updated: bool) -> Builder {
        Builder { home, updated, now: Mutex::default() }
    }

    /// Puts a newer installer in this one's place; never while it builds.
    pub fn update(&self) -> Done<()> {
        {
            let mut n = self.now.lock().unwrap();
            if n.running {
                return Err("Wait until the build is done, or stop it first.".into());
            }
            n.running = true;
        }
        let result = crate::update::install(&self.home);
        self.now.lock().unwrap().running = false;
        result
    }

    pub fn running(&self) -> bool {
        self.now.lock().unwrap().running
    }

    pub fn state(&self) -> Value {
        let n = self.now.lock().unwrap();
        let steps: Vec<Value> = n.steps.iter().map(|s| json!({"id": s.id, "name": s.name, "state": s.state, "seconds": s.seconds})).collect();
        let log = &n.lines[n.lines.len().saturating_sub(300)..];
        json!({"running": n.running, "steps": steps, "log": log, "error": n.error, "done": n.done})
    }

    fn saved(&self) -> Value {
        fs::read(self.home.join("installer.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
    }

    fn save(&self, what: &[(&str, Value)]) -> Done<()> {
        let mut all = self.saved();
        for (k, v) in what {
            all[*k] = v.clone();
        }
        let (new, file) = (self.home.join("installer.new"), self.home.join("installer.json"));
        fs::write(&new, all.to_string()).and_then(|()| fs::rename(&new, &file)).map_err(at(&file))
    }

    pub fn begin(&self) -> Value {
        let s = self.saved();
        let mut out = json!({"can_make": true, "app": true, "version": crate::update::VERSION, "updated": self.updated});
        for k in ["source", "image", "faceship", "hd", "pack", "console"] {
            out[k] = json!(s[k].as_str().unwrap_or(""));
        }
        out
    }

    fn say(&self, line: String) {
        let mut n = self.now.lock().unwrap();
        use std::io::Write;
        if let Ok(mut f) = fs::File::options().append(true).create(true).open(self.home.join("installer.log")) {
            let _ = writeln!(f, "{line}");
        }
        n.lines.push(line);
        let extra = n.lines.len().saturating_sub(2000);
        n.lines.drain(..extra);
    }

    fn stopping(&self) -> bool {
        self.now.lock().unwrap().stopping
    }

    pub fn stop(&self) {
        let child = {
            let mut n = self.now.lock().unwrap();
            n.stopping = n.running;
            n.child
        };
        if let Some(id) = child {
            system::stop(id);
        }
    }

    pub fn start(self: &Arc<Self>, ask: &Value) -> Done<()> {
        let text = |k: &str| ask[k].as_str().unwrap_or("").trim().trim_matches('"').to_string();
        let plan = self.check(&text("source"), &text("image"), &text("faceship"), &text("hd"), &text("pack"), &text("console"))?;
        let mut steps = vec![("tools", "Get the build tools"), ("disc", "Read your copy of the game"), ("build", "Build the game")];
        if plan.make_hd {
            steps.push(("hd", "Make the HD textures"));
        }
        if !plan.console.is_empty() {
            steps.push(("send", "Copy everything to your PS5"));
        }
        {
            let mut n = self.now.lock().unwrap();
            if n.running {
                return Err("It is building already.".into());
            }
            *n = Now { running: true, steps: steps.into_iter().map(|(id, name)| Step { id, name, state: "waiting", seconds: 0 }).collect(), ..Now::default() };
        }
        let _ = fs::remove_file(self.home.join("installer.log"));
        let keep: Vec<(&str, Value)> = ["source", "image", "faceship", "hd", "pack", "console"].map(|k| (k, json!(text(k)))).into();
        let me = self.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| me.save(&keep).and_then(|()| me.all(&plan))));
            let mut n = me.now.lock().unwrap_or_else(|e| e.into_inner());
            match result.unwrap_or_else(|_| Err("The installer had a fault of its own. Details has the last lines.".into())) {
                Ok(()) if plan.console.is_empty() => n.done = format!("Built, and kept in {}. Fill in your PS5's address and press Build to send it.", me.title().display()),
                Ok(()) => n.done = "FaceShip is on your PS5. Start it from the home screen.".into(),
                Err(e) => n.error = if n.stopping { STOPPED.into() } else { e },
            }
            (n.running, n.child) = (false, None);
        });
        Ok(())
    }

    /// What to do; says at once what would only fail later.
    fn check(&self, source: &str, image: &str, faceship: &str, hd: &str, pack: &str, console: &str) -> Done<Plan> {
        let (game, ready) = if source == "faceship" {
            (faceship_folder(faceship)?.join("extracted"), true)
        } else {
            let f = PathBuf::from(image);
            if image.is_empty() {
                return Err("Choose your disc image first.".into());
            }
            if !f.is_file() {
                return Err(format!("There is no file at {image}."));
            }
            if !f.extension().is_some_and(|e| e.eq_ignore_ascii_case("rvz") || e.eq_ignore_ascii_case("wia")) {
                return Err("The disc image must be an RVZ file. Dolphin makes one from other kinds: right-click the game, Convert File, RVZ.".into());
            }
            (f, false)
        };
        let finished = |f: &Path| f.join("pack.toml").is_file();
        let mine = self.home.join("hd/pack");
        let hd = match hd {
            "yes" => {
                let f = game.with_file_name("hd").join("pack");
                if !finished(&f) {
                    return Err("Your PC's FaceShip has no finished HD textures yet. Choose to make them now, or No.".into());
                }
                Some(f)
            }
            "have" => {
                let f = Path::new(pack);
                let found = [f.to_path_buf(), f.join("pack"), f.join("hd/pack")].into_iter().find(|f| !pack.is_empty() && finished(f));
                Some(found.ok_or("That is not a finished HD texture pack: it should be the folder hd/pack of FaceShip on your PC, with pack.toml in it.")?)
            }
            "make" => Some(mine.clone()),
            _ => None,
        };
        if !console.is_empty() {
            if !console.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
                return Err("The PS5's address looks like 192.168.1.20.".into());
            }
            ftp::Ftp::open(console)?;
        }
        let make_hd = hd.as_ref() == Some(&mine);
        let need = if self.home.join("target").is_dir() { 2 } else { 6 } + if make_hd && !finished(&mine) { 6 } else { 0 };
        if system::free_gb(&self.home) < need {
            return Err(format!("The build needs about {need} GB of free space on the drive your own folder is on."));
        }
        Ok(Plan { game, ready, hd, make_hd, console: console.into() })
    }

    fn all(&self, plan: &Plan) -> Done<()> {
        let ids: Vec<&str> = self.now.lock().unwrap().steps.iter().map(|s| s.id).collect();
        for (i, id) in ids.into_iter().enumerate() {
            self.now.lock().unwrap().steps[i].state = "running";
            let began = Instant::now();
            let result = if self.stopping() {
                Err(STOPPED.into())
            } else {
                match id {
                    "tools" => self.tools(),
                    "disc" => self.disc(plan),
                    "build" => self.build().and_then(|()| self.art(plan)),
                    // (The pictures again: sharper with the textures just made.)
                    "hd" => self.hd(plan).and_then(|()| self.art(plan)),
                    _ => self.send(plan),
                }
            };
            let mut n = self.now.lock().unwrap();
            n.steps[i].state = if result.is_ok() { "done" } else { "failed" };
            n.steps[i].seconds = began.elapsed().as_secs();
            drop(n);
            result?;
        }
        Ok(())
    }

    /// Runs a program, with what it says in the log.
    fn run(&self, program: &Path, args: &[&str], folder: &Path, env: &[(&str, String)]) -> Done<()> {
        self.say(format!("> {} {}", program.file_name().unwrap_or_default().to_string_lossy(), args.join(" ")));
        let (read, write) = std::io::pipe().map_err(|e| e.to_string())?;
        let mut command = system::quiet(program);
        command.args(args).current_dir(folder).envs(env.iter().map(|(k, v)| (*k, v)));
        // Another Rust on this PC, and its settings, are left out of it.
        for k in ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "CARGO_BUILD_TARGET", "CARGO_BUILD_RUSTFLAGS", "RUSTUP_TOOLCHAIN"] {
            if !env.iter().any(|e| e.0 == k) {
                command.env_remove(k);
            }
        }
        command.stdout(Stdio::from(write.try_clone().map_err(|e| e.to_string())?)).stderr(Stdio::from(write));
        let mut child = command.spawn().map_err(at(program))?;
        drop(command);
        self.now.lock().unwrap().child = Some(child.id());
        if self.stopping() {
            system::stop(child.id());
        }
        let mut last = String::new();
        let mut from = BufReader::new(read);
        let mut line = Vec::new();
        while from.read_until(b'\n', &mut line).unwrap_or(0) > 0 {
            let text = String::from_utf8_lossy(&line).trim_end().to_string();
            if !text.trim().is_empty() {
                last = text.clone();
            }
            self.say(text);
            line.clear();
        }
        let code = child.wait().map_err(at(program))?;
        self.now.lock().unwrap().child = None;
        if self.stopping() {
            return Err(STOPPED.into());
        }
        if code.success() { Ok(()) } else { Err(format!("This step did not finish: {last}")) }
    }

    fn tools(&self) -> Done<()> {
        // This program's own pack.
        let mark = self.home.join("pack.sha256");
        if fs::read_to_string(&mark).ok().as_deref() != Some(PACK_SHA256) {
            self.say("Unpacking FaceShip's source, the graphics driver and the tools".into());
            let _ = fs::remove_file(&mark);
            for f in ["src", "kit"] {
                remove(&self.home.join(f))?;
            }
            // (With the time of now on each: cargo compiles again what is newer than its last build.)
            unpack(PACK, &self.home, |p| Some(p.to_path_buf()))?;
            fs::write(&mark, PACK_SHA256).map_err(at(&mark))?;
        }
        let rust = self.home.join("rust");
        if fs::read_to_string(rust.join("version")).ok().as_deref() != Some(RUST) {
            let new = self.home.join("rust.new");
            remove(&new)?;
            let downloads = self.home.join("downloads");
            fs::create_dir_all(&downloads).map_err(at(&downloads))?;
            for (name, sha256) in RUST_PARTS {
                let file = downloads.join(name);
                let good = |f: &Path| fs::read(f).is_ok_and(|b| hex(&Sha256::digest(&b)) == sha256);
                if !good(&file) {
                    let url = format!("https://static.rust-lang.org/dist/{name}");
                    self.say(format!("Downloading {url}"));
                    system::fetch(&url, Some(&file)).map_err(|e| format!("Rust could not be downloaded. Check the internet connection. ({e})"))?;
                    if !good(&file) {
                        return Err("A download did not arrive whole. Press Build to try again.".into());
                    }
                }
                self.say(format!("Unpacking {name}"));
                // name-version/component/..., and lists of what is in it.
                unpack(&fs::read(&file).map_err(at(&file))?[..], &new, |p| {
                    let inside: PathBuf = p.components().skip(2).collect();
                    let skip = inside.as_os_str().is_empty() || inside == Path::new("manifest.in") || inside.starts_with("share");
                    (!skip).then_some(inside)
                })?;
                if self.stopping() {
                    return Err(STOPPED.into());
                }
            }
            // std does not compile for FreeBSD 11's 32-bit inode numbers (the PS5's form). One cast mends it.
            let std = new.join("lib/rustlib/src/rust/library/std/src/sys/fs/unix.rs");
            let text = fs::read_to_string(&std).map_err(at(&std))?;
            let mended = text.replace("d_ino: (*entry_ptr).d_fileno,", "d_ino: (*entry_ptr).d_fileno as u64,");
            if !mended.contains("d_fileno as u64") {
                return Err("Rust's source is not as expected.".into());
            }
            fs::write(&std, mended).map_err(at(&std))?;
            fs::write(new.join("version"), RUST).map_err(at(&new))?;
            remove(&rust)?;
            fs::rename(&new, &rust).map_err(at(&rust))?;
            let _ = remove(&downloads);
        }
        Ok(())
    }

    fn disc(&self, plan: &Plan) -> Done<()> {
        let file = if plan.ready { plan.game.join("sys/main.dol") } else { plan.game.clone() };
        let about = fs::metadata(&file).map_err(at(&file))?;
        let when = about.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let source = json!([plan.game.to_string_lossy(), about.len(), when, PACK_SHA256]);
        let (game, src) = (self.game(plan), self.home.join("src"));
        if self.saved()["disc"] == source && game.join("sys/main.dol").is_file() && src.join("game/code/table").is_dir() {
            self.say("This copy of the game was read before.".into());
            return Ok(());
        }
        self.save(&[("disc", Value::Null)])?;
        let sb4 = self.home.join(format!("kit/sb4{EXE}"));
        if !plan.ready {
            // Read whole into a new folder, so files of another version of the game never mix with it.
            let new = self.home.join("extracted.new");
            remove(&new)?;
            self.run(&sb4, &["extract", &plan.game.to_string_lossy(), "--out", &new.to_string_lossy()], &src, &[])?;
            if !is_galaxy_2(&new) {
                remove(&new)?;
                return Err("That disc image is another game, not Super Mario Galaxy 2.".into());
            }
            remove(&game)?;
            fs::rename(&new, &game).map_err(at(&game))?;
        }
        self.run(&sb4, &["recompile", &game.to_string_lossy()], &src, &[])?;
        self.save(&[("disc", source)])
    }

    fn game(&self, plan: &Plan) -> PathBuf {
        if plan.ready { plan.game.clone() } else { self.home.join("extracted") }
    }

    fn title(&self) -> PathBuf {
        self.home.join(ftp::TITLE)
    }

    /// title.sh's work: compile, link, sign.
    fn build(&self) -> Done<()> {
        let (rust, kit) = (self.home.join("rust"), self.home.join("kit"));
        let text = |p: PathBuf| p.to_string_lossy().into_owned();
        let cargo_home = self.home.join("cargo");
        fs::create_dir_all(&cargo_home).map_err(at(&cargo_home))?;
        // The two C libraries among FaceShip's crates come built, so no C compiler is needed.
        let lib = json!([format!("native={}", text(kit.join("lib")))]);
        let config = [("bzip2", "bz2"), ("lzma", "lzma")].map(|(links, name)| format!("[target.{TARGET}.{links}]\nrustc-link-lib = [\"static={name}\"]\nrustc-link-search = {lib}\n"));
        let file = cargo_home.join("config.toml");
        let mut config = config.concat();
        if cfg!(unix) {
            config += &format!("[target.{HOST}]\nlinker = {}\n", json!(text(kit.join("cc"))));
        }
        fs::write(&file, config).map_err(at(&file))?;
        let jobs = std::thread::available_parallelism().map_or(4, |n| n.get() as u64).min(system::memory_gb()).clamp(1, 16);
        let path = std::env::join_paths([rust.join("bin")].into_iter().chain(system::programs())).map_err(|e| e.to_string())?;
        let path = path.to_string_lossy().into_owned();
        let env = [
            ("PATH", path),
            ("CARGO_HOME", text(cargo_home)),
            ("CARGO_TARGET_DIR", text(self.home.join("target"))),
            ("CARGO_BUILD_JOBS", jobs.to_string()),
            ("CARGO_TERM_COLOR", "never".into()),
            ("RUSTC_BOOTSTRAP", "1".into()),
            ("RUST_LIBC_UNSTABLE_FREEBSD_VERSION", "11".into()),
            ("RUSTFLAGS", "-C target-cpu=znver2 -C relocation-model=pic -Z tls-model=emulated --cfg ps5 --check-cfg=cfg(ps5)".into()),
        ];
        let args = ["build", "--release", "--ignore-rust-version", "-Z", "build-std=std,panic_unwind", "--target", TARGET, "-p", "sb4-game-ps5"];
        self.run(&rust.join(format!("bin/cargo{EXE}")), &args, &self.home.join("src/game"), &env)?;

        let (link, out, bin) = (kit.join("link"), kit.join("out"), rust.join("lib/rustlib").join(HOST).join("bin"));
        remove(&out)?;
        fs::create_dir_all(&out).map_err(at(&out))?;
        // (On Linux these two do not find Rust's libraries by themselves. Windows has no such variable.)
        let libraries = [("LD_LIBRARY_PATH", text(rust.join("lib")))];
        let made = text(self.home.join("target").join(TARGET).join("release/libfaceship.a"));
        self.run(&bin.join(format!("rust-objcopy{EXE}")), &["--redefine-syms=rust.syms", &made, "../out/rust.a"], &link, &libraries)?;
        self.run(&bin.join(format!("rust-lld{EXE}")), &["-flavor", "gnu", "@link.rsp"], &link, &libraries)?;
        let tool = kit.join(format!("ps5-native-tool{EXE}"));
        self.run(&tool, &["link", "--in", "../out/pie.elf", "--out", "../out/eboot.elf", "--stub-dir", ".", "--stub", "libSceAgc.so", "--stub", "libSceAgcDriver.so",
            "--module-sdk", "0x02000009", "--companion-sdk", "0x08050001", "--file-name", "eboot.elf"], &link, &[])?;
        self.run(&tool, &["self", "--sign", "--in", "../out/eboot.elf", "--out", "../out/eboot.bin", "--magic", "0x1D3D154F"], &link, &[])?;
        self.run(&tool, &["self", "--inspect", "--file", "../out/eboot.bin"], &link, &[])?;
        let title = self.title();
        remove(&title)?;
        for f in ["sce_sys/param.json", "sce_sys/icon0.png", "sce_module/libc.prx"] {
            let to = title.join(f);
            fs::create_dir_all(to.parent().unwrap()).map_err(at(&to))?;
            fs::copy(kit.join("title").join(f), &to).map_err(at(&to))?;
        }
        fs::rename(out.join("eboot.bin"), title.join("eboot.bin")).map_err(at(&title))?;
        remove(&out)
    }

    /// The home screen's icon and background, from the player's own game files. The title keeps the
    /// kit's plain icon where they cannot be made.
    fn art(&self, plan: &Plan) -> Done<()> {
        let (game, to) = (self.game(plan).to_string_lossy().into_owned(), self.title().join("sce_sys").to_string_lossy().into_owned());
        let pack = plan.hd.as_ref().filter(|p| p.join("pack.toml").is_file()).map(|p| p.to_string_lossy().into_owned());
        let args: Vec<&str> = [Some(&game), Some(&to), pack.as_ref()].into_iter().flatten().map(String::as_str).collect();
        match self.run(&self.home.join(format!("kit/ps5-art{EXE}")), &args, &self.home, &[]) {
            Err(e) if e != STOPPED => self.say("The title keeps its plain icon.".into()),
            other => return other,
        }
        Ok(())
    }

    fn hd(&self, plan: &Plan) -> Done<()> {
        let (pack, models) = (self.home.join("hd/pack"), self.home.join("hd/models"));
        let args = ["build", &self.game(plan).to_string_lossy(), "--pack", &pack.to_string_lossy(), "--models", &models.to_string_lossy()].map(String::from);
        self.run(&self.home.join(format!("kit/sb4-hd-pack{EXE}")), &args.each_ref().map(String::as_str), &self.home, &[])
    }

    fn send(&self, plan: &Plan) -> Done<()> {
        let mut to = ftp::Ftp::open(&plan.console)?;
        if ftp::playing(&mut to) {
            return Err("FaceShip is open on your PS5. Close it there, then press Build again.".into());
        }
        drop(to);
        let (say, stopped) = (|line: String| self.say(line), || self.stopping());
        self.say("The game's files".into());
        ftp::tree(&plan.console, &self.game(plan), "/data/faceship/extracted", None, &say, &stopped)?;
        if let Some(pack) = &plan.hd {
            self.say("The HD textures".into());
            // FaceShip takes a pack with this file for a finished one, so it goes last.
            ftp::tree(&plan.console, pack, "/data/faceship/hd/pack", Some("pack.toml"), &say, &stopped)?;
        }
        self.say("FaceShip".into());
        ftp::title(&mut ftp::Ftp::open(&plan.console)?, &self.title(), &say, &stopped)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Unpacks a .tar.gz into a folder, each file where `place` says, if anywhere.
fn unpack(from: impl Read, to: &Path, place: impl Fn(&Path) -> Option<PathBuf>) -> Done<()> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(from));
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| format!("An archive is damaged: {e}"))?;
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        let Some(inside) = place(&path) else { continue };
        if !inside.components().all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
            return Err(format!("An archive has a file with a wrong name: {}", path.display()));
        }
        let to = to.join(inside);
        if entry.header().entry_type().is_dir() {
            fs::create_dir_all(&to).map_err(at(&to))?;
        } else if entry.header().entry_type().is_file() {
            fs::create_dir_all(to.parent().unwrap()).map_err(at(&to))?;
            let mut file = fs::File::create(&to).map_err(at(&to))?;
            std::io::copy(&mut entry, &mut file).map_err(at(&to))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let run = entry.header().mode().is_ok_and(|m| m & 0o111 != 0);
                fs::set_permissions(&to, fs::Permissions::from_mode(if run { 0o755 } else { 0o644 })).map_err(at(&to))?;
            }
        }
    }
    Ok(())
}
