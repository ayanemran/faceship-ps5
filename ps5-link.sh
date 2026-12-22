#!/usr/bin/env bash
# rustc's linker for the PS5: the payload SDK's clang, without the FreeBSD libraries it has no copy of.
set -euo pipefail
: "${PS5_PAYLOAD_SDK:?set PS5_PAYLOAD_SDK}"
args=()
for a in "$@"; do
  case "$a" in
    -nodefaultlibs|-lgcc_s|-lgcc|-lrt|-lutil|-lexecinfo|-lkvm|-lmemstat|-lprocstat|-ldevstat|-lm|-lc|-lpthread|-lthr|-m64|-Wl,-znoexecstack|-no-pie|-pie|-static-pie|-Wl,-Bdynamic|-Wl,-Bstatic) ;;
    --target=*|-fuse-ld=*) ;;
    *) args+=("$a");;
  esac
done
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
# std asks for the FreeBSD 11 forms by version; the console has just those, unversioned.
for n in stat fstat readdir; do args+=("-Wl,--defsym=$n@FBSD_1.0=rs_$n"); done
args+=(-Wl,--wrap=clock_nanosleep)
exec "$PS5_PAYLOAD_SDK/bin/prospero-clang" "${args[@]}" "$here/shim.o" -Wl,--error-limit=0 -lunwind -lpthread
