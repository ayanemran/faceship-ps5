//! `check <folder>`: does what a title would with the release `FaceShip-PS5-<version>.zip` in the folder, on a
//! title made up for it, and compares what comes of it with the archive.
use sha2::Digest;
use std::io::Read;
use std::path::Path;

fn main() {
    let folder = std::env::args().nth(1).expect("a folder");
    let names: Vec<String> = std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".zip")).collect();
    let [name] = &names[..] else { panic!("one archive is wanted: {names:?}") };
    let version = name.strip_prefix("FaceShip-PS5-").and_then(|n| n.strip_suffix(".zip")).expect("its name");
    let bytes = std::fs::read(Path::new(&folder).join(name)).unwrap();
    let sum: String = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    // The answer GitHub would give.
    let url = format!("https://github.com/ayanemran/faceship-ps5/releases/download/v{version}/{name}");
    let answer = serde_json::json!({"tag_name": format!("v{version}"), "body": "", "assets": [{"name": name, "size": bytes.len(), "digest": format!("sha256:{sum}"), "browser_download_url": url}]});
    let at = std::env::temp_dir().join(format!("faceship-update-{}", std::process::id()));
    let app = at.join("app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(at.join("latest.json"), answer.to_string()).unwrap();
    std::fs::write(at.join(name), &bytes).unwrap();
    std::fs::write(app.join("eboot.bin"), "the one before").unwrap();

    assert!(update::look(version, Some(&at)).unwrap().is_none(), "offered to itself");
    let file = update::look("0.0.1", Some(&at)).unwrap().expect("not offered");
    update::install(&update::get(&file, Some(&at), |_| true).unwrap(), "PPSA96402", &app).unwrap();
    assert!(std::fs::read(app.join("eboot.old")).unwrap() == b"the one before");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let mut right = Vec::new();
        entry.read_to_end(&mut right).unwrap();
        let path = entry.name().unwrap().strip_prefix("PPSA96402/").unwrap().to_string();
        assert!(std::fs::read(app.join(&path)).unwrap() == right, "{path}");
    }
    println!("{name}: {} files in place", archive.len());
    std::fs::remove_dir_all(at).unwrap();
}
