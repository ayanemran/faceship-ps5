//! Copies the game to the player's console, as console.py does: through ftpsrv, on port 2121.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

pub const TITLE: &str = "PPSA96402";
const PORT: u16 = 2121;
type Done<T> = Result<T, String>;

pub struct Ftp {
    answers: BufReader<TcpStream>,
    commands: TcpStream,
    host: IpAddr,
}

fn io(e: std::io::Error) -> String {
    format!("The connection to the PS5 was lost: {e}")
}

fn connect(to: SocketAddr, seconds: u64) -> std::io::Result<TcpStream> {
    let s = TcpStream::connect_timeout(&to, Duration::from_secs(seconds))?;
    s.set_read_timeout(Some(Duration::from_secs(60)))?;
    s.set_write_timeout(Some(Duration::from_secs(60)))?;
    s.set_nodelay(true)?;
    Ok(s)
}

impl Ftp {
    pub fn open(console: &str) -> Done<Ftp> {
        let no = || format!("No PS5 with ftpsrv running answers at {console}. Start ftpsrv on it, or leave the address empty to build only.");
        let to = (console, PORT).to_socket_addrs().ok().and_then(|mut a| a.find(SocketAddr::is_ipv4)).ok_or_else(no)?;
        let commands = connect(to, 5).map_err(|_| no())?;
        let answers = BufReader::new(commands.try_clone().map_err(io)?);
        let mut ftp = Ftp { answers, commands, host: to.ip() };
        ftp.answer()?;
        if ftp.ask("USER anonymous")?.0 / 100 == 3 {
            ftp.want("PASS anonymous@")?;
        }
        ftp.want("TYPE I")?;
        Ok(ftp)
    }

    fn answer(&mut self) -> Done<(u16, String)> {
        let mut first = String::new();
        loop {
            let mut line = Vec::new();
            if self.answers.read_until(b'\n', &mut line).map_err(io)? == 0 {
                return Err("The PS5 closed the connection.".into());
            }
            let line = String::from_utf8_lossy(&line).trim_end().to_string();
            if first.is_empty() {
                first = line.clone();
            }
            // "250-..." goes on until a line with the same number and a space.
            let code = line.get(..3).and_then(|c| c.parse::<u16>().ok());
            if let Some(code) = code
                && line.as_bytes().get(3) != Some(&b'-')
                && first.get(..3) == line.get(..3)
            {
                return Ok((code, line));
            }
        }
    }

    fn ask(&mut self, command: &str) -> Done<(u16, String)> {
        if command.contains(['\r', '\n']) {
            return Err(format!("A file has a name the PS5 cannot take: {command:?}"));
        }
        self.commands.write_all(format!("{command}\r\n").as_bytes()).map_err(io)?;
        self.answer()
    }

    fn want(&mut self, command: &str) -> Done<String> {
        match self.ask(command)? {
            (100..=399, text) => Ok(text),
            (_, text) => Err(format!("The PS5 refused \"{command}\": {text}")),
        }
    }

    fn data(&mut self, command: &str) -> Done<TcpStream> {
        let text = self.want("PASV")?;
        let numbers: Vec<u16> = text.get(3..).unwrap_or("").split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
        let [.., high @ 0..=255, low @ 0..=255] = numbers[..] else { return Err(format!("The PS5 answered oddly: {text}")) };
        // Its own address, whatever the answer names.
        let s = connect(SocketAddr::new(self.host, high << 8 | low), 15).map_err(io)?;
        self.want(command)?;
        Ok(s)
    }

    fn finish(&mut self, s: TcpStream) -> Done<()> {
        drop(s);
        match self.answer()? {
            (200..=299, _) => Ok(()),
            (_, text) => Err(format!("The PS5 did not take a file: {text}")),
        }
    }

