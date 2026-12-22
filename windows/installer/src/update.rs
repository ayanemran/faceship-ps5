//! The installer's own updates: GitHub says what the newest release is, and on the player's word that
//! one is downloaded, checked, put in this program's place and started.

use crate::system;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const VERSION: &str = env!("FACESHIP_VERSION");
/// What the program started after an update is told, so that it waits for this one to close.
pub const AFTER: &str = "--after-update";
const LATEST: &str = "https://api.github.com/repos/ayanemran/faceship-ps5/releases/latest";
const FILES: &str = "https://github.com/ayanemran/faceship-ps5/releases/download/";

pub struct Newer {
    pub version: String,
    url: String,
    sha256: String,
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}

/// The newest release, if it is newer than this program. (FACESHIP_PS5_UPDATES, another address, is for tests.)
pub fn newer() -> Result<Option<Newer>, String> {
    let test = std::env::var("FACESHIP_PS5_UPDATES").ok();
    let said = system::fetch(test.as_deref().unwrap_or(LATEST), None)?;
    let said: Value = serde_json::from_slice(&said).map_err(|e| e.to_string())?;
    let version = said["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string();
    if numbers(&version).ok_or("GitHub's answer has no version")? <= numbers(VERSION).ok_or("This program has no version")? {
        return Ok(None);
    }
    let file = said["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"] == system::NAME)).ok_or("The new release has no installer")?;
    let url = file["browser_download_url"].as_str().unwrap_or("").to_string();
    let sha256 = file["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or("").to_string();
    if sha256.len() != 64 || test.is_none() && !url.starts_with(FILES) {
        return Err("The new release is not as expected".into());
    }
    Ok(Some(Newer { version, url, sha256 }))
}

fn old(program: &Path) -> PathBuf {
    program.with_extension("old")
}

/// Puts the newest release in this program's place and starts it. This one must close right after.
pub fn install(home: &Path) -> Result<(), String> {
    let new = newer().map_err(|e| format!("The update could not be found: {e}."))?.ok_or("This is the newest version already.")?;
    let file = home.join("update.new");
    system::fetch(&new.url, Some(&file)).map_err(|e| format!("The update could not be downloaded: {e}."))?;
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    let sha256: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if sha256 != new.sha256 {
        let _ = std::fs::remove_file(&file);
        return Err("The update did not arrive whole. Try again.".into());
    }
    let me = system::program().map_err(|e| e.to_string())?;
    let was = old(&me);
    let _ = std::fs::remove_file(&was);
    // Windows lets a running program be renamed, though not replaced.
    let sorry = |e: std::io::Error| format!("The update could not be put in place ({e}). Download it from the project's page instead.");
    let may = std::fs::metadata(&me).map_err(sorry)?.permissions();
    std::fs::rename(&me, &was).map_err(sorry)?;
    let placed = std::fs::write(&me, &bytes).and_then(|()| std::fs::set_permissions(&me, may)).and_then(|()| Command::new(&me).args(std::env::args().skip(1).filter(|a| a != AFTER)).arg(AFTER).spawn());
    if let Err(e) = placed {
        let _ = std::fs::remove_file(&me);
        let _ = std::fs::rename(&was, &me);
        return Err(sorry(e));
    }
    let _ = std::fs::remove_file(&file);
    Ok(())
}

/// After an update: the program that was here before goes, once it has closed.
pub fn tidy() {
    std::thread::spawn(|| {
        let Ok(me) = system::program() else { return };
        for _ in 0..20 {
            if std::fs::remove_file(old(&me)).is_ok() || !old(&me).exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::numbers;
    #[test]
    fn versions() {
        assert!(numbers("v1.10.0") > numbers("1.9.9") && numbers("1.0.1") > numbers("v1.0.0"));
        assert!([numbers("1.0"), numbers("1.0.0.1"), numbers("parts-1"), numbers("")].iter().all(Option::is_none));
    }
}
