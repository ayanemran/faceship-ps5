#!/usr/bin/env bash
# make-exe.sh : the Windows installer, work/FaceShip-PS5-Installer.exe, from Ubuntu.
# After ./title.sh game with the game's code (make-kit.sh takes the link from that build). The .exe holds
# FaceShip's source with this kit's patch, the graphics driver and tools; nothing made from the disc.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd); work="$here/work"; ship="$work/Faceship"
# (FACESHIP_PARTS=1: with the ready-made parts of parts.sh get, so without the driver and the disc.)
[[ -n ${FACESHIP_PARTS:-} ]] || "$here/windows/make-kit.sh"
source "$here/windows/mingw.sh"; bin="$work/$MINGW/bin"; T=x86_64-pc-windows-gnullvm; stubs="$work/windows-tool/ispc"; mkdir -p "$stubs"
export RUSTUP_TOOLCHAIN=${FACESHIP_TOOLCHAIN:-1.97.0} PATH="$HOME/.cargo/bin:$bin:$PATH"
rustup target add "$T" 2>/dev/null
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="$bin/x86_64-w64-mingw32-clang"
export CC_x86_64_pc_windows_gnullvm="$bin/x86_64-w64-mingw32-clang" CXX_x86_64_pc_windows_gnullvm="$bin/x86_64-w64-mingw32-clang++" AR_x86_64_pc_windows_gnullvm="$bin/llvm-ar"
# (Without --remap-path-prefix the programs would hold the paths, and so the name, of whoever built them.)
flags="-C target-feature=+crt-static --remap-path-prefix=$HOME=/build"; build=(cargo build --release --ignore-rust-version --target "$T")

# FaceShip's own tool: reads the disc and turns the game's code into Rust.
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS="$flags"
(cd "$ship" && CARGO_TARGET_DIR="$work/target-windows" "${build[@]}" -p sb4)

# FaceShip's HD texture maker. Its texture compressor (intel_tex_2) comes built for Microsoft's compiler
# only: the same file under the name asked for, and what Microsoft's libraries would have given it. The
# part for phones' textures (ASTC) is left out; FaceShip does not use it.
(cd "$ship/tools/hd-pack" && cargo fetch --quiet --target "$T")
ispc=$(ls -d "$HOME"/.cargo/registry/src/*/intel_tex_2-0.5.0/src/ispc | head -1); mkdir -p "$stubs"
for n in kernel kernel_astc; do cmp -s "$ispc/${n}x86_64-pc-windows-msvc.lib" "$stubs/lib$n$T.a" || cp "$ispc/${n}x86_64-pc-windows-msvc.lib" "$stubs/lib$n$T.a"; done
for n in "ispc_texcomp_astc$T" "ispc_texcomp_astc$T-MD" "ispc_texcomp_astc$T-MT" libcpmt LIBCMT OLDNAMES; do
  [[ -f $stubs/lib$n.a ]] || "$bin/llvm-ar" rc "$stubs/lib$n.a"
done
printf '%s\n' '.globl _fltused' '.globl __chkstk' '.globl pack_block_c' .data '_fltused: .long 0x9875' .text \
  '__chkstk: jmp ___chkstk_ms' 'pack_block_c: ud2' > "$stubs/names.s"
"$bin/x86_64-w64-mingw32-clang" -c "$stubs/names.s" -o "$stubs/names.o"
(cd "$ship/tools/hd-pack" && CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS="$flags -L native=$stubs -C link-arg=$stubs/names.o" \
  CARGO_TARGET_DIR="$work/target-windows-hd" "${build[@]}")

# What makes the home screen's pictures from the player's files.
(cd "$here/title/art" && CARGO_TARGET_DIR="$work/target-windows-art" "${build[@]}")

kit="$work/windows-kit"
"$bin/llvm-strip" -o "$kit/ps5-art.exe" "$work/target-windows-art/$T/release/ps5-art.exe"
"$bin/llvm-strip" -o "$kit/sb4.exe" "$work/target-windows/$T/release/sb4.exe"
"$bin/llvm-strip" -o "$kit/sb4-hd-pack.exe" "$work/target-windows-hd/$T/release/sb4-hd-pack.exe"

# The licences of what is inside: the texts each project and crate brings.
lic="$kit/licenses"; mkdir -p "$lic"; crates=$(ls -d "$HOME"/.cargo/registry/src/*/ | head -1)
cp "$here/LICENSE" "$lic/GPL-3.0.txt"; cp "$here/CREDITS.md" "$lic/"
cp "$bin/../LICENSE.TXT" "$lic/LLVM.txt"
cp "$bin/../x86_64-w64-mingw32/share/mingw32/COPYING.MinGW-w64-runtime.txt" "$lic/MinGW-w64-runtime.txt"
cp "$crates"bzip2-sys-*/bzip2-*/LICENSE "$lic/bzip2.txt"; cp "$crates"liblzma-sys-*/xz/COPYING.0BSD "$lic/liblzma.txt"
sed -n '1,/^[^/]/p' "$ship/crates/render/shaders/fsr.wgsl" > "$lic/FSR.txt"
for d in "$ship" "$ship/tools/hd-pack" "$here/windows/installer"; do
  (cd "$d" && cargo metadata --format-version 1 --offline --filter-platform "$T" 2>/dev/null || cargo metadata --format-version 1 --filter-platform "$T")