    pub fn read(&mut self, path: &str) -> Done<Vec<u8>> {
        let mut s = self.data(&format!("RETR {path}"))?;
        let mut out = Vec::new();
        s.read_to_end(&mut out).map_err(io)?;
        self.finish(s)?;
        Ok(out)
    }

    /// The files in a folder and their sizes; none if it is not there.
    fn list(&mut self, path: &str) -> HashMap<String, u64> {
        let mut text = Vec::new();
        let Ok(mut s) = self.data(&format!("LIST {path}")) else { return HashMap::new() };
        if s.read_to_end(&mut text).is_err() || self.finish(s).is_err() {
            return HashMap::new();
        }
        String::from_utf8_lossy(&text).lines().filter_map(listed).collect()
    }

    fn send(&mut self, file: &Path, to: &str, sent: &AtomicU64, stopped: &dyn Fn() -> bool) -> Done<()> {
        let mut from = File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut s = self.data(&format!("STOR {to}"))?;
        let mut piece = vec![0; 1 << 18];
        loop {
            if stopped() {
                return Err("Stopped.".into());
            }
            let n = from.read(&mut piece).map_err(|e| format!("{}: {e}", file.display()))?;
            if n == 0 {
                break;
            }
            s.write_all(&piece[..n]).map_err(io)?;
            sent.fetch_add(n as u64, Ordering::Relaxed);
        }
        self.finish(s)
    }

    fn folder(&mut self, path: &str) -> Done<()> {
        let mut at = String::new();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            at = format!("{at}/{part}");
            self.ask(&format!("MKD {at}"))?; // refused where it is there already
        }
        Ok(())
    }
}

/// A line of `ls -l`: the name and size of a file.
fn listed(line: &str) -> Option<(String, u64)> {
    let mut rest = line.trim_end();
    if !rest.starts_with('-') {
        return None;
    }
    let mut size = 0;
    for n in 0..8 {
        let (word, more) = rest.split_once(char::is_whitespace)?;
        if n == 4 {
            size = word.parse().ok()?;
        }
        rest = more.trim_start();
    }
    Some((rest.to_string(), size))
}

/// Whether ShadowMountPlus last saw FaceShip start. Its files must not change while it runs.
pub fn playing(ftp: &mut Ftp) -> bool {
    let log = ftp.read("/data/shadowmount/debug.log").unwrap_or_default();
    let log = String::from_utf8_lossy(&log);
    log.lines().rfind(|l| l.contains("[GAME]") && l.contains(TITLE)).is_some_and(|l| l.contains("started"))
}

/// The title: each file under another name first, then in the old one's place; the program last.
pub fn title(ftp: &mut Ftp, folder: &Path, say: &dyn Fn(String), stopped: &dyn Fn() -> bool) -> Done<()> {
    for name in ["sce_module/libc.prx", "sce_sys/icon0.png", "sce_sys/pic0.dds", "sce_sys/pic1.dds", "eboot.bin", "sce_sys/param.json"] {
        let file = folder.join(name);
        // (Without the backgrounds where they could not be made: see `Build::art`.)
        if name.ends_with(".dds") && !file.is_file() {
            continue;
        }
        let size = std::fs::metadata(&file).map_err(|e| format!("{}: {e}", file.display()))?.len();
        let to = format!("/data/homebrew/{TITLE}/{name}");
        let (at, last) = to.rsplit_once('/').unwrap();
        ftp.folder(at)?;
        let new = format!("{at}/.{last}.upload");
        say(format!("{name} ({} MB)", size.div_ceil(1 << 20)));
        ftp.send(&file, &new, &AtomicU64::new(0), stopped)?;
        ftp.ask(&format!("DELE {to}"))?;
        ftp.want(&format!("RNFR {new}"))?;
        ftp.want(&format!("RNTO {to}"))?;
        // The console may store a program a little larger than it was sent.
        let stored = ftp.list(at).get(last).copied().unwrap_or(0);
        if stored < size {
            return Err(format!("{name} did not arrive whole on the PS5. Press Build to send it again."));
        }
    }
    Ok(())
}

