#!/usr/bin/env bash
# Compiles FaceShip's PS5 version and links it with the installer's own parts and commands, as a player's PC
# would, but with FaceShip's stand-in for the game's code. So it needs no disc, and it says nothing about how
# the game runs. After make-exe.sh or parts.sh get.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd); work="$here/work"; kit="$work/windows-kit"; T=x86_64-unknown-freebsd
source "$here/windows/mingw.sh"; bin="$work/$MINGW/bin"; out="$work/check"; rm -rf "$out"; mkdir -p "$out/link" "$out/out"
export RUSTUP_TOOLCHAIN=${FACESHIP_TOOLCHAIN:-1.97.0} RUSTC_BOOTSTRAP=1 RUST_LIBC_UNSTABLE_FREEBSD_VERSION=11 CARGO_TARGET_DIR="$work/target-check"
export RUSTFLAGS="-C target-cpu=znver2 -C relocation-model=pic -Z tls-model=emulated --cfg ps5 --check-cfg=cfg(ps5)"
rustup component add llvm-tools 2>/dev/null; tools="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin"

# A copy of the source, so that the stand-in never mixes with a player's own code.
rm -rf "$work/check-src"; mkdir "$work/check-src"
git -C "$work/Faceship" ls-files -co --exclude-standard | grep -v '^android/' | tar -C "$work/Faceship" -cf - -T - | tar -C "$work/check-src" -xf -
game="$work/check-src/game"; mkdir -p "$game/code"; cp -r "$game/stand-in" "$game/code/table"
for l in "bzip2 bz2" "lzma lzma"; do set -- $l; printf '[target.%s.%s]\nrustc-link-lib = ["static=%s"]\nrustc-link-search = ["native=%s"]\n' $T $1 $2 "$kit/lib"; done > "$out/libs.toml"
(cd "$game" && cargo --config "$out/libs.toml" build --release --ignore-rust-version -Z build-std=std,panic_unwind --target $T -p sb4-game-ps5)

cp "$kit"/link/* "$out/link/"; cd "$out/link"
"$tools/rust-objcopy" --redefine-syms=rust.syms "$CARGO_TARGET_DIR/$T/release/libfaceship.a" ../out/rust.a
# The game's functions FaceShip names: each a trap here.
"$bin/llvm-nm" ../out/rust.a 2>/dev/null | awk '$NF ~ /^(orig_)?fn_[0-9a-f]+$/ { if ($(NF-1) == "U") u[$NF]; else d[$NF] }
  END { print ".text"; for (n in u) if (!(n in d)) print ".globl " n "\n" n ": ud2" }' > no-game.s
"$bin/clang" --target=$T -c no-game.s -o no-game.o
"$tools/rust-lld" -flavor gnu @link.rsp
# As in title.sh: every function asked of the console must be one a title is given.
missing=$(comm -23 <("$bin/llvm-nm" -D --undefined-only ../out/pie.elf | awk '{ sub(/@.*/, "", $NF); print $NF }' | sort -u) \
  <(for so in *.so; do case $so in libkernel_sys.so|libScePosixForWebKit.so) continue ;; esac
      "$bin/llvm-nm" -D --defined-only "$so" 2>/dev/null | awk '{ sub(/@.*/, "", $NF); print $NF }'; done | sort -u))
[[ -z $missing ]] || { echo "the console gives a title none of these:" $missing >&2; exit 1; }
echo "The PS5 version compiles and links: $(stat -c %s ../out/pie.elf) bytes"
