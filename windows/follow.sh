#!/usr/bin/env bash
# follow.sh [rehearse | <a release of FaceShip>] : moves this kit's changes to FaceShip's newest release, if there is a newer one. Changes
# setup.sh, CREDITS.md, the patch and VERSION, leaves work/Faceship ready to build, and writes work/notes.md.
# Prints "new=<version>" and "from=<what to run this with to get the same again>" when there is something to build. "rehearse" goes on with the FaceShip there is.
# Used by .github/workflows/follow.yml; ends with an error, naming the files, if the changes do not fit.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd); work="$here/work"; ship="$work/Faceship"; from=tangerineturtle1/Faceship
patch="$here/patches/faceship-0001-ps5.patch"; now=$(sed -n 's/^FACESHIP_COMMIT=//p' "$here/setup.sh")
[[ ! -e $ship ]] || { echo "$ship is there already: this is for a fresh copy of the kit" >&2; exit 2; }
mkdir -p "$work"; git clone -q "https://github.com/$from" "$ship"
case ${1:-} in ""|rehearse) tag=$(curl -fsSL --retry 3 ${GITHUB_TOKEN:+-H "Authorization: Bearer $GITHUB_TOKEN"} "https://api.github.com/repos/$from/releases/latest" | python3 -c 'import json,sys; print(json.load(sys.stdin)["tag_name"])') ;; *) tag=$1 ;; esac
[[ $tag =~ ^[A-Za-z0-9._-]+$ ]] || { echo "an odd name for a release: $tag" >&2; exit 1; }
to=$(git -C "$ship" rev-parse "refs/tags/$tag^{commit}")
if git -C "$ship" merge-base --is-ancestor "$to" "$now"; then
  echo "FaceShip $tag is in this version already." >&2
  [[ ${1:-} == rehearse ]] || exit 0
  to=$now
fi
g() { git -C "$ship" -c user.name=kit -c user.email=kit@localhost "$@"; }
g checkout -q -b ps5 "$now"; g apply --index "$patch"; g commit -qm "PS5"; mine=$(g rev-parse HEAD)
g reset -q --hard "$to"
if ! g cherry-pick "$mine" >&2; then
  echo "The PS5 changes do not fit FaceShip $tag. In conflict:" >&2; g diff --name-only --diff-filter=U >&2; exit 1
fi
g diff "$to" HEAD --binary -- . ':!game/Cargo.lock' > "$patch"; g reset -q "$to"
sed -i "s/^FACESHIP_COMMIT=.*/FACESHIP_COMMIT=$to/" "$here/setup.sh"
sed -i "s/$now/$to/" "$here/CREDITS.md"
IFS=. read -r a b c < "$here/VERSION"; new="$a.$b.$((c + 1))"; echo "$new" > "$here/VERSION"
cat > "$work/notes.md" <<END
FaceShip for PS5, now with [FaceShip $tag](https://github.com/$from/releases/tag/$tag).

If you have version 1.1.0 or later, open your installer and choose **Update**, then **Build**. Otherwise download \`FaceShip-PS5-Installer.exe\` (Windows) or \`FaceShip-PS5-Installer.AppImage\` (Linux) below. Your saves are kept.

The version that needs no PC, \`FaceShip-PS5-$new.zip\`, offers this update by itself when you open it on the PS5.

This version was made automatically. It compiles, links and passes FaceShip's drawing tests, but **nobody has tried it on a PS5 yet**. If something is wrong, please open an issue; the versions before it are on the Releases page.
END
printf 'new=%s\nfrom=%s\n' "$new" "$([[ ${1:-} == rehearse ]] && echo rehearse || echo "$tag")"