/// A folder and all in it, but what is there already; `last` goes when all else is there.
pub fn tree(console: &str, from: &Path, to: &str, last: Option<&str>, say: &(dyn Fn(String) + Sync), stopped: &(dyn Fn() -> bool + Sync)) -> Done<()> {
    let mut folders = Vec::new();
    collect(from, to.to_string(), &mut folders)?;
    let mut ftp = Ftp::open(console)?;
    let mut todo: Vec<(PathBuf, String, u64)> = Vec::new();
    let mut end = Vec::new();
    for (at, files) in &folders {
        if stopped() {
            return Err("Stopped.".into());
        }
        let there = ftp.list(at);
        if there.is_empty() {
            ftp.folder(at)?;
        }
        for (path, name, size) in files {
            let one = (path.clone(), format!("{at}/{name}"), *size);
            if at == to && Some(name.as_str()) == last {
                end.push(one);
            } else if there.get(name) != Some(size) {
                todo.push(one);
            }
        }
    }
    let total: u64 = todo.iter().map(|t| t.2).sum();
    say(format!("{} files to send, {} MB", todo.len(), total >> 20));
    let (next, sent, said) = (AtomicUsize::new(0), AtomicU64::new(0), AtomicU64::new(0));
    let failed = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..todo.len().min(6) {
            s.spawn(|| {
                let work = || -> Done<()> {
                    let mut ftp = Ftp::open(console)?;
                    while let Some((path, to, _)) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if failed.lock().unwrap().is_some() {
                            break;
                        }
                        ftp.send(path, to, &sent, stopped)?;
                        let mb = sent.load(Ordering::Relaxed) >> 20;
                        if mb >= said.load(Ordering::Relaxed) + 50 {
                            said.store(mb, Ordering::Relaxed);
                            say(format!("{mb} of {} MB sent", total >> 20));
                        }
                    }
                    Ok(())
                };
                if let Err(e) = work() {
                    failed.lock().unwrap().get_or_insert(e);
                }
            });
        }
    });
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    let mut ftp = Ftp::open(console)?;
    for (at, files) in &folders {
        let there = ftp.list(at);
        if let Some(f) = files.iter().find(|f| there.get(&f.1) != Some(&f.2) && !(at == to && Some(f.1.as_str()) == last)) {
            return Err(format!("{} did not arrive whole on the PS5. Press Build to send it again.", f.1));
        }
    }
    for (path, to, _) in &end {
        ftp.send(path, to, &sent, stopped)?;
    }
    Ok(())
}

type Folder = (String, Vec<(PathBuf, String, u64)>);

fn collect(from: &Path, to: String, out: &mut Vec<Folder>) -> Done<()> {
    let wrong = |e: std::io::Error| format!("{}: {e}", from.display());
    let (mut files, mut folders) = (Vec::new(), Vec::new());
    for e in std::fs::read_dir(from).map_err(wrong)? {
        let e = e.map_err(wrong)?;
        let (name, about) = (e.file_name().to_string_lossy().into_owned(), e.metadata().map_err(wrong)?);
        if about.is_dir() {
            folders.push((e.path(), format!("{to}/{name}")));
        } else {
            files.push((e.path(), name, about.len()));
        }
    }
    out.push((to, files));
    folders.into_iter().try_for_each(|(from, to)| collect(&from, to, out))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_line_of_a_listing_is_a_file_with_its_size() {
        let line = "-rwxrwxrwx   1 root  wheel   99055789 Dec 22 12:11 a file.bin\r";
        assert_eq!(super::listed(line), Some(("a file.bin".into(), 99055789)));
        assert_eq!(super::listed("drwxr-xr-x 2 root wheel 512 Dec 22 12:11 sce_sys"), None);
        assert_eq!(super::listed("total 4"), None);
    }
}
