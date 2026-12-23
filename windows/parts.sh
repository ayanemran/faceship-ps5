#!/usr/bin/env bash
# The PS5 parts of the installer (the graphics driver, the SDK's libraries, this kit's objects) stay the
# same when FaceShip changes, so the build on GitHub (.github/workflows/follow.yml) takes them ready made.
# parts.sh make <name>: packs work/windows-kit, as make-kit.sh leaves it, to work/<name>.tar.gz and notes its
#                       checksum. Then: gh release create <name> work/<name>.tar.gz --prerelease
#                       A change to the driver, title/*.c, shim.c or make-kit.sh needs new ones.
# parts.sh get        : fetches the noted ones to work/windows-kit
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd); work="$here/work"; mkdir -p "$work"; note="$here/windows/parts.txt"
case ${1:-} in
  make)
    tar --owner=0 --group=0 --numeric-owner --mtime=@0 --sort=name --format=gnu -C "$work" -cf "$work/$2.tar" \
      --exclude=sb4.exe --exclude=sb4-hd-pack.exe --exclude=ps5-art.exe --exclude=Rust-crates.txt windows-kit
    if grep -aqF -e "$HOME/" -e "$(git -C "$here" config user.email || echo "$HOME/")" "$work/$2.tar"; then echo "private paths or address in the parts" >&2; exit 1; fi
    gzip -9nf "$work/$2.tar"; echo "$2 $(sha256sum "$work/$2.tar.gz" | cut -d ' ' -f 1)" > "$note"; cat "$note" ;;
  get)
    read -r name sum < "$note"
    curl -fsSL --retry 3 -o "$work/$name.tar.gz" "https://github.com/ayanemran/faceship-ps5/releases/download/$name/$name.tar.gz"
    echo "$sum  $work/$name.tar.gz" | sha256sum --check --strict --quiet
    rm -rf "$work/windows-kit"; tar -C "$work" -xzf "$work/$name.tar.gz" ;;
  *) echo "usage: parts.sh make <name> | get" >&2; exit 2 ;;
esac
