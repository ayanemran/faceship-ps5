#!/usr/bin/env bash
# Builds the test title to work/dist/PPSA96401 (after ./driver.sh setup and release).
# The link follows PS5_Vulkan's build-radv-title.sh; the import check is PS5_MarioGalaxy's idea.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd); work="$here/work"; vk="$work/PS5_Vulkan"
sdk="$vk/.deps/native/ps5-payload-sdk"; native="$vk/tooling/native"; tool="$vk/build/host/ps5-native-tool"
archive="$vk/.deps/native/radv-release/lib/libvulkan_radeon.ps5.a"
out="$work/title"; mkdir -p "$out"
for f in "$archive" "$tool" "$vk/runtime/libc.prx"; do [[ -e $f ]] || { echo "missing $f: run ./driver.sh" >&2; exit 2; }; done

export RUSTUP_TOOLCHAIN=${FACESHIP_TOOLCHAIN:-1.97.0} RUSTC_BOOTSTRAP=1 RUST_LIBC_UNSTABLE_FREEBSD_VERSION=11
export CARGO_TARGET_DIR="$work/target" PS5_PAYLOAD_SDK="$sdk"
export RUSTFLAGS="-C target-cpu=znver2 -C relocation-model=pic -Z tls-model=emulated"
(cd "$here/title" && cargo build --release -Z build-std=std,panic_unwind --target x86_64-unknown-freebsd)
rust="$CARGO_TARGET_DIR/x86_64-unknown-freebsd/release/libtitle.a"

cc() { sh "$vk/tooling/prospero-clang18" "$@"; }
cc -std=c++20 -O2 -fno-exceptions -fno-rtti -c "$native/app_crt.cpp" -o "$out/app_crt.o"
cc -O2 -c "$here/shim.c" -o "$out/shim.o"
cc -O2 -c "$here/title/libc.c" -o "$out/libc.o"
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
{ echo '{ local:'; printf '  %s;\n' $names pthread_setname_np; echo '};'; } > "$out/local.map"
for n in $names; do radv_link_flags+=("--defsym=$n=title_$n"); done
radv_link_flags+=(--version-script "$out/local.map")
"$sdk/bin/prospero-lld" "${radv_linker_script[@]}" --eh-frame-hdr "${radv_link_flags[@]}" \
  --version-script "$native/app-symbols.map" --exclude-libs=ALL -e _start -o "$out/pie.elf" \
  "$out/app_crt.o" "$out/shim.o" "$out/libc.o" "$rust" "$out/libSceAgc.so" "$out/libSceAgcDriver.so" \
  "${radv_link_inputs[@]}" --as-needed "$sdk"/target/lib/*.so

# Two libraries link here but give a title nothing, so a call into them would jump to address 0.
missing=$(comm -23 \
  <("$sdk/bin/llvm-nm" -D --undefined-only "$out/pie.elf" | awk '{ sub(/@.*/, "", $NF); print $NF }' | sort -u) \
  <(for so in "$sdk"/target/lib/*.so "$out"/libSce*.so; do
      case ${so##*/} in libkernel_sys.so|libScePosixForWebKit.so) continue ;; esac
      "$sdk/bin/llvm-nm" -D --defined-only "$so" 2>/dev/null | awk '{ sub(/@.*/, "", $NF); print $NF }'; done | sort -u))
[[ -z $missing ]] || { echo "the console gives a title none of these:" $missing >&2; exit 1; }

"$tool" link --in "$out/pie.elf" --out "$out/eboot.elf" --stub-dir "$sdk/target/lib" --stub "$out/libSceAgc.so" \
  --stub "$out/libSceAgcDriver.so" --module-sdk 0x02000009 --companion-sdk 0x08050001 --file-name eboot.elf
app="$work/dist/PPSA96401"; rm -rf "$app"; mkdir -p "$app/sce_sys" "$app/sce_module"
"$tool" self --sign --in "$out/eboot.elf" --out "$app/eboot.bin" --magic 0x1D3D154F
"$tool" self --inspect --file "$app/eboot.bin"
cp "$here/title/sce_sys/param.json" "$app/sce_sys/"; python3 "$here/title/icon.py" "$app/sce_sys/icon0.png"
(cd "$vk/runtime" && sha256sum --check --strict --quiet libc.prx.sha256); cp "$vk/runtime/libc.prx" "$app/sce_module/"
echo "built $app"
