//! FaceShip's installer for the PS5, for Windows and Linux: one program that brings what the build needs and
//! builds the game from the player's own copy, then sends it to their console.
//!
//! Its window is a page (installer.html, the same as installer.py's) shown by Edge or the player's
//! browser, served to this PC only. Everything is kept in one folder (%LOCALAPPDATA%\FaceShip-PS5, or
//! ~/.local/share/faceship-ps5): deleting it removes all of it.
//! The game's code is compiled there, on the player's PC; nothing made from the disc is in this program.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod build;
mod ftp;
mod page;
mod update;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(unix, path = "linux.rs")]
mod system;

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let home = std::env::var_os("FACESHIP_PS5_HOME").map(PathBuf::from).or_else(system::home);
    let started = home.ok_or("The system did not say where programs keep their files.".to_string()).and_then(|home| {
        std::fs::create_dir_all(&home).map_err(|e| format!("{}: {e}", home.display()))?;
        // One at a time: a second start shows the page of the first. After an update, that one is closing.
        let updated = args.iter().any(|a| a == update::AFTER);
        let mut lock = system::only_one(&home.join("installer.lock"));
        for _ in 0..if updated { 40 } else { 0 } {
            if lock.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
            lock = system::only_one(&home.join("installer.lock"));
        }
        let Some(lock) = lock else {
            let url = std::fs::read_to_string(home.join("installer.url")).map_err(|_| "The installer is open already.".to_string())?;
            system::show(&url, &home);
            return Ok(());
        };
        let server = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("The installer's page could not be opened: {e}"))?;
        let key = system::random_key()?;
        let url = format!("http://127.0.0.1:{}/?key={key}", server.local_addr().map_err(|e| e.to_string())?.port());
        std::fs::write(home.join("installer.url"), &url).map_err(|e| e.to_string())?;
        if !args.iter().any(|a| a == "--no-window") {
            system::show(&url, &home);
        }
        update::tidy();
        page::serve(server, key, Arc::new(build::Builder::new(home, updated)));
        drop(lock);
        Ok(())
    });
    if let Err(e) = started {
        system::message(&e);
    }
}
