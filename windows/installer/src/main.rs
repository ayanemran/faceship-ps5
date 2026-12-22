//! FaceShip's installer for the PS5, for Windows: one program that brings what the build needs and
//! builds the game from the player's own copy, then sends it to their console.
//!
//! Its window is a page (installer.html, the same as installer.py's) shown by Edge, served to this PC
//! only. Everything is kept in one folder, %LOCALAPPDATA%\FaceShip-PS5: deleting it removes all of it.
//! The game's code is compiled there, on the player's PC; nothing made from the disc is in this program.
#![windows_subsystem = "windows"]

mod build;
mod ftp;
mod page;
mod windows;

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let home = std::env::var_os("FACESHIP_PS5_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("FaceShip-PS5")));
    let started = home.ok_or("Windows did not say where programs keep their files.".to_string()).and_then(|home| {
        std::fs::create_dir_all(&home).map_err(|e| format!("{}: {e}", home.display()))?;
        // One at a time: a second start shows the page of the first.
        let Some(lock) = windows::only_one(&home.join("installer.lock")) else {
            let url = std::fs::read_to_string(home.join("installer.url")).map_err(|_| "The installer is open already.".to_string())?;
            windows::show(&url, &home);
            return Ok(());
        };
        let server = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("The installer's page could not be opened: {e}"))?;
        let key = windows::random_key()?;
        let url = format!("http://127.0.0.1:{}/?key={key}", server.local_addr().map_err(|e| e.to_string())?.port());
        std::fs::write(home.join("installer.url"), &url).map_err(|e| e.to_string())?;
        if !args.iter().any(|a| a == "--no-window") {
            windows::show(&url, &home);
        }
        page::serve(server, key, Arc::new(build::Builder::new(home)));
        drop(lock);
        Ok(())
    });
    if let Err(e) = started {
        windows::message(&e);
    }
}
