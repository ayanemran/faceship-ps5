//! Converts a whole game: how long it takes, how large it is, and what is left to the interpreter.
//! `measure <main.dol> <sb4.cfg>`

use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let dol = std::fs::read(args.next().expect("a main.dol")).unwrap();
    let config = sb4_recomp::Config::parse(&std::fs::read_to_string(args.next().expect("an sb4.cfg")).unwrap()).unwrap();
    let start = Instant::now();
    let entries: Vec<u32> = config.entries.iter().copied().collect();
    let analysis = sb4_recomp::Analysis::run_with(&sb4_dol::Dol::parse(dol).unwrap(), &entries);
    eprintln!("found {} functions in {:.2?}", analysis.functions.len(), start.elapsed());
    let start = Instant::now();
    let image = converter::translate(&analysis, &config);
    eprintln!("converted {} instructions to {} bytes in {:.2?}", image.stats.instructions, image.code.len(), start.elapsed());
    let start = Instant::now();
    fn no_hook(_: &mut sb4_runtime::Cpu) {}
    let loaded = converter::Loaded::new(&image, |_| Some(no_hook)).unwrap();
    eprintln!("loaded {} functions in {:.2?}", loaded.functions().len(), start.elapsed());
    let mut asked: Vec<_> = image.stats.asked.iter().map(|(name, n)| (*n, *name)).collect();
    asked.sort_unstable_by(|a, b| b.cmp(a));
    eprintln!("left to the interpreter: {asked:?}");
}
