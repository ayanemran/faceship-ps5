# Sourced by make-kit.sh and make-exe.sh: the compiler for Windows programs, fetched once to work/.
MINGW=llvm-mingw-20260616-ucrt-ubuntu-22.04-x86_64
MINGW_SHA256=534b92e067b22a6b4441f48ae9240a3341b17825d04d577eab0cf85c44b4deda
if [[ ! -d $work/$MINGW ]]; then
  curl -fsSL --retry 3 -o "$work/mingw.tar.xz" "https://github.com/mstorsjo/llvm-mingw/releases/download/20260616/$MINGW.tar.xz"
  echo "$MINGW_SHA256  $work/mingw.tar.xz" | sha256sum --check --strict --quiet
  tar -C "$work" -xJf "$work/mingw.tar.xz"; rm "$work/mingw.tar.xz"
fi
