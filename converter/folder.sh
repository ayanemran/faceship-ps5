#!/usr/bin/env bash
# Makes work/Faceship/game-converted: FaceShip's game folder, but with the converter in place of the
# generated code. Everything else in it is the usual one's, by links.
set -euo pipefail
kit=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd); game="$kit/work/Faceship/game"; new="$game-converted"
mkdir -p "$new/code/table"
for f in app android .cargo commit.rs regions sb4.cfg stand-in; do ln -sfn "../game/$f" "$new/$f"; done
cp "$game/Cargo.toml" "$new/"
# The crates' versions: FaceShip's own, and for the title's updates the ones they were tested with.
python3 - "$game/Cargo.lock" "$kit/converter/update/Cargo.lock" "$new/Cargo.lock" <<'PY'
import re, sys
ours, more = (open(p).read().split("\n[[package]]\n") for p in sys.argv[1:3])
name = lambda b: re.match(r'name = "([^"]+)"\nversion = "([^"]+)"', b).groups()
have = {name(b) for b in ours[1:]}
blocks = ours[1:] + [b for b in more[1:] if name(b) not in have and "source = " in b]
blocks = sorted((b.strip("\n") + "\n" for b in blocks), key=name)
open(sys.argv[3], "w").write("\n[[package]]\n".join([ours[0]] + blocks))
PY
# The title's own updates (converter/update) are only in this version.
rm -rf "$new/ps5"; mkdir "$new/ps5"
sed "s|^updates = .*|updates = [\"dep:update\"]\ndefault = [\"updates\"]|; s|^\[dependencies\]|&\nupdate = { path = \"$kit/converter/update\", optional = true }|" "$game/ps5/Cargo.toml" > "$new/ps5/Cargo.toml"
sed "s|KIT|$kit|" "$kit/converter/code/Cargo.toml.in" > "$new/code/table/Cargo.toml"
ln -sfn "$kit/converter/code/src" "$new/code/table/src"; ln -sfn "$kit/converter/code/build.rs" "$new/code/table/build.rs"
