#!/usr/bin/env bash
# try.sh : whether the Linux installer and its tools start on other Linuxes (in Docker). After make-app.sh.
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd); work="$here/work"; bad=0
for image in ubuntu:22.04 debian:12 fedora:latest archlinux:latest; do
  docker pull -q "$image" >/dev/null
  docker run --rm -v "$work/linux-app:/app:ro" -v "$work/linux-kit:/kit:ro" "$image" sh -c '
    FACESHIP_PS5_HOME=/tmp/home /app/AppRun --no-window & i=0
    while [ ! -s /tmp/home/installer.url ] && [ $i -lt 50 ]; do sleep 0.2; i=$((i + 1)); done
    [ -s /tmp/home/installer.url ] || { echo "the installer did not start"; exit 1; }
    for t in sb4 ps5-art ps5-native-tool sb4-hd-pack; do
      out=$("/kit/$t" --help 2>&1) || true
      case $out in *"GLIBC"*|*"not found"*|*"cannot open shared"*) echo "$t: $out"; [ "$t" = sb4-hd-pack ] || exit 1 ;; esac
    done' && echo "$image: starts" || { echo "$image: DOES NOT START"; bad=1; }
done
exit $bad
