#!/usr/bin/env bash
# make-kit.sh : what the installers bring along, to work/windows-kit. After ./title.sh share and ./title.sh game.
# Everything here is built from open source: the graphics driver, the SDK's libraries, this kit's own
# objects and tools. Nothing comes from the disc: the player's PC builds that part (rust.a).
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd); work="$here/work"; vk="$work/PS5_Vulkan"
sdk="$vk/.deps/native/ps5-payload-sdk"; native="$vk/tooling/native"; kit="$work/windows-kit"; title="$work/title-game"

[[ $(grep -c ud2 "$title/no-game.s" || true) == 0 ]] || { echo "title.sh game was run without the game's code" >&2; exit 2; }
source "$here/windows/mingw.sh"
rm -rf "$kit"; mkdir -p "$kit/link" "$kit/lib" "$kit/title/sce_sys" "$kit/title/sce_module"

# The link, with each file it names beside it.
python3 - "$title" "$kit" "$sdk/bin/llvm-objcopy" <<'PY'
import pathlib, shutil, subprocess, sys
title, kit, objcopy = sys.argv[1:]
args = ["-m", "elf_x86_64", "-pie", "--eh-frame-hdr", "-z", "max-page-size=0x4000", "-mllvm", "-emulated-tls",
        "-z", "nodynamic-undefined-weak"]  # Rust's linker needs telling to leave absent weak names 0
names = {}
# What the player's PC renames in Rust's part first: the names title.sh does, and the versioned ones,
# which Rust's own (newer) linker does not take in --defsym.
renamed = ["pthread_create title_pthread_create", "write title_write", "writev title_writev"]
given = pathlib.Path(title, "link.args").read_text().splitlines()
for i, a in enumerate(given):
    if a == f"{title}/rust.a":
        a = "../out/rust.a"
    elif a == f"{title}/pie.elf":
        a = "../out/pie.elf"
    elif a.startswith("--defsym=") and "@" in a:
        renamed.append(a.removeprefix("--defsym=").replace("=", " "))
        continue
    elif a.startswith("/"):
        p = pathlib.Path(a)
        if p.is_dir():
            a = "."
        else:
            assert names.setdefault(p.name, p) == p, f"two files named {p.name}"
            if p.suffix in (".a", ".o"):  # without the debugging data, which is most of it
                subprocess.run([objcopy, "--strip-debug", p, f"{kit}/link/{p.name}"], check=True)
            else:
                shutil.copyfile(p, f"{kit}/link/{p.name}")
            a = p.name
    args.append(a)
pathlib.Path(kit, "link/link.rsp").write_text("\n".join(args + ["--hash-style=gnu"]) + "\n")
pathlib.Path(kit, "link/rust.syms").write_text("\n".join(renamed) + "\n")
PY
# The script includes one more, and the C++ library asks for pthread by name.
cp "$native/ps5-pie.ld" "$sdk/target/lib/libpthread.a" "$kit/link/"

# The C libraries among FaceShip's crates, so that a PC needs no C compiler.
deps="$work/target-ps5/x86_64-unknown-freebsd/release/build"
for f in libbz2.a liblzma.a; do cp "$(find "$deps" -name "$f" -printf '%T@ %p\n' | sort -n | tail -1 | cut -d ' ' -f 2)" "$kit/lib/"; done

# What the version that needs no PC takes besides (converter/from-parts.sh, share.sh); the installers leave it out.
mkdir -p "$kit/share"; ring=$(ls -t "$work"/target-ps5-share/x86_64-unknown-freebsd/release/build/ring-*/out/libring_core_*_.a | head -1)
"$sdk/bin/llvm-objcopy" --strip-debug "$ring" "$kit/share/$(basename "$ring")"
cp "$(rustc +1.97.0 --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$kit/share/Rust.html"; cp "$work/$MINGW/LICENSE.TXT" "$kit/share/LLVM.txt"

cp "$here/faceship-title/sce_sys/param.json" "$kit/title/sce_sys/"; python3 "$here/title/icon.py" "$kit/title/sce_sys/icon0.png"
cp "$vk/runtime/libc.prx" "$kit/title/sce_module/"

# PS5_Vulkan's tool that makes and signs the program, for Windows.
z=("$vk"/.deps/native/zlib/zlib-*/); bin="$work/$MINGW/bin"; o="$work/windows-tool"; mkdir -p "$o"
for f in adler32 crc32 deflate inflate inftrees inffast trees zutil compress uncompr; do
  "$bin/x86_64-w64-mingw32-clang" -O2 -c "${z[0]}$f.c" -o "$o/$f.o" & done; wait
"$bin/x86_64-w64-mingw32-clang++" -std=c++20 -O2 -static -s -I "${z[0]}" "$native/native_app_builder.cpp" \
  "$native/self_container.cpp" "$native/elf_object.cpp" "$native/sce_module_writer.cpp" "$o"/*.o -o "$kit/ps5-native-tool.exe"
# The same tool for Linux, and what linux/cc links with: a few small files of Ubuntu's C library and compiler.
mkdir -p "$kit/linux/crt" "$kit/linux/licenses" "$o/linux"
for f in adler32 crc32 deflate inflate inftrees inffast trees zutil compress uncompr; do gcc -O2 -c "${z[0]}$f.c" -o "$o/linux/$f.o" & done; wait
g++ -std=c++20 -O2 -static -s -I "${z[0]}" "$native/native_app_builder.cpp" "$native/self_container.cpp" "$native/elf_object.cpp" \
  "$native/sce_module_writer.cpp" "$o"/linux/*.o -o "$kit/linux/ps5-native-tool"
for f in Scrt1.o crti.o crtn.o libc_nonshared.a crtbeginS.o crtendS.o; do cp "$(gcc -print-file-name=$f)" "$kit/linux/crt/"; done
cp /usr/share/doc/libc6-dev/copyright "$kit/linux/licenses/glibc.txt"; cp "/usr/share/doc/libgcc-$(gcc -dumpversion)-dev/copyright" "$kit/linux/licenses/gcc-runtime.txt"

lic="$kit/licenses"; mkdir -p "$lic"
cp "$work/PS5_Mesa/docs/license.rst" "$lic/Mesa.txt"; cp "$work/PS5_Mesa/licenses/MIT" "$lic/Mesa-MIT.txt"
cp "$work/PS5_Vulkan/NOTICE.md" "$lic/PS5_Vulkan-NOTICE.md"
cp "$work"/PS5_Vulkan/.deps/native/zlib/zlib-*/LICENSE "$lic/zlib.txt"
# PS5XR (GPL-3.0), what it took from others, and their licences.
cp "$work/ghost-vr/THIRD_PARTY_NOTICES.md" "$lic/PS5XR-notices.md"
for f in MIT Apache-2.0 OFL-1.1; do cp "$work/ghost-vr/LICENSES/$f.txt" "$lic/PS5XR-$f.txt"; done
du -sh "$kit"; echo "Made $kit"
