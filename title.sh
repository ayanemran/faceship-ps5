#!/usr/bin/env bash
# title.sh test : the small test title, to work/dist/PPSA96401
# title.sh game : FaceShip itself, to work/dist/PPSA96402. Without the game's recompiled code in
#                 work/Faceship/game/code it is a test of FaceShip's picture, sound and controllers.
# title.sh converted : FaceShip with the converter (converter/) in place of the recompiled code, to
#                 work/dist/PPSA96405: it unpacks the player's disc image and makes the game's code itself.
#                 All it keeps is apart from the usual title's, in /data/faceship-test.
# title.sh share : the same as "converted", but fit to be given to others, to work/share/PPSA96402: with
#                 the usual title's folder, an icon of its own, and no path or picture of whoever built it.
# title.sh code : a small test of whether a title may run code it made itself, to work/dist/PPSA96403
# title.sh update : a small test of whether a title can reach GitHub and replace itself, to work/dist/PPSA96406
# title.sh vr : a small test of the PSVR2 headset, to work/dist/PPSA96407. PS5XR, from Ghost-VR, is its OpenXR.
# title.sh vrgame : FaceShip in the PSVR2, to work/dist/PPSA96408, with the usual title's folder. The same Rust
#                 code as "game": title/headset.c tells it that there is a headset, and PS5XR is linked in.
# title.sh both : one FaceShip for the TV and the PSVR2, as VR mode in its settings says, to work/dist/PPSA96409.
# All after ./driver.sh setup and release.
# The link follows PS5_Vulkan's build-radv-title.sh; the import check is PS5_MarioGalaxy's idea.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd); work="$here/work"; vk="$work/PS5_Vulkan"
sdk="$vk/.deps/native/ps5-payload-sdk"; native="$vk/tooling/native"; tool="$vk/build/host/ps5-native-tool"
archive="$vk/.deps/native/radv-release/lib/libvulkan_radeon.ps5.a"
kind=${1:-test}
case $kind in test) id=PPSA96401 ;; game) id=PPSA96402 ;; code) id=PPSA96403 ;; converted) id=PPSA96405 ;; share) id=PPSA96402 ;; update) id=PPSA96406 ;; vr) id=PPSA96407 ;; vrgame) id=PPSA96408 ;; both) id=PPSA96409 ;; *) echo "usage: title.sh test|game|code|converted|share|update|vr|vrgame|both" >&2; exit 2 ;; esac
out="$work/title-$kind"; folder=game
headset=; case $kind in vr) headset=1 ;; vrgame) headset=1 kind=game ;; both) headset=2 kind=game ;; esac
[[ $kind != converted ]] || { kind=game folder=game-converted; "$here/converter/folder.sh"; export FACESHIP_HOME=/data/faceship-test; }
share=; [[ $kind != share ]] || { share=1 kind=game folder=game-converted; "$here/converter/folder.sh"; unset FACESHIP_HOME; export FACESHIP_PS5_VERSION=${FACESHIP_PS5_VERSION:-$(cat "$here/VERSION")}; }
mkdir -p "$out"
for f in "$archive" "$tool" "$vk/runtime/libc.prx"; do [[ -e $f ]] || { echo "missing $f: run ./driver.sh" >&2; exit 2; }; done

export RUSTUP_TOOLCHAIN=${FACESHIP_TOOLCHAIN:-1.97.0} RUSTC_BOOTSTRAP=1 RUST_LIBC_UNSTABLE_FREEBSD_VERSION=11
export CARGO_TARGET_DIR="$work/target" PS5_PAYLOAD_SDK="$sdk"
export RUSTFLAGS="-C target-cpu=znver2 -C relocation-model=pic -Z tls-model=emulated"
opts=(--release --ignore-rust-version -Z build-std=std,panic_unwind --target x86_64-unknown-freebsd)
# The C libraries among the crates (bzip2, lzma, ring): with the SDK's compiler and headers. Left
# alone, cargo takes the PC's own, which makes Linux code.
printf '#!/bin/sh\nfor a do shift; case $a in --target=*) ;; *) set -- "$@" "$a" ;; esac; done\nexec sh "%s" "$@"\n' "$vk/tooling/prospero-clang18" > "$work/ps5-cc"
chmod +x "$work/ps5-cc"
export CC_x86_64_unknown_freebsd="$work/ps5-cc" AR_x86_64_unknown_freebsd="$sdk/bin/llvm-ar"
if [[ $kind != game ]]; then
  about="$here/title"; [[ $kind == test ]] || opts+=(--features "$kind")
  (cd "$here/title" && cargo build "${opts[@]}")
  rust="$CARGO_TARGET_DIR/x86_64-unknown-freebsd/release/libtitle.a"