done | python3 "$here/windows/licenses.py" > "$lic/Rust-crates.txt"

# The source as git knows it: game/code and extracted are ignored there, so they cannot get in.
list="$work/windows-pack.list"; git -C "$ship" ls-files -co --exclude-standard | grep -v '^android/' | sort > "$list"
if grep -E '^(game/code|extracted|hd)/|\.(rvz|iso|wbfs|dol)$' "$list"; then echo "files of the game in the source" >&2; exit 1; fi
same=(--owner=0 --group=0 --numeric-owner --mtime=@0 --sort=name --format=gnu)
tar "${same[@]}" -C "$ship" --transform 's,^,src/,' -cf "$work/windows-pack.tar" -T "$list"
tar "${same[@]}" -C "$work" --transform 's,^windows-kit,kit,' -rf "$work/windows-pack.tar" windows-kit
# Nothing of whoever builds this may leave with it. (GitHub's computers are nobody's, and the Windows
# compiler, made on one, names their folders in its own library.)
mine() { [[ -z ${GITHUB_ACTIONS:-} ]] && grep -aqF "$@"; }
if mine -e "$HOME/" -e "$(git -C "$here" config user.email || echo "$HOME/")" "$work/windows-pack.tar"; then echo "private paths or address in the pack" >&2; exit 1; fi
gzip -9nf "$work/windows-pack.tar"

export FACESHIP_PACK="$work/windows-pack.tar.gz"; FACESHIP_PACK_SHA256=$(sha256sum "$FACESHIP_PACK" | cut -d ' ' -f 1); export FACESHIP_PACK_SHA256
printf '1 ICON "%s"\n' "$ship/tools/sb4/setup-icon.ico" > "$work/windows-tool/icon.rc"
"$bin/x86_64-w64-mingw32-windres" "$work/windows-tool/icon.rc" -O coff -o "$work/windows-tool/icon.o"; export FACESHIP_ICON="$work/windows-tool/icon.o"
(cd "$here/windows/installer" && CARGO_TARGET_DIR="$work/target-installer" "${build[@]}")
if mine "$HOME/" "$work/target-installer/$T/release/FaceShip-PS5-Installer.exe"; then echo "private paths in the installer" >&2; exit 1; fi
cp "$work/target-installer/$T/release/FaceShip-PS5-Installer.exe" "$work/"; ls -lh "$work/FaceShip-PS5-Installer.exe"
