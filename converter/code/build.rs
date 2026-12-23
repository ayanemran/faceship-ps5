//! What must be known as FaceShip is compiled: where the version's addresses are, the hooks'
//! names, and the names of the game's functions that FaceShip's own code calls.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

fn main() {
    let game = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let id = std::env::var("FACESHIP_REGION").unwrap_or_else(|_| "SB4E01".into());
    println!("cargo:rerun-if-env-changed=FACESHIP_REGION");
    let read = |path: &Path| {
        println!("cargo:rerun-if-changed={}", path.display());
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let map_text = read(&game.join("regions").join(format!("{id}.map")));
    let config_text = read(&game.join("sb4.cfg"));
    let map = sb4_recomp::RegionMap::parse(&map_text).unwrap();
    let config = sb4_recomp::Config::parse(&config_text).unwrap();

    let mut out = String::new();
    writeln!(out, "pub const GAME_ID: &str = {:?};\nconst MAP: &str = {map_text:?};\nconst CONFIG: &str = {config_text:?};", map.game).unwrap();
    writeln!(out, "const RANGES: &[(u32, u32, u32)] = &{:?};", map.ranges()).unwrap();

    let hooks: BTreeSet<&String> = config.hooks.values().collect();
    writeln!(out, "unsafe extern \"Rust\" {{").unwrap();
    for hook in &hooks {
        writeln!(out, "    safe fn hle_{hook}(c: &mut Cpu);").unwrap();
    }
    writeln!(out, "}}\nfn hook(name: &str) -> Option<GuestFn> {{\n    Some(match name {{").unwrap();
    for hook in &hooks {
        writeln!(out, "        {hook:?} => hle_{hook},").unwrap();
    }
    writeln!(out, "        _ => return None,\n    }})\n}}").unwrap();

    // Each function named in FaceShip's own code goes to the converted one.
    let mut names = BTreeSet::new();
    let app = game.join("app").join("src");
    println!("cargo:rerun-if-changed={}", app.display());
    for file in std::fs::read_dir(&app).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            for word in read(&path).split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                let original = word.starts_with("orig_fn_");
                let Some(address) = word.strip_prefix(if original { "orig_fn_" } else { "fn_" }) else { continue };
                if let (8, Ok(address)) = (address.len(), u32::from_str_radix(address, 16)) {
                    names.insert((word.to_string(), original, address));
                }
            }
        }
    }
    writeln!(out, "/// Of the American version: the address, and whether the game's own code is meant and not its hook.\nstatic NAMED: [(u32, bool); {}] = [", names.len()).unwrap();
    for (_, original, address) in &names {
        writeln!(out, "    ({address:#x}, {original}),").unwrap();
    }
    writeln!(out, "];").unwrap();
    for (i, (name, _, _)) in names.iter().enumerate() {
        writeln!(out, "#[unsafe(no_mangle)]\npub fn {name}(c: &mut Cpu) {{\n    GAME.named[{i}](c)\n}}").unwrap();
    }
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("names.rs"), out).unwrap();
}
