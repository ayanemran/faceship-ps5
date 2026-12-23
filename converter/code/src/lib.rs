//! The game's code, made from the player's own `main.dol` as FaceShip starts: no compiler, and
//! nothing of the game in the program. To FaceShip it looks like what `sb4 recompile` generates.

use sb4_runtime::{Cpu, GuestFn};
use std::sync::LazyLock;
use std::time::Instant;

include!(concat!(env!("OUT_DIR"), "/names.rs"));

/// (Every version's program starts at the same address.)
pub const ENTRY_POINT: u32 = 0x8000_4050;

/// Where what is at `address` of the American version is in this one.
pub const fn at(address: u32) -> u32 {
    let mut i = 0;
    while i < RANGES.len() {
        let (low, high, moved) = RANGES[i];
        if low <= address && address < high {
            return address.wrapping_add(moved);
        }
        i += 1;
    }
    panic!("this version of the game has no counterpart of that address")
}

#[derive(Default)]
struct Game {
    functions: Vec<(u32, GuestFn)>,
    code: Vec<(u32, u32, u32)>,
    noreturn: Vec<u32>,
    idle: Vec<u32>,
    named: Vec<GuestFn>,
}

static GAME: LazyLock<Game> = LazyLock::new(|| {
    let path = std::env::var("FACESHIP_DOL").unwrap_or_else(|_| "/data/faceship/extracted/sys/main.dol".into());
    make(&path).unwrap_or_else(|e| {
        eprintln!("[converter] {path}: {e}");
        Game::default()
    })
});

fn make(path: &str) -> Result<Game, String> {
    let start = Instant::now();
    let dol = std::fs::read(path).map_err(|e| e.to_string())?;
    let dol = sb4_dol::Dol::parse(dol).map_err(|e| e.to_string())?;
    let map = sb4_recomp::RegionMap::parse(MAP)?;
    let config = sb4_recomp::Config::parse(CONFIG)?.moved(&map)?;
    let entries: Vec<u32> = config.entries.iter().copied().collect();
    let analysis = sb4_recomp::Analysis::run_with(&dol, &entries);
    if let Some(addr) = config.hooks.keys().chain(&config.noreturn).find(|addr| !analysis.entries.contains_key(addr)) {
        return Err(format!("it is not the program of {GAME_ID}: no function starts at {addr:#010x}"));
    }
    let image = converter::translate(&analysis, &config);
    let bytes = image.code.len();
    let loaded = converter::Loaded::new(image, hook)?;
    let functions = loaded.functions();
    let originals = loaded.originals();

    let find = |list: &[(u32, GuestFn)], addr: u32| list.binary_search_by_key(&addr, |f| f.0).ok().map(|i| list[i].1);
    let named = NAMED.iter().map(|&(addr, original)| map.to(addr).and_then(|addr| find(if original { &originals } else { &functions }, addr)).unwrap_or(nowhere)).collect();
    // As the generated table has it: where each function's code is, but for the hooked ones.
    let mut code: Vec<(u32, u32, u32)> = Vec::new();
    for (i, f) in analysis.functions.iter().enumerate().filter(|(_, f)| !config.hooks.contains_key(&f.entry)) {
        let first = code.len();
        for block in &f.blocks {
            match code[first..].last_mut() {
                Some(last) if last.1 == block.start => last.1 = block.end,
                _ => code.push((block.start, block.end, i as u32)),
            }
        }
    }
    code.sort_unstable();
    eprintln!("[converter] {} functions of {GAME_ID} made into {:.1} MB of code in {:.2?}", functions.len(), bytes as f64 / 1e6, start.elapsed());
    Ok(Game { functions, code, noreturn: config.noreturn.into_iter().collect(), idle: config.idle.into_iter().collect(), named })
}

fn nowhere(_: &mut Cpu) {
    panic!("FaceShip called a function this version of the game does not have");
}

pub static FUNCTIONS: LazyLock<&'static [(u32, GuestFn)]> = LazyLock::new(|| &GAME.functions);
pub static CODE: LazyLock<&'static [(u32, u32, u32)]> = LazyLock::new(|| &GAME.code);
pub static NORETURN: LazyLock<&'static [u32]> = LazyLock::new(|| &GAME.noreturn);
pub static IDLE: LazyLock<&'static [u32]> = LazyLock::new(|| &GAME.idle);
