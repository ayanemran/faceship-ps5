#!/usr/bin/env bash
# make-app.sh : the installer for Linux, work/FaceShip-PS5-Installer.AppImage. Like windows/make-exe.sh, after
# ./title.sh game, or with FACESHIP_PARTS=1 and the ready-made parts of windows/parts.sh get.
# On Ubuntu 24.04. What it makes runs on Linux with glibc 2.35 or later (checked below).
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd); work="$here/work"; ship="$work/Faceship"
[[ -n ${FACESHIP_PARTS:-} ]] || "$here/windows/make-kit.sh"
T=x86_64-unknown-linux-gnu; export RUSTUP_TOOLCHAIN=${FACESHIP_TOOLCHAIN:-1.97.0} PATH="$HOME/.cargo/bin:$PATH"
# Ubuntu 24.04's headers give C code newer names for two old functions, which older Linuxes have not: here the
# old ones answer to them. Rust's own library names two new ones it can do without, and only uses for a kind of
# start nothing here asks for: they say, as an old system would, that there is no such thing.
mkdir -p "$work/linux-tool"; cat > "$work/linux-tool/older.c" <<'END'
#include <errno.h>
#include <stdarg.h>
extern long old_strtol(const char *, char **, int) __asm__("strtol");
extern int old_vsscanf(const char *, const char *, va_list) __asm__("vsscanf");
long __isoc23_strtol(const char *s, char **end, int base) { return old_strtol(s, end, base); }
int __isoc23_sscanf(const char *s, const char *f, ...) { va_list a; va_start(a, f); int n = old_vsscanf(s, f, a); va_end(a); return n; }
int pidfd_getpid(int fd) { errno = ENOSYS; return -1; }
int pidfd_spawnp(int *fd, const char *f, const void *a, const void *b, char *const *c, char *const *d) { return ENOSYS; }
END
gcc -O2 -fPIC -c "$work/linux-tool/older.c" -o "$work/linux-tool/older.o"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="--remap-path-prefix=$HOME=/build -C link-arg=$work/linux-tool/older.o"
export CFLAGS="-ffile-prefix-map=$HOME=/build" CXXFLAGS="-ffile-prefix-map=$HOME=/build"
build=(cargo build --release --ignore-rust-version --target "$T"); kit="$work/linux-kit"
# What makes an AppImage open: a small program put before the files, from the AppImage project.
RUNTIME=20251108; RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d; runtime="$work/appimage-runtime-$RUNTIME"
if [[ ! -f $runtime ]]; then
  curl -fsSL --retry 3 -o "$runtime.new" "https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME/runtime-x86_64"
  curl -fsSL --retry 3 -o "$runtime.txt" "https://raw.githubusercontent.com/AppImage/type2-runtime/$RUNTIME/LICENSE"
  echo "$RUNTIME_SHA256  $runtime.new" | sha256sum --check --strict --quiet; mv "$runtime.new" "$runtime"
fi
(cd "$ship" && CARGO_TARGET_DIR="$work/target-linux" "${build[@]}" -p sb4)
(cd "$ship/tools/hd-pack" && CARGO_TARGET_DIR="$work/target-linux-hd" "${build[@]}")
(cd "$here/title/art" && CARGO_TARGET_DIR="$work/target-linux-art" "${build[@]}")

rm -rf "$kit"; mkdir -p "$kit"
cp -r "$work/windows-kit/"{link,lib,title,licenses} "$work/windows-kit/linux/." "$kit/"; cp "$here/linux/cc" "$kit/"
rm -f "$kit/licenses/MinGW-w64-runtime.txt"
strip -o "$kit/ps5-art" "$work/target-linux-art/$T/release/ps5-art"
strip -o "$kit/sb4" "$work/target-linux/$T/release/sb4"
strip -o "$kit/sb4-hd-pack" "$work/target-linux-hd/$T/release/sb4-hd-pack"
cp "$runtime.txt" "$kit/licenses/AppImage-runtime.txt"
source "$here/windows/pack.sh"; licences "$T" "$kit"; make_pack linux-kit linux-pack

(cd "$here/windows/installer" && CARGO_TARGET_DIR="$work/target-installer" "${build[@]}")
program="$work/target-installer/$T/release/FaceShip-PS5-Installer"
if mine "$HOME/" "$program"; then echo "private paths in the installer" >&2; exit 1; fi
for f in "$program" "$kit"/{sb4,sb4-hd-pack,ps5-art,ps5-native-tool}; do
  new=$(readelf -W --dyn-syms "$f" 2>/dev/null | grep -oP '@GLIBC_\K[0-9.]+' | sort -V | tail -1 || true)
  echo "${f##*/}: glibc ${new:-none}"
  [[ $(printf '%s\n' "${new:-2}" 2.35 | sort -V | tail -1) == 2.35 ]] || old=1
done
[[ -z ${old:-} ]] || { echo "too new for the Linuxes this is for" >&2; exit 1; }

app="$work/linux-app"; rm -rf "$app"; mkdir -p "$app"
strip -o "$app/AppRun" "$program"; python3 "$here/title/icon.py" "$app/faceship-ps5.png"; ln -s faceship-ps5.png "$app/.DirIcon"
cat > "$app/faceship-ps5.desktop" <<END
[Desktop Entry]
Type=Application
Name=FaceShip for PS5
Comment=Builds FaceShip for a PS5 from your own copy of the game
Exec=AppRun
Icon=faceship-ps5
Categories=Game;
Terminal=false
END
out="$work/FaceShip-PS5-Installer.AppImage"; rm -f "$work/linux-app.squashfs"
mksquashfs "$app" "$work/linux-app.squashfs" -root-owned -noappend -quiet -no-progress -comp zstd -mkfs-time 0 -all-time 0
cat "$runtime" "$work/linux-app.squashfs" > "$out.new"; chmod +x "$out.new"; mv "$out.new" "$out"; ls -lh "$out"
