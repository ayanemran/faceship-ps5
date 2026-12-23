# Sourced by make-exe.sh and linux/make-app.sh: what both installers bring along, put in one archive.

# licences <target> <kit's folder>
licences() {
  local kit=$2 lic crates d
  # The licences of what is inside: the texts each project and crate brings.
  lic="$kit/licenses"; mkdir -p "$lic"; crates=$(ls -d "$HOME"/.cargo/registry/src/*/ | head -1)
  cp "$here/LICENSE" "$lic/GPL-3.0.txt"; cp "$here/CREDITS.md" "$lic/"
  cp "$crates"bzip2-sys-*/bzip2-*/LICENSE "$lic/bzip2.txt"; cp "$crates"liblzma-sys-*/xz/COPYING.0BSD "$lic/liblzma.txt"
  sed -n '1,/^[^/]/p' "$ship/crates/render/shaders/fsr.wgsl" > "$lic/FSR.txt"
  for d in "$ship" "$ship/tools/hd-pack" "$here/windows/installer"; do
    (cd "$d" && cargo metadata --format-version 1 --offline --filter-platform "$1" 2>/dev/null || cargo metadata --format-version 1 --filter-platform "$1")
  done | python3 "$here/windows/licenses.py" > "$lic/Rust-crates.txt"
}

# make_pack <kit's folder in work/> <name> : work/<name>.tar.gz, and its place and checksum for the installer's build
make_pack() {
  local pack=$2 list same
  # The source as git knows it: game/code and extracted are ignored there, so they cannot get in.
  list="$work/$pack.list"; git -C "$ship" ls-files -co --exclude-standard | grep -vE '^(android|game-converted)/' | sort > "$list"
  if grep -E '^(game/code|extracted|hd)/|\.(rvz|iso|wbfs|dol)$' "$list"; then echo "files of the game in the source" >&2; exit 1; fi
  same=(--owner=0 --group=0 --numeric-owner --mtime=@0 --sort=name --format=gnu)
  tar "${same[@]}" -C "$ship" --transform 's,^,src/,' -cf "$work/$pack.tar" -T "$list"
  tar "${same[@]}" -C "$work" --exclude=windows-kit/linux --exclude=windows-kit/share --transform "s,^$1,kit," -rf "$work/$pack.tar" "$1"
  # Nothing of whoever builds this may leave with it. (GitHub's computers are nobody's, and the Windows
  # compiler, made on one, names their folders in its own library.)
  mine() { [[ -z ${GITHUB_ACTIONS:-} ]] && grep -aqF "$@"; }
  if mine -e "$HOME/" -e "$(git -C "$here" config user.email || echo "$HOME/")" "$work/$pack.tar"; then echo "private paths or address in the pack" >&2; exit 1; fi
  gzip -9nf "$work/$pack.tar"
  export FACESHIP_PACK="$work/$pack.tar.gz"; FACESHIP_PACK_SHA256=$(sha256sum "$FACESHIP_PACK" | cut -d ' ' -f 1); export FACESHIP_PACK_SHA256
}
