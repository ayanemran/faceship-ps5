//! Updates of the PS5 title by itself: GitHub says what the newest release is; its archive is
//! downloaded, checked against GitHub's own checksum, and put in this title's place. The program
//! that was there is kept beside the new one until that has started.

mod names;
mod sockets;

use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use ureq::unversioned::transport::{Connector, RustlsConnector};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub use names::{Names, look_up};

pub const LATEST: &str = "https://api.github.com/repos/ayanemran/faceship-ps5/releases/latest";
const FILES: &str = "https://github.com/ayanemran/faceship-ps5/releases/download/";
/// The largest file taken from the network.
const MOST: u64 = 200 << 20;
const PROGRAM: &str = "eboot.bin";
const NEW: &str = "eboot.new";
const OLD: &str = "eboot.old";

/// A file of the newest release.
#[derive(Debug, Clone)]
pub struct Newer {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

pub fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}

// (ring has no post-quantum key exchange, which rustls marks as deprecated; GitHub does not need it.)
#[allow(deprecated)]
fn agent() -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(tls)
        .user_agent("faceship-ps5")
        .timeout_resolve(None)
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(1200)))
        .build();
    ureq::Agent::with_parts(config, ().chain(sockets::Sockets).chain(RustlsConnector::default()), Names)
}

/// What is at `url`. `told` hears how many bytes are there, and says whether to go on.
pub fn fetch(url: &str, mut told: impl FnMut(u64) -> bool) -> Result<Vec<u8>, String> {
    let answer = agent().get(url).call().map_err(|e| e.to_string())?;
    let mut from = answer.into_body().into_with_config().limit(MOST).reader();
    let (mut all, mut part) = (Vec::new(), vec![0; 256 << 10]);
    loop {
        match from.read(&mut part).map_err(|e| e.to_string())? {
            0 => return Ok(all),
            n => all.extend_from_slice(&part[..n]),
        }
        if !told(all.len() as u64) {
            return Err("stopped".into());
        }
    }
}

/// The file of the newest release whose name `wanted` picks, if the answer is as expected.
pub fn read_release(answer: &[u8], wanted: impl Fn(&str) -> bool) -> Result<Newer, String> {
    let said: serde_json::Value = serde_json::from_slice(answer).map_err(|e| e.to_string())?;
    let version = said["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string();
    numbers(&version).ok_or("GitHub's answer has no version")?;
    let file = said["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"].as_str().is_some_and(&wanted))).ok_or("the newest release has no such file")?;
    let url = file["browser_download_url"].as_str().unwrap_or("").to_string();
    let sha256 = file["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or("").to_string();
    let size = file["size"].as_u64().unwrap_or(0);
    if sha256.len() != 64 || size == 0 || size > MOST || !url.starts_with(FILES) {
        return Err("the newest release is not as expected".into());
    }
    Ok(Newer { version, url, size, sha256 })
}

/// Downloads `file` and checks it. `told` as for [`fetch`].
pub fn download(file: &Newer, told: impl FnMut(u64) -> bool) -> Result<Vec<u8>, String> {
    let bytes = fetch(&file.url, told)?;
    let sha256: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if bytes.len() as u64 != file.size || sha256 != file.sha256 {
        return Err("the download did not arrive whole".into());
    }
    Ok(bytes)
}

/// Puts the title in `archive` (its folder is `title`) in the place of the one in `app`. The
/// program comes last: until then the one there still works.
pub fn install(archive: &[u8], title: &str, app: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|e| e.to_string())?;
    let (mut program, mut files) = (None, Vec::<(String, Vec<u8>)>::new());
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| e.to_string())?;
        if file.is_dir() {
            continue;
        }
        let name = file.name().map_err(|e| e.to_string())?.to_string();
        let name = name.strip_prefix(title).and_then(|n| n.strip_prefix('/')).filter(|n| safe(n)).ok_or_else(|| format!("{name} does not belong in the update"))?.to_string();
        let mut bytes = Vec::new();
        (&mut file).take(MOST + 1).read_to_end(&mut bytes).map_err(|e| format!("{name}: {e}"))?;
        if bytes.len() as u64 > MOST {
            return Err(format!("{name} is too large"));
        }
        if name == PROGRAM { program = Some(bytes) } else { files.push((name, bytes)) }
    }
    let program = program.filter(|p| p.len() > 1 << 20).ok_or("the update has no program")?;
    for (name, bytes) in files {
        let to = app.join(&name);
        if std::fs::read(&to).is_ok_and(|there| there == bytes) {
            continue;
        }
        let part = app.join(format!("{name}.new"));
        std::fs::create_dir_all(to.parent().unwrap_or(app)).and_then(|()| write(&part, &bytes)).and_then(|()| std::fs::rename(&part, &to)).map_err(|e| format!("{name}: {e}"))?;
    }
    write(&app.join(NEW), &program).map_err(|e| format!("the new program could not be written: {e}"))?;
    swap(app)
}

fn safe(name: &str) -> bool {
    !name.is_empty() && name.split('/').all(|p| !p.is_empty() && !p.starts_with('.') && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
}

fn write(to: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(to)?;
    std::io::Write::write_all(&mut file, bytes)?;
    file.sync_all()?;
    // As ShadowMountPlus and the file transfer leave a title's files: the console runs none that it may not.
    #[cfg(unix)]
    std::fs::set_permissions(to, std::os::unix::fs::PermissionsExt::from_mode(0o777))?;
    Ok(())
}

/// Puts `eboot.new` in the program's place, which becomes `eboot.old`.
pub fn swap(app: &Path) -> Result<(), String> {
    let [program, new, old] = [PROGRAM, NEW, OLD].map(|n| app.join(n));
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&program, &old).map_err(|e| format!("the program could not be set aside: {e}"))?;
    if let Err(e) = std::fs::rename(&new, &program) {
        let back = std::fs::rename(&old, &program);
        return Err(format!("the new program could not be put in place: {e}; the old one put back: {back:?}"));
    }
    Ok(())
}

/// Puts the program that was there before the update back. The new one becomes `eboot.new`.
pub fn undo(app: &Path) -> Result<(), String> {
    let [program, new, old] = [PROGRAM, NEW, OLD].map(|n| app.join(n));
    if !old.is_file() {
        return Err("there is no earlier program".into());
    }
    std::fs::rename(&program, &new).and_then(|()| std::fs::rename(&old, &program)).map_err(|e| e.to_string())
}
