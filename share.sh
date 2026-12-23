#!/usr/bin/env bash
# share.sh : the version that makes the game on the PS5 itself, fit to be given to others:
#            work/share/FaceShip-PS5-<version>.zip. It publishes nothing. After ./title.sh share.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd); work="$here/work"; ship="$work/Faceship"; vk="$work/PS5_Vulkan"
version=$(cat "$here/VERSION"); out="$work/share"; app="$out/PPSA96402"; lic="$app/licenses"
[[ -f $app/eboot.bin ]] || { echo "first: ./title.sh share" >&2; exit 1; }

# The licence texts of what is inside, and where its source is.
rm -rf "$lic"; mkdir -p "$lic"; cp "$here/LICENSE" "$lic/GPL-3.0.txt"; cp "$here/CREDITS.md" "$lic/"
crates=$(ls -d "$HOME"/.cargo/registry/src/*/ | head -1); cp "$crates"bzip2-sys-*/bzip2-*/LICENSE "$lic/bzip2.txt"
sed -n '1,/^[^/]/p' "$ship/crates/render/shaders/fsr.wgsl" > "$lic/FSR.txt"
# Only the crates that are in the program, not all those FaceShip's tools name.
(cd "$ship/game-converted" && cargo +1.97.0 metadata --format-version 1 --offline --filter-platform x86_64-unknown-freebsd) | python3 -c '
import json, sys
d = json.load(sys.stdin); nodes = {n["id"]: n for n in d["resolve"]["nodes"]}
left, used = [p["id"] for p in d["packages"] if p["name"] == "sb4-game-ps5"], set()
while left:
    i = left.pop()
    if i not in used:
        used.add(i); left += [x["pkg"] for x in nodes[i]["deps"] if any(k["kind"] is None for k in x["dep_kinds"])]
d["packages"] = [p for p in d["packages"] if p["id"] in used]; json.dump(d, sys.stdout)' | python3 "$here/windows/licenses.py" | sed "1s/.*/The Rust crates in the program, and the licences they come with./" > "$lic/Rust-crates.txt"
rust=$(rustc +1.97.0 --print sysroot)/share/doc/rust; cp "$rust/COPYRIGHT-library.html" "$lic/Rust.html"
for f in "$crates"epaint_default_fonts-0.29.1/fonts/*.txt; do cp "$f" "$lic/font-$(basename "$f")"; done
cp "$vk/NOTICE.md" "$lic/PS5_Vulkan-NOTICE.md"; cp "$work/PS5_Mesa/docs/license.rst" "$lic/Mesa.txt"; cp "$work/PS5_Mesa/licenses/MIT" "$lic/Mesa-MIT.txt"
cp "$work/windows-kit/licenses/"{LLVM,zlib}.txt "$lic/"
cp "$here/title/share-readme.txt" "$app/README.txt"; sed -i "s/@VERSION@/$version/" "$app/README.txt"

# Only what is meant to be there, and nothing of the game or of whoever built it.
odd=$(cd "$app" && find . -type f | grep -vxE '\./(eboot\.bin|README\.txt|sce_sys/(param\.json|icon0\.png)|sce_module/libc\.prx|licenses/[A-Za-z0-9_.-]+)' || true)
[[ -z $odd ]] || { echo "not meant to be there: $odd" >&2; exit 1; }
(cd "$vk/runtime" && sed "s,\S*libc.prx,$app/sce_module/libc.prx," libc.prx.sha256 | sha256sum -c --quiet)
# (The project's address on GitHub is public, and is let by.)
for f in "$HOME" "$(id -un)" "$(git -C "$here" config user.email)"; do
  if grep -rahiF -- "$f" "$app" | sed -E 's,github\.com/(repos/)?ayanemran/,,g' | grep -qaiF -- "$f"; then echo "private: $f" >&2; exit 1; fi
done
if [[ -d $ship/extracted ]]; then
  rustc +1.97.0 -O --edition 2024 "$here/title/share-check.rs" -o "$work/share-check"; "$work/share-check" "$ship/extracted" "$app" "$work/title-share/eboot.elf"
fi
zip="$out/FaceShip-PS5-$version.zip"; rm -f "$zip"; find "$app" -exec touch -d @1700000000 {} +
(cd "$out" && find PPSA96402 -type f | sort | zip -9qX "$zip" -@); unzip -tq "$zip"; ls -l "$zip"; sha256sum "$zip"
