//! What the PS5 title's first start does with a disc image: `unpack <folder with images> <out>`.

use sb4_disc::first_start::{find, unpack};

fn main() {
    let args: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let image = find(&args[..1], "SB4E01").unwrap_or_else(|why| panic!("{why}"));
    let (start, mut last, mut calls) = (std::time::Instant::now(), 0, 0);
    unpack(&image, &args[1], |done, all| {
        assert!(done >= last && done <= all, "{done} of {all} after {last}");
        (last, calls) = (done, calls + 1);
    })
    .unwrap();
    println!("{}: {last} bytes in {:.1?}, told {calls} times", image.display(), start.elapsed());
}
