#!/usr/bin/env bash
# Starts the installer: puts what the build needs on this PC, then opens the installer's page.
# On Windows, open "Install FaceShip.bat", which runs this in Ubuntu.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)

# On a Windows drive the build would be slow, and some of its links cannot be made there.
if [[ $here == /mnt/* ]]; then
  there="$HOME/faceship-ps5-builder"; mkdir -p "$there"
  tar -C "$here" --exclude=./work --exclude=./.git -cf - . | tar -C "$there" -xmf -
  echo "The builder is in $there"; exec bash "$there/install.sh" "$@"
fi

need=(git curl unzip rsync python3 python3-mako python3-yaml clang-18 lld-18 llvm-18 llvm-18-dev build-essential
  ninja-build meson pkg-config bison flex glslang-tools spirv-tools zlib1g-dev
  libexpat1-dev clang lld llvm cmake python3-pyelftools)
missing=()
for p in "${need[@]}"; do
  [[ $(dpkg-query -W -f '${Status}' "$p" 2>/dev/null) == "install ok installed" ]] || missing+=("$p")
done
if ((${#missing[@]})); then
  echo "Ubuntu needs these packages for the build: ${missing[*]}"
  echo "It asks for your Ubuntu password to install them (nothing shows while you type)."
  sudo apt-get update -q; sudo apt-get install -y "${missing[@]}"
fi
export PATH="$HOME/.cargo/bin:$PATH"
if ! command -v rustup >/dev/null; then
  echo "Installing Rust, the language FaceShip is written in (from rustup.rs)..."
  curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none --no-modify-path
fi
exec python3 "$here/installer.py" "$@"
