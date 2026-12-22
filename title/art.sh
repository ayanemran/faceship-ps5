#!/usr/bin/env bash
# art.sh <title's folder> <extracted> [HD pack] : the home screen's pictures from the player's own game files.
# Without them the title keeps the plain icon from icon.py: never a reason to stop the build.
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd); export CARGO_TARGET_DIR="$here/../work/target-art"
[[ -f $2/sys/main.dol ]] || exit 0
unset RUSTFLAGS RUSTC_BOOTSTRAP; export RUSTUP_TOOLCHAIN=${FACESHIP_TOOLCHAIN:-1.97.0}
pack=(); [[ -f ${3:-}/pack.toml ]] && pack=("$3")
cd "$here/art" && cargo build --release --ignore-rust-version && "$CARGO_TARGET_DIR/release/ps5-art" "$2" "$1/sce_sys" "${pack[@]}" ||
  echo "note: the title keeps its plain icon"
exit 0
