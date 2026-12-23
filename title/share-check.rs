//! Is anything of the game in the title? `share-check <extracted> <title's folder or file>...`
//! Every 32 bytes of the game's files, unless plain filler, are looked for at every place.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const N: usize = 32;
const K: u64 = 0x100000001b3;

/// Names of files, by which FaceShip's own source finds them.
const NAMES: [&str; 2] = ["ModuleData/HomeButtonMenuWrapperRSO.rso", "title/00000001/00000002/data/setting.txt"];

fn files(at: &Path, out: &mut Vec<PathBuf>) {
    if at.is_file() { return out.push(at.into()); }
    for e in std::fs::read_dir(at).unwrap() { files(&e.unwrap().path(), out) }
}

fn hash(b: &[u8]) -> u64 { b.iter().fold(0, |h: u64, &x| h.wrapping_mul(K).wrapping_add(x as u64 + 1)) }

/// Filler and tables that anyone's file could hold: few different bytes, or counting (the alphabet, 1 2 3 in
/// numbers of any size).
fn plain(b: &[u8]) -> bool {
    let mut seen = [false; 256];
    b.iter().for_each(|&x| seen[x as usize] = true);
    let counts = |step: usize| {
        let by = |i: usize| b[i + step].wrapping_sub(b[i]);
        (0..N - step).filter(|&i| by(i) != by(i % step)).count() <= 2 * step.min(4)
    };
    seen.iter().filter(|&&s| s).count() < 12 || [1, 2, 4, 8].into_iter().any(counts)
        || b.windows(2).all(|p| p[1].wrapping_sub(p[0]) < 2) || NAMES.iter().any(|n| n.as_bytes().windows(N).any(|n| n == b))
}

fn main() {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let (mut game, mut ours) = (vec![], vec![]);
    files(&args[0], &mut game);
    args[1..].iter().for_each(|a| files(a, &mut ours));
    let mut known: HashMap<u64, u32> = HashMap::new();
    for (i, f) in game.iter().enumerate() {
        for b in std::fs::read(f).unwrap().chunks_exact(N).filter(|b| !plain(b)) { known.insert(hash(b), i as u32); }
    }
    let first = (1..N).fold(1u64, |p, _| p.wrapping_mul(K));
    let (mut found, mut last) = (0, 0);
    for f in &ours {
        let d = std::fs::read(f).unwrap();
        if d.len() < N { continue }
        let mut h = hash(&d[..N]);
        for at in 0..=d.len() - N {
            if at > 0 { h = h.wrapping_sub((d[at - 1] as u64 + 1).wrapping_mul(first)).wrapping_mul(K).wrapping_add(d[at + N - 1] as u64 + 1); }
            if let Some(&g) = known.get(&h) && !plain(&d[at..at + N]) {
                found += 1;
                let near = std::mem::replace(&mut last, at);
                if at < near || at - near > 256 { println!("{} at {at:#x}: as in {}: {:?}", f.display(), game[g as usize].display(), String::from_utf8_lossy(&d[at..at + N])); }
            }
        }
    }
    println!("{} pieces of {} game files looked for in {} files: {found} found", known.len(), game.len(), ours.len());
    if found > 0 { std::process::exit(1) }
}
