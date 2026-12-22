//! The page and its few requests. Only the page this program opened has the key, so no other site
//! can start anything, and it answers this PC only.

use crate::{build::Builder, system, update};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("../../../installer.html");
/// Closed this long after the page last asked for anything (it asks every few seconds; a browser
/// lets a page in the background ask once a minute).
const GONE: Duration = Duration::from_secs(150);

pub fn serve(server: TcpListener, key: String, builder: Arc<Builder>) {
    let heard = Arc::new(Mutex::new(Instant::now()));
    {
        let (heard, builder) = (heard.clone(), builder.clone());
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(5));
                if !builder.running() && heard.lock().unwrap().elapsed() > GONE {
                    std::process::exit(0);
                }
            }
        });
    }
    for s in server.incoming().flatten() {
        let (heard, builder, key) = (heard.clone(), builder.clone(), key.clone());
        std::thread::spawn(move || {
            let _ = one(s, &key, &builder, &heard);
        });
    }
}

fn one(s: TcpStream, key: &str, builder: &Arc<Builder>, heard: &Mutex<Instant>) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut from = BufReader::new(s.try_clone()?.take(1 << 17));
    let mut line = String::new();
    from.read_line(&mut line)?;
    let mut words = line.split_whitespace();
    let (method, path) = (words.next().unwrap_or("").to_string(), words.next().unwrap_or("").to_string());
    let (mut length, mut given) = (0usize, String::new());
    loop {
        line.clear();
        if from.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap_or(0),
                "x-key" => given = value.trim().to_string(),
                _ => {}
            }
        }
    }
    if method == "GET" {
        return if path == format!("/?key={key}") { answer(s, 200, "text/html", PAGE.as_bytes()) } else { answer(s, 403, "text/plain", b"Open the installer again.") };
    }
    if method != "POST" || given != key {
        return answer(s, 403, "application/json", json!({"error": "This page is from an earlier start. Open the installer again."}).to_string().as_bytes());
    }
    *heard.lock().unwrap() = Instant::now();
    let mut body = vec![0; length.min(1 << 16)];
    from.read_exact(&mut body)?;
    let ask: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let text = |name: &str| ask[name].as_str().unwrap_or("").trim().to_string();
    let result = match path.as_str() {
        "/state" => Ok(builder.state()),
        "/begin" => Ok(builder.begin()),
        "/pick" => system::pick(&text("what")).map(|p| json!({"path": p})),
        // (No internet, or GitHub busy: nothing is said, and the build may still work.)
        "/newer" => Ok(json!({"version": update::newer().ok().flatten().map(|n| n.version)})),
        "/update" => builder.update().map(|()| json!({"closing": true})),
        "/browse" => browse(&text("at"), ask["folders"].as_bool().unwrap_or(false)),
        "/build" => builder.start(&ask).map(|()| builder.state()),
        "/stop" => {
            builder.stop();
            Ok(builder.state())
        }
        _ => Err("Unknown.".into()),
    };
    *heard.lock().unwrap() = Instant::now();
    let closing = path == "/update" && result.is_ok();
    let answered = match result {
        Ok(v) => answer(s, 200, "application/json", v.to_string().as_bytes()),
        Err(e) => answer(s, 400, "application/json", json!({"error": e}).to_string().as_bytes()),
    };
    if closing {
        // The new one is waiting for this one to go.
        std::thread::sleep(Duration::from_millis(500));
        std::process::exit(0);
    }
    answered
}

/// A folder's contents, for the page's own window for choosing (where the desktop has none).
fn browse(at: &str, folders_only: bool) -> Result<Value, String> {
    let first = std::env::home_dir().unwrap_or_else(|| "/".into());
    let mut folder = if at.is_empty() { first.clone() } else { std::path::PathBuf::from(at) };
    if !folder.is_dir() {
        folder = folder.parent().filter(|p| p.is_dir()).map_or(first.clone(), Into::into);
    }
    let mut entries: Vec<(bool, String, String)> = Vec::new();
    for e in std::fs::read_dir(&folder).map_err(|e| format!("{} cannot be opened: {e}", folder.display()))?.flatten() {
        let (name, path) = (e.file_name().to_string_lossy().into_owned(), e.path());
        let disc = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("rvz") || x.eq_ignore_ascii_case("wia"));
        if !name.starts_with('.') && (path.is_dir() || disc && !folders_only) {
            entries.push((!path.is_dir(), name, path.to_string_lossy().into_owned()));
        }
    }
    entries.sort_by_key(|e| (e.0, e.1.to_lowercase()));
    let entries: Vec<Value> = entries.iter().map(|(file, name, path)| json!({"name": name, "path": path, "folder": !file})).collect();
    let drives: Vec<_> = [first, "/run/media".into(), "/media".into(), "/mnt".into(), "/".into()].into_iter().filter(|p| p.is_dir()).collect();
    Ok(json!({"at": folder, "up": folder.parent().unwrap_or(&folder), "drives": drives, "entries": entries}))
}

fn answer(mut s: TcpStream, code: u16, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        s,
        "HTTP/1.1 {code} .\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(body)
}