else
  about="$here/faceship-title"; game="$work/Faceship/$folder"; export CARGO_TARGET_DIR="$work/target-ps5${share:+-share}"
  [[ -z $share ]] || RUSTFLAGS+=" --remap-path-prefix=$here=/faceship-ps5 --remap-path-prefix=$HOME=/build"
  RUSTFLAGS+=" --cfg ps5 --check-cfg=cfg(ps5)"
  [[ -d $game/code/table ]] || { mkdir -p "$game/code"; cp -r "$game/stand-in" "$game/code/table"; }
  (cd "$game" && cargo build "${opts[@]}" -p sb4-game-ps5)
  # Rust's threads get their stacks from title/stacks.c; what it prints goes to title/output.c.
  "$sdk/bin/llvm-objcopy" --redefine-sym pthread_create=title_pthread_create \
    --redefine-sym write=title_write --redefine-sym writev=title_writev \
    "$CARGO_TARGET_DIR/x86_64-unknown-freebsd/release/libfaceship.a" "$out/rust.a"
  rust="$out/rust.a"
fi

cc() { sh "$vk/tooling/prospero-clang18" "$@"; }
cc -std=c++20 -O2 -fno-exceptions -fno-rtti -c "$native/app_crt.cpp" -o "$out/app_crt.o"
cc -O2 -c "$here/shim.c" -o "$out/shim.o"
cc -O2 -c "$here/title/libc.c" -o "$out/libc.o"
objects=("$out/app_crt.o" "$out/shim.o" "$out/libc.o")
[[ $kind != code ]] || { cc -O2 -c "$here/title/code.c" -o "$out/code.o"; objects+=("$out/code.o"); }
if [[ -n $headset ]]; then
  xr="$work/ghost-vr"; mkdir -p "$out/xr"
  if [[ ! -d $xr/.git ]]; then
    git clone -q --filter=blob:none --no-checkout https://github.com/theghostonline1/Ghost-VR "$xr"
    git -C "$xr" sparse-checkout set core pc/ps5xr
  fi
  git -C "$xr" checkout -q ac43ba25a98b247ce6227ee48f4a09af54a3dbd6
  xr_flags=(-std=gnu11 -O2 -fPIC -ffunction-sections -fdata-sections -w -I"$xr/pc/ps5xr/runtime/src" -I"$xr/core"
    -I"$xr/pc/ps5xr/third_party/openxr/include" -I"$work/PS5_Mesa/include")
  for f in "$xr"/pc/ps5xr/runtime/src/*.c "$xr"/core/*.c; do
    o="$out/xr/$(basename "$f" .c).o"; objects+=("$o"); cc "${xr_flags[@]}" -c "$f" -o "$o"
  done
fi
if [[ $kind == game ]]; then
  for f in stacks exit output; do cc -O2 -c "$here/title/$f.c" -o "$out/$f.o"; objects+=("$out/$f.o"); done
  if [[ -n $headset ]]; then cc "${xr_flags[@]}" -DHEADSET=$headset -c "$here/title/headset.c" -o "$out/headset.o"
  else cc -O2 -c "$here/title/headset.c" -o "$out/headset.o"; fi
  objects+=("$out/headset.o")
  # FaceShip names some of the game's functions. The stand-in has none: each is a trap here.
  "$sdk/bin/llvm-nm" "$rust" 2>/dev/null | awk '$NF ~ /^(orig_)?fn_[0-9a-f]+$/ { if ($(NF-1) == "U") u[$NF]; else d[$NF] }
    END { print ".text"; for (n in u) if (!(n in d)) print ".globl " n "\n" n ": ud2" }' > "$out/no-game.s"
  echo "game functions named but not there: $(grep -c ud2 "$out/no-game.s" || true)"
  cc -c "$out/no-game.s" -o "$out/no-game.o"; objects+=("$out/no-game.o")
fi
stub() {  # names the graphics modules' functions, which the console supplies
  cc -std=c11 -O2 -fPIC -c "$vk/vendor/ps5/sdk/stubs/$2" -o "$out/$1.o"
  "$sdk/bin/prospero-lld" --shared -soname "$1.prx" -o "$out/$1.so" "$out/$1.o"
}
stub libSceAgc agc_canary_link_stub.c; stub libSceAgcDriver agc_driver_canary_link_stub.c

# shellcheck source=/dev/null
source "$vk/tools/radv-link.sh"
radv_link_recipe "$vk" "$sdk" "$archive"
# std asks for the FreeBSD 11 forms by version (see shim.c).
for n in stat fstat readdir; do radv_link_flags+=("--defsym=$n@FBSD_1.0=rs_$n"); done
radv_link_flags+=("--defsym=lstat@FBSD_1.0=title_lstat")
# The answers in title/libc.c, kept local: a title may export nothing.
names=$(grep -oE '\b(NO|YES)\([a-z0-9_]+\)' "$here/title/libc.c" | sed 's/.*(\(.*\))/\1/' | grep -vx name)
also=; [[ $kind != game ]] || also=_exit
{ echo '{ local:'; printf '  %s;\n' $names pthread_setname_np $also; echo '};'; } > "$out/local.map"
for n in $names; do radv_link_flags+=("--defsym=$n=title_$n"); done
radv_link_flags+=(--version-script "$out/local.map")
[[ $kind != game ]] || radv_link_flags+=(--defsym=_exit=title_exit --wrap=exit --defsym=__wrap_exit=title_exit)
link=("${radv_linker_script[@]}" --eh-frame-hdr "${radv_link_flags[@]}"
  --version-script "$native/app-symbols.map" --exclude-libs=ALL -e _start -o "$out/pie.elf"
  "${objects[@]}" "$rust" "$out/libSceAgc.so" "$out/libSceAgcDriver.so"
  --error-limit=60 "${radv_link_inputs[@]}" --as-needed "$sdk"/target/lib/*.so)
printf '%s\n' "${link[@]}" > "$out/link.args"  # for windows/make-kit.sh
"$sdk/bin/prospero-lld" "${link[@]}"

# Three libraries link here but give a title nothing, so a call into them would jump to address 0.
missing=$(comm -23 \
  <("$sdk/bin/llvm-nm" -D --undefined-only "$out/pie.elf" | awk '{ sub(/@.*/, "", $NF); print $NF }' | sort -u) \
  <(for so in "$sdk"/target/lib/*.so "$out"/libSce*.so; do
      case ${so##*/} in libkernel_sys.so|libScePosixForWebKit.so|libSceRandom.so) continue ;; esac
      "$sdk/bin/llvm-nm" -D --defined-only "$so" 2>/dev/null | awk '{ sub(/@.*/, "", $NF); print $NF }'; done | sort -u))
