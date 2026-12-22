#!/usr/bin/env bash
# Sets up the PS5 build of FaceShip (Ubuntu 24.04, WSL2 is fine). Safe to run again.
# "setup.sh source" stops at FaceShip's source and Rust: enough for windows/make-exe.sh with ready-made parts.
# Needs: git curl unzip python3 clang-18 lld-18 llvm-18 build-essential, and rustup.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd); work="$here/work"; mkdir -p "$work"
export RUSTUP_TOOLCHAIN=${FACESHIP_TOOLCHAIN:-1.97.0}
FACESHIP_COMMIT=3aef36597dd2618f7b76915c980397f8a84993f1

if ! rustc --version >/dev/null 2>&1 || [[ ! -d $(rustc --print sysroot)/lib/rustlib/src/rust/library ]]; then
  rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal -c rust-src
fi
# std does not compile for FreeBSD 11's 32-bit inode numbers (the PS5's form). One cast mends it.
# This changes the toolchain's own copy of std's source; only -Z build-std builds use it.
std="$(rustc --print sysroot)/lib/rustlib/src/rust/library/std/src/sys/fs/unix.rs"
sed -i 's/d_ino: (\*entry_ptr)\.d_fileno,/d_ino: (*entry_ptr).d_fileno as u64,/' "$std"
grep -q 'd_fileno as u64' "$std" || { echo "std's source is not as expected: $std" >&2; exit 1; }

if [[ ${1:-} != source && ! -d $work/ps5-payload-sdk ]]; then
  curl -fL -o "$work/sdk.zip" https://github.com/ps5-payload-dev/sdk/releases/latest/download/ps5-payload-sdk.zip
  unzip -q "$work/sdk.zip" -d "$work"
fi
# A copy this script made follows the kit's patch when that changes. One without the mark is
# someone's own to work in, and is left alone.
patch_now=$(cat "$here/patches/"*.patch | sha256sum | cut -d ' ' -f 1); mark="$work/.faceship-patch"
if [[ ! -d $work/Faceship ]]; then
  rm -rf "$work/Faceship.new"
  git clone -q https://github.com/tangerineturtle1/Faceship "$work/Faceship.new"
  git -C "$work/Faceship.new" checkout -q -b ps5 "$FACESHIP_COMMIT"
  git -C "$work/Faceship.new" apply "$here/patches/"*.patch
  mv "$work/Faceship.new" "$work/Faceship"; echo "$patch_now" > "$mark"
elif [[ -f $mark && $(<"$mark") != "$patch_now" ]]; then
  git -C "$work/Faceship" cat-file -e "$FACESHIP_COMMIT" 2>/dev/null || git -C "$work/Faceship" fetch -q origin
  git -C "$work/Faceship" reset -q --hard "$FACESHIP_COMMIT"; git -C "$work/Faceship" clean -fdq
  git -C "$work/Faceship" apply "$here/patches/"*.patch; echo "$patch_now" > "$mark"
fi
[[ ${1:-} != source ]] || exit 0
"$work/ps5-payload-sdk/bin/prospero-clang" -O2 -c "$here/shim.c" -o "$here/shim.o"
echo "Ready. Next: ./build.sh probe"
