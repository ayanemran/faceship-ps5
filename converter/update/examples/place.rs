//! What the title does with a release: `place <folder that stands in for GitHub> <title's folder>`.
use std::path::Path;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let local = Some(Path::new(&args[0]));
    let file = update::look("1.2.9", local).unwrap().expect("nothing newer");
    let archive = update::get(&file, local, |_| true).unwrap();
    update::install(&archive, "PPSA96402", Path::new(&args[1])).unwrap();
    println!("{} is in place", file.version);
}
