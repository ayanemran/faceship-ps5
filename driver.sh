#!/usr/bin/env bash
# Builds the PS5 graphics driver (RADV) and its small test title, from PS5_Vulkan.
# driver.sh setup   : fetch the three projects at tested versions, and the host tools
# driver.sh release : the driver without debug checks, which the game will use
# driver.sh debug   : the driver with checks, which the test title uses
# driver.sh runtime : two small pieces every title needs (the title's libc, the tool that signs it)
# driver.sh title   : the test title, to work/PS5_Vulkan/dist/PPSA99014
# driver.sh payloads: fetch the console programs a title needs, to work/payloads
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd); work="$here/work"; vk="$work/PS5_Vulkan"
VULKAN_COMMIT=7f492b4c6f67a4e8c8c67a4272cfeef22abea9cc
MESON_URL=https://files.pythonhosted.org/packages/9c/07/b48592d325cb86682829f05216e4efb2dc881762b8f1bafb48b57442307a/meson-1.9.1-py3-none-any.whl
MESON_SHA256=f824ab770c041a202f532f69e114c971918ed2daff7ea56583d80642564598d0
host="$work/host-tools"; llvm="$host/llvm-18"
export PS5_MESA_FORK="$work/PS5_Mesa" PS5_PAYLOAD_SDK_FORK="$work/PS5_PayloadSDK"

