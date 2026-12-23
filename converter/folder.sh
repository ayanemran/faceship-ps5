#!/usr/bin/env bash
# Makes work/Faceship/game-converted: FaceShip's game folder, but with the converter in place of the
# generated code. Everything else in it is the usual one's, by links.
set -euo pipefail
kit=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd); game="$kit/work/Faceship/game"; new="$game-converted"
mkdir -p "$new/code/table"
for f in app android .cargo commit.rs regions sb4.cfg stand-in; do ln -sfn "../game/$f" "$new/$f"; done
cp "$game/Cargo.toml" "$new/"; [[ -e $new/Cargo.lock ]] || cp "$game/Cargo.lock" "$new/"
# The title's own updates (converter/update) are only in this version.
rm -rf "$new/ps5"; mkdir "$new/ps5"
sed "s|^updates = .*|updates = [\"dep:update\"]\ndefault = [\"updates\"]|; s|^\[dependencies\]|&\nupdate = { path = \"$kit/converter/update\", optional = true }|" "$game/ps5/Cargo.toml" > "$new/ps5/Cargo.toml"
sed "s|KIT|$kit|" "$kit/converter/code/Cargo.toml.in" > "$new/code/table/Cargo.toml"
ln -sfn "$kit/converter/code/src" "$new/code/table/src"; ln -sfn "$kit/converter/code/build.rs" "$new/code/table/build.rs"