[[ -z $missing ]] || { echo "the console gives a title none of these:" $missing >&2; exit 1; }

"$tool" link --in "$out/pie.elf" --out "$out/eboot.elf" --stub-dir "$sdk/target/lib" --stub "$out/libSceAgc.so" \
  --stub "$out/libSceAgcDriver.so" --module-sdk 0x02000009 --companion-sdk 0x08050001 --file-name eboot.elf
app="$work/dist/$id"; [[ -z $share ]] || app="$work/share/$id"; rm -rf "$app"; mkdir -p "$app/sce_sys" "$app/sce_module"
"$tool" self --sign --in "$out/eboot.elf" --out "$app/eboot.bin" --magic 0x1D3D154F
"$tool" self --inspect --file "$app/eboot.bin"
cp "$about/sce_sys/param.json" "$app/sce_sys/"; [[ $kind != code ]] || cp "$here/title/param-code.json" "$app/sce_sys/param.json"
if [[ $kind == update ]]; then
  sed 's/96403/96406/g; s/"titleName": "FaceShip Code Test"/"titleName": "FaceShip Update Test"/' "$here/title/param-code.json" > "$app/sce_sys/param.json"
  python3 -c 'import sys; b = open(sys.argv[1], "rb").read(); assert b.count(b"faceship-update-mark--A") == 1; open(sys.argv[2], "wb").write(b.replace(b"faceship-update-mark--A", b"faceship-update-mark--B"))' "$out/eboot.elf" "$out/new.elf"
  "$tool" self --sign --in "$out/new.elf" --out "$app/eboot.new" --magic 0x1D3D154F
fi
if [[ -n $headset ]]; then
  cp "$here/title/param-vr.json" "$app/sce_sys/param.json"
  # No debug server: PS5XR's listens to the whole network.
  printf 'debug_port = 0\nrefresh = 90\n' > "$app/ps5xr.ini"
  # Pictures of 2380x2428 an eye, not 3400x3468: two of those took the card 27 ms, and there are 16.7.
  [[ $kind == vr ]] || printf 'debug_port = 0\nrefresh = 120\nlock = 60\nrender_scale = 0.7\n' > "$app/ps5xr.ini"
  [[ $kind == vr ]] || sed -i 's/96407/96408/g; s/"titleName": "FaceShip VR Test"/"titleName": "FaceShip VR"/' "$app/sce_sys/param.json"
  # For the TV too: attribute3 without 0x800, "for the headset only".
  [[ $headset != 2 ]] || sed -i 's/96408/96409/g; s/"titleName": "FaceShip VR"/"titleName": "FaceShip TV and VR"/; s/"attribute3": 67636288/"attribute3": 67634240/' "$app/sce_sys/param.json"
fi
[[ $id != PPSA96405 ]] || sed -i 's/96402/96405/g; s/"titleName": "FaceShip"/"titleName": "FaceShip Converter Test"/' "$app/sce_sys/param.json"
 python3 "$here/title/icon.py" "$app/sce_sys/icon0.png"
(cd "$vk/runtime" && sha256sum --check --strict --quiet libc.prx.sha256); cp "$vk/runtime/libc.prx" "$app/sce_module/"
[[ -z $share ]] || python3 "$here/title/icon-share.py" "$app/sce_sys/icon0.png"
if [[ $kind == game && -z $share ]]; then
  game=${FACESHIP_GAME:-$work/Faceship/extracted}
  "$here/title/art.sh" "$app" "$game" "${FACESHIP_HD:-$(dirname "$game")/hd/pack}"
fi
echo "built $app"
