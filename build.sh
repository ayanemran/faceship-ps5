#!/usr/bin/env bash
# build.sh probe : the test program, to work/rust-probe.elf
# build.sh check : compile-check FaceShip's game program for the PS5 (no game copy needed)
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd); work="$here/work"
export RUSTUP_TOOLCHAIN=${FACESHIP_TOOLCHAIN:-1.97.0} RUSTC_BOOTSTRAP=1 RUST_LIBC_UNSTABLE_FREEBSD_VERSION=11
export PS5_PAYLOAD_SDK="$work/ps5-payload-sdk" CARGO_TARGET_DIR="$work/target"
export CARGO_TARGET_X86_64_UNKNOWN_FREEBSD_LINKER="$here/ps5-link.sh"
export RUSTFLAGS="-C target-cpu=znver2 -C relocation-model=pic -Z tls-model=emulated -C default-linker-libraries=no"
opts=(--release --ignore-rust-version -Z build-std=std,panic_unwind --target x86_64-unknown-freebsd)
case ${1:-} in
  probe) (cd "$here/probe" && cargo build "${opts[@]}")
         cp "$CARGO_TARGET_DIR/x86_64-unknown-freebsd/release/rust-probe" "$work/rust-probe.elf"
         echo "built $work/rust-probe.elf" ;;
  check) cd "$work/Faceship/game"
         [[ -d code/table ]] || { mkdir -p code; cp -r stand-in code/table; }
         cargo check "${opts[@]}"; echo "FaceShip's game program compiles for the PS5" ;;
  *) echo "usage: build.sh probe|check" >&2; exit 2 ;;
esac
