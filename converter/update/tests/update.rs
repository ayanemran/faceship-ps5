use std::io::Write;
use std::path::PathBuf;
use update::*;

fn folder(name: &str) -> PathBuf {
    let at = std::env::temp_dir().join(format!("faceship-update-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&at);
    std::fs::create_dir_all(at.join("sce_sys")).unwrap();
    std::fs::write(at.join("eboot.bin"), b"old").unwrap();
    std::fs::write(at.join("sce_sys/icon0.png"), b"old").unwrap();
    at
}
fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
fn program() -> Vec<u8> { (0..2_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect() }

#[test]
fn an_update_takes_the_title_s_place_and_can_be_undone() {
    let (at, new) = (folder("whole"), program());
    install(&archive(&[("T/eboot.bin", &new), ("T/sce_sys/icon0.png", b"new"), ("T/licenses/a.txt", b"x")]), "T", &at).unwrap();
    let read = |n: &str| std::fs::read(at.join(n)).unwrap();
    assert!(read("eboot.bin") == new && read("eboot.old") == b"old" && read("sce_sys/icon0.png") == b"new" && read("licenses/a.txt") == b"x");
    undo(&at).unwrap();
    assert!(read("eboot.bin") == b"old" && read("eboot.new") == new);
    std::fs::remove_dir_all(at).unwrap();
}

#[test]
fn a_bad_archive_changes_nothing() {
    let (at, new) = (folder("bad"), program());
    let whole = archive(&[("T/sce_sys/icon0.png", b"new"), ("T/eboot.bin", &new)]);
    let mut torn = whole.clone();
    let middle = torn.len() / 2;
    torn[middle] ^= 0x55;
    for bad in [whole[..whole.len() - 100].to_vec(), torn, archive(&[("T/sce_sys/icon0.png", b"new")]),
        archive(&[("T/eboot.bin", &new), ("T/../x", b"new")]), archive(&[("U/eboot.bin", &new)]), archive(&[("T/eboot.bin", b"short")])] {
        assert!(install(&bad, "T", &at).is_err());
        assert!(std::fs::read(at.join("eboot.bin")).unwrap() == b"old" && std::fs::read(at.join("sce_sys/icon0.png")).unwrap() == b"old");
    }
    std::fs::remove_dir_all(at).unwrap();
}

#[test]
fn releases() {
    let say = |url: &str, digest: &str| format!(r#"{{"tag_name":"v1.3.0","assets":[{{"name":"a.zip","size":5,"digest":"{digest}","browser_download_url":"{url}"}}]}}"#);
    let (url, digest) = ("https://github.com/ayanemran/faceship-ps5/releases/download/v1.3.0/a.zip", format!("sha256:{}", "0".repeat(64)));
    assert_eq!(read_release(say(url, &digest).as_bytes(), |n| n == "a.zip").unwrap().version, "1.3.0");
    assert!(read_release(say(url, &digest).as_bytes(), |n| n == "b.zip").is_err());
    assert!(read_release(say("https://example.com/a.zip", &digest).as_bytes(), |_| true).is_err());
    assert!(read_release(say(url, "").as_bytes(), |_| true).is_err());
    assert!(numbers("1.10.0") > numbers("v1.9.9"));
}

#[test]
fn asked_when_newer_and_not_put_off() {
    let (at, new) = (folder("local"), program());
    let zip = archive(&[("PPSA96402/eboot.bin", &new)]);
    let sum: String = <sha2::Sha256 as sha2::Digest>::digest(&zip).iter().map(|b| format!("{b:02x}")).collect();
    std::fs::write(at.join("FaceShip-PS5-1.3.0.zip"), &zip).unwrap();
    std::fs::write(at.join("latest.json"), format!(r#"{{"tag_name":"v1.3.0","body":"**nobody has tried it on a PS5 yet**","assets":[{{"name":"FaceShip-PS5-Installer.exe","size":1}},
        {{"name":"FaceShip-PS5-1.3.0.zip","size":{},"digest":"sha256:{sum}","browser_download_url":"https://github.com/ayanemran/faceship-ps5/releases/download/v1.3.0/FaceShip-PS5-1.3.0.zip"}}]}}"#, zip.len())).unwrap();
    assert!(look("1.3.0", Some(&at)).unwrap().is_none() && look("1.10.0", Some(&at)).unwrap().is_none());
    let file = look("1.2.9", Some(&at)).unwrap().unwrap();
    assert!(file.untried && get(&file, Some(&at), |_| true).unwrap() == zip);
    assert!(!is_put_off(&at, &file, 1000));
    put_off(&at, &file, 1000);
    assert!(is_put_off(&at, &file, 2000) && !is_put_off(&at, &file, 999) && !is_put_off(&at, &file, 1000 + 8 * 24 * 3600));
    assert!(!is_put_off(&at, &Newer { version: "1.3.1".into(), ..file.clone() }, 2000));
    std::fs::write(at.join("FaceShip-PS5-1.3.0.zip"), &zip[1..]).unwrap();
    assert!(get(&file, Some(&at), |_| true).is_err());
    std::fs::remove_dir_all(at).unwrap();
}

/// Over the network: `cargo test -- --ignored`.
#[test]
#[ignore]
fn from_github() {
    let file = read_release(&fetch(LATEST, |_| true).unwrap(), |n| n.ends_with(".exe")).unwrap();
    assert_eq!(download(&file, |_| true).unwrap().len() as u64, file.size);
    assert!(download(&Newer { sha256: "0".repeat(64), ..file }, |_| true).is_err());
}
