// The pack windows/make-exe.sh makes (tools, driver, FaceShip's source) goes inside the program, and
// its checksum with it: an unpacked copy with another one is replaced.
fn main() {
    println!("cargo::rerun-if-env-changed=FACESHIP_PACK");
    println!("cargo::rerun-if-env-changed=FACESHIP_PACK_SHA256");
    let pack = std::env::var("FACESHIP_PACK").expect("windows/make-exe.sh builds this");
    println!("cargo::rerun-if-changed={pack}");
    println!("cargo::rustc-env=FACESHIP_PACK={pack}");
    println!("cargo::rustc-env=FACESHIP_PACK_SHA256={}", std::env::var("FACESHIP_PACK_SHA256").unwrap());
    println!("cargo::rerun-if-changed=../../VERSION");
    println!("cargo::rustc-env=FACESHIP_VERSION={}", std::fs::read_to_string("../../VERSION").unwrap().trim());
    println!("cargo::rerun-if-env-changed=FACESHIP_ICON");
    if let Ok(icon) = std::env::var("FACESHIP_ICON") {
        println!("cargo::rustc-link-arg-bins={icon}");
    }
}
