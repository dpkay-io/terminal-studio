#!/usr/bin/env bash
# Package a Linux release build: the bare binary and the .deb, under the
# release asset names installed copies update from.
#
# Usage: scripts/package-linux.sh <binary> <version> <out-dir>
# Writes <out-dir>/terminal-studio-linux and
#        <out-dir>/terminal-studio-linux-amd64.deb
set -euo pipefail

BINARY=${1:?usage: package-linux.sh <binary> <version> <out-dir>}
VERSION=${2:?usage: package-linux.sh <binary> <version> <out-dir>}
OUT=${3:?usage: package-linux.sh <binary> <version> <out-dir>}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
ICON_SIZES=(48 128 256 512)

mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
PKG="$WORK/terminal-studio_${VERSION}_amd64"

mkdir -p "$PKG/DEBIAN"
sed "s/VERSION_PLACEHOLDER/$VERSION/" "$ROOT/packaging/linux/control" > "$PKG/DEBIAN/control"

mkdir -p "$PKG/usr/bin"
cp "$BINARY" "$PKG/usr/bin/terminal-studio"
chmod 755 "$PKG/usr/bin/terminal-studio"

mkdir -p "$PKG/usr/share/applications"
cp "$ROOT/packaging/linux/terminal-studio.desktop" "$PKG/usr/share/applications/"

for size in "${ICON_SIZES[@]}"; do
  dir="$PKG/usr/share/icons/hicolor/${size}x${size}/apps"
  mkdir -p "$dir"
  cp "$ROOT/assets/icon-${size}.png" "$dir/terminal-studio.png"
done

mkdir -p "$PKG/usr/share/doc/terminal-studio"
cp "$ROOT/packaging/linux/copyright" "$PKG/usr/share/doc/terminal-studio/"
# The bundled UI font's licence (SIL OFL 1.1), as its copyright stanza says.
cp "$ROOT/assets/fonts/Inter-LICENSE.txt" "$PKG/usr/share/doc/terminal-studio/"

# xz, not dpkg's newer zstd default: older dpkg (Debian 11) can't read zstd.
dpkg-deb -Zxz --build --root-owner-group "$PKG" "$OUT/terminal-studio-linux-amd64.deb"
install -m 755 "$BINARY" "$OUT/terminal-studio-linux"
ls -l "$OUT"
