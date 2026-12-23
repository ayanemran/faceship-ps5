#!/usr/bin/env bash
# from-parts.sh : the version that makes the game on the PS5 itself, to work/share/PPSA96402, as ./title.sh share
# makes it, but with the ready-made parts of windows/parts.sh get: no driver to build, and no disc. Then ./share.sh.
# Used by .github/workflows/follow.yml.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd); work="$here/work"; kit="$work/windows-kit"; T=x86_64-unknown-freebsd
source "$here/windows/mingw.sh"; bin="$work/$MINGW/bin"; out="$work/from-parts"; rm -rf "$out"; mkdir -p "$out/link" "$out/out"
"$here/converter/folder.sh"; unset FACESHIP_HOME; export FACESHIP_PS5_VERSION; FACESHIP_PS5_VERSION=$(cat "$here/VERSION")
export RUSTUP_TOOLCHAIN=${FACESHIP_TOOLCHAIN:-1.97.0} RUSTC_BOOTSTRAP=1 RUST_LIBC_UNSTABLE_FREEBSD_VERSION=11 CARGO_TARGET_DIR="$work/target-from-parts"
export RUSTFLAGS="-C target-cpu=znver2 -C relocation-model=pic -Z tls-model=emulated --remap-path-prefix=$here=/faceship-ps5 --remap-path-prefix=$HOME=/build --cfg ps5 --check-cfg=cfg(ps5)"
rustup component add llvm-tools 2>/dev/null; tools="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin"

# The C libraries among the crates, ready made. (ring's name has its version in it: another ring is an error here.)
lib() { printf '[target.%s.%s]\nrustc-link-lib = ["static=%s"]\nrustc-link-search = ["native=%s"]\n' "$T" "$1" "$2" "$3"; }
ring=$(basename "$kit"/share/libring_core_*.a .a); ring=${ring#lib}
{ lib bzip2 bz2 "$kit/lib"; lib lzma lzma "$kit/lib"; lib "$ring" "$ring" "$kit/share"; } > "$out/libs.toml"
(cd "$work/Faceship/game-converted" && cargo --config "$out/libs.toml" build --release --ignore-rust-version -Z build-std=std,panic_unwind --target $T -p sb4-game-ps5)

# From here as the installer does it (windows/installer/src/build.rs).
cp "$kit"/link/* "$out/link/"; cd "$out/link"
"$tools/rust-objcopy" --redefine-syms=rust.syms "$CARGO_TARGET_DIR/$T/release/libfaceship.a" ../out/rust.a
# What FaceShip names of the game's functions: each a trap, as in title.sh.
"$bin/llvm-nm" ../out/rust.a 2>/dev/null | awk '$NF ~ /^(orig_)?fn_[0-9a-f]+$/ { if ($(NF-1) == "U") u[$NF]; else d[$NF] }
  END { print ".text"; for (n in u) if (!(n in d)) print ".globl " n "\n" n ": ud2" }' > no-game.s
"$bin/clang" --target=$T -c no-game.s -o no-game.o
"$tools/rust-lld" -flavor gnu @link.rsp
"$here/windows/imports.sh" "$bin/llvm-nm" ../out/pie.elf .
tool="$kit/linux/ps5-native-tool"
"$tool" link --in ../out/pie.elf --out ../out/eboot.elf --stub-dir . --stub libSceAgc.so --stub libSceAgcDriver.so \
  --module-sdk 0x02000009 --companion-sdk 0x08050001 --file-name eboot.elf
app="$work/share/PPSA96402"; rm -rf "$app"; mkdir -p "$app/sce_sys" "$app/sce_module"
"$tool" self --sign --in ../out/eboot.elf --out "$app/eboot.bin" --magic 0x1D3D154F
"$tool" self --inspect --file "$app/eboot.bin"
cp "$here/faceship-title/sce_sys/param.json" "$app/sce_sys/"; cp "$kit/title/sce_module/libc.prx" "$app/sce_module/"
python3 "$here/title/icon-share.py" "$app/sce_sys/icon0.png"
mkdir -p "$work/title-share"; cp ../out/eboot.elf "$work/title-share/"  # share.sh looks through it
echo "built $app"
