#!/usr/bin/env bash
# imports.sh <llvm-nm> <program> <folder of the console's libraries> : every function a title asks of the
# console must be one it is given. Three libraries link but give a title nothing (as in title.sh).
set -euo pipefail
missing=$(comm -23 <("$1" -D --undefined-only "$2" | awk '{ sub(/@.*/, "", $NF); print $NF }' | sort -u) \
  <(for so in "$3"/*.so; do case ${so##*/} in libkernel_sys.so|libScePosixForWebKit.so|libSceRandom.so) continue ;; esac
      "$1" -D --defined-only "$so" 2>/dev/null | awk '{ sub(/@.*/, "", $NF); print $NF }'; done | sort -u))
[[ -z $missing ]] || { echo "the console gives a title none of these:" $missing >&2; exit 1; }
