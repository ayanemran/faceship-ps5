//! The tests as a payload, for the ELF loader.
use std::io::Write;
mod tests;
fn main() {
    let mut log = std::fs::File::create("/data/faceship-probe.log").ok();
    let mut say = move |s: String| { println!("{s}"); let _ = std::io::stdout().flush();
        if let Some(f) = log.as_mut() { let _ = writeln!(f, "{s}"); let _ = f.sync_all(); } };
    say("FaceShip PS5 probe 2".into());
    let _ = tests::FOLDER.set("/data/faceship-probe");
    std::panic::set_hook(Box::new(|_| {}));
    let failed = tests::run(&tests::TESTS, &mut say);
    say(format!("END  {failed} failed"));
}