# Mesa's build runs an OpenCL compiler on the PC. Ubuntu's packages for it are unpacked into
# work/host-tools, not installed, so no password is needed.
host_tools() {
  [[ -f $host/.ready ]] && return
  rm -rf "$host"; mkdir -p "$host/debs" "$host/root" "$host/bin" "$llvm/bin"
  (cd "$host/debs" && apt-get download libclang-18-dev libclang-cpp18-dev libclc-18-dev libclc-18 \
      libllvmspirvlib-18-dev libllvmspirvlib18.1 spirv-headers python3-packaging)
  for deb in "$host"/debs/*.deb; do dpkg-deb -x "$deb" "$host/root"; done
  # One LLVM folder with the installed files and the unpacked ones. llvm-config reports the folder
  # it sits in, so a copy of it here makes Mesa use this one.
  cp -rsf /usr/lib/llvm-18/{lib,include} "$llvm/"
  cp -rsf "$host/root/usr/lib/llvm-18/"{lib,include} "$llvm/"
  # The packages' links lead to places under /usr; point them at what is really there.
  ln -sf /usr/lib/x86_64-linux-gnu/libclang-cpp.so.18* "$llvm/lib/" 2>/dev/null || true
  ln -sf /usr/lib/x86_64-linux-gnu/libclang-cpp.so.18.1 "$llvm/lib/libclang-cpp.so"
  cp "$(readlink -f /usr/lib/llvm-18/bin/llvm-config)" "$llvm/bin/llvm-config"
  find "$host/root" -name '*.pc' -exec sed -i "s#=/usr#=$host/root/usr#" {} +
  # On Ubuntu this file names /usr/lib, which works only when installed.
  sed -i 's#^libdir=.*#libdir=${prefix}/lib/x86_64-linux-gnu#' "$host/root/usr/lib/x86_64-linux-gnu/pkgconfig/LLVMSPIRVLib.pc"
  # Mesa needs Meson 1.4 or later; Ubuntu 24.04 has 1.3.
  curl -fsSL -o "$host/meson.whl" "$MESON_URL"
  echo "$MESON_SHA256  $host/meson.whl" | sha256sum --check --strict --quiet
  mkdir -p "$host/meson"; unzip -q "$host/meson.whl" -d "$host/meson"
  printf '#!/bin/sh\nPYTHONPATH="%s:$PYTHONPATH" exec /usr/bin/python3 -m mesonbuild.mesonmain "$@"\n' "$host/meson" > "$host/bin/meson"
  chmod +x "$host/bin/meson"
  touch "$host/.ready"
}
use_host_tools() {
  local r="$host/root/usr"
  export PATH="$host/bin:$llvm/bin:$PATH" PYTHONPATH="$host/meson:$r/lib/python3/dist-packages"
  export PKG_CONFIG_PATH="$r/lib/x86_64-linux-gnu/pkgconfig:$r/lib/pkgconfig:$r/share/pkgconfig"
  export LD_LIBRARY_PATH="$r/lib/x86_64-linux-gnu"
}
# The driver's source with this kit's changes, as one commit on the revision PS5_Vulkan asks for:
# its build takes a commit, not files. The same patch always makes the same commit.
MESA_COMMIT=1ba9874f478657ccf6da72ce55f0260164cc0bd0
patch_mesa() {
  local m="$PS5_MESA_FORK" t; t=$(mktemp -d)
  GIT_INDEX_FILE="$t/index" git -C "$m" read-tree "$MESA_COMMIT"
  GIT_INDEX_FILE="$t/index" git -C "$m" apply --cached "$here/patches/ps5-mesa/"*.patch
  PS5_MESA_REVISION=$(GIT_AUTHOR_NAME=kit GIT_AUTHOR_EMAIL=kit@localhost GIT_AUTHOR_DATE='2026-12-22T00:00:00Z' \
    GIT_COMMITTER_NAME=kit GIT_COMMITTER_EMAIL=kit@localhost GIT_COMMITTER_DATE='2026-12-22T00:00:00Z' \
    git -C "$m" commit-tree "$(GIT_INDEX_FILE="$t/index" git -C "$m" write-tree)" -p "$MESA_COMMIT" -m "HDR10 framebuffers")
  rm -rf "$t"; export PS5_MESA_REVISION
}
fetch() { [[ -d $work/$1 ]] || git clone -q ${2:-} "https://github.com/mihawk-99/$1" "$work/$1"; }

runtime() {
  cd "$vk"
  [[ -f runtime/libc.prx ]] || bash tools/rebuild-libc.sh
  [[ -x build/host/ps5-native-tool ]] || { mkdir -p build/host; cp build/runtime-shim/ps5-native-tool build/host/; }
}

case ${1:-} in
  setup)
    fetch PS5_Vulkan & fetch PS5_PayloadSDK & fetch PS5_Mesa --filter=blob:none & wait
    git -C "$vk" checkout -q "$VULKAN_COMMIT"
    for patch in "$here/patches/ps5-vulkan/"*.patch; do
      git -C "$vk" apply --reverse --check "$patch" 2>/dev/null || git -C "$vk" apply "$patch"
    done
    (cd "$vk" && bash tools/setup-native-dependencies.sh)
    host_tools; echo "Ready. Next: ./driver.sh release" ;;
  release|debug) use_host_tools; patch_mesa; cd "$vk"; bash tools/build-radv.sh "$1" ;;
  runtime) runtime ;;
  title)
    runtime
    RADV_ARCHIVE="$vk/.deps/native/radv/lib/libvulkan_radeon.ps5.a" bash tools/build-radv-title.sh ;;
  payloads)
    mkdir -p "$work/payloads"; cd "$work/payloads"
    while read -r name hash url; do
      curl -fsSL -o "$name" "https://github.com/$url"
      echo "$hash  $name" | sha256sum --check --strict
    done <<'LIST'
ftpsrv-ps5.elf 93a20d6279e41af4a3d7c5d19edfa7954711a30e6dee921f7a33f3e447ef2ab9 ps5-payload-dev/ftpsrv/releases/download/v0.23/ftpsrv-ps5.elf
kstuff.elf ab9a6cb4d3b1daf139d4d646e402b1cf569071acd64599c936d7a3a6164dc779 EchoStretch/kstuff-lite/releases/download/v1.11/kstuff.elf
shadowmountplus.elf 8755172ec9bef1bff5453ea75606e0caf7c41b5963f94f5a1087e7e8c6d9b1bd drakmor/ShadowMountPlus/releases/download/1.7beta12/shadowmountplus.elf
LIST
    ;;
  *) echo "usage: driver.sh setup|release|debug|runtime|title|payloads" >&2; exit 2 ;;
esac
