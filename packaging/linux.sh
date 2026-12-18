#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
OUT="$TARGET_DIR/package"
STAGE="$OUT/stage"
VERSION="$(cargo pkgid --manifest-path "$ROOT/Cargo.toml" -p retty-app | sed 's/.*[#@]//')"
case "$(uname -m)" in
    x86_64) ARCH=x86_64 PACKAGE_ARCH=amd64 ;;
    aarch64|arm64) ARCH=aarch64 PACKAGE_ARCH=arm64 ;;
    *) echo "unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac
NAME="retty-$VERSION-linux-$ARCH"
for tool in nfpm dpkg-shlibdeps readelf; do
    command -v "$tool" >/dev/null || { echo "$tool not found in PATH." >&2; exit 1; }
done

cargo build --manifest-path "$ROOT/Cargo.toml" --release --locked -p retty-app

rm -rf "$STAGE" "$OUT/$NAME".*
PREFIX="$STAGE/$NAME"
mkdir -p "$PREFIX/bin" "$PREFIX/share/retty" "$PREFIX/share/applications" "$PREFIX/share/metainfo"
cp "$TARGET_DIR/release/retty" "$PREFIX/bin/"
strip "$PREFIX/bin/retty"
cp -R "$ROOT/assets/fonts" "$ROOT/assets/shell-integration" "$PREFIX/share/retty/"
cp "$ROOT/packaging/linux/retty.desktop" "$PREFIX/share/applications/"
sed -e "s/@VERSION@/$VERSION/" -e "s/@DATE@/$(date -u +%F)/" "$ROOT/packaging/linux/io.github.horay97.retty.metainfo.xml" > "$PREFIX/share/metainfo/io.github.horay97.retty.metainfo.xml"
for size in 32 64 128 256 512; do
    mkdir -p "$PREFIX/share/icons/hicolor/${size}x$size/apps"
    cp "$ROOT/assets/icons/${size}x$size/retty.png" "$PREFIX/share/icons/hicolor/${size}x$size/apps/retty.png"
done
tar -C "$STAGE" -czf "$OUT/$NAME.tar.gz" "$NAME"

BINARY="$PREFIX/bin/retty"
DEB_DEPENDS="$(cd "$STAGE" && mkdir -p debian && touch debian/control \
    && dpkg-shlibdeps -O -e "$BINARY" | sed -n 's/^shlibs:Depends=//p')"
RPM_DEPENDS="$(
    readelf -d "$BINARY" | awk '/NEEDED/ {gsub(/[][]/, "", $NF); print $NF "()(64bit)"}'
    readelf -V "$BINARY" | awk '
        /^Version needs section/ {needs = 1; next}
        /^Version/ {needs = 0}
        needs { for (i = 1; i < NF; i++) {
            if ($i == "File:") file = $(i + 1)
            if ($i == "Name:") print file "(" $(i + 1) ")(64bit)"
        } }'
)"
list() {
    while IFS= read -r item; do
        if [ -n "$item" ]; then printf '      - "%s"\n' "$item"; fi
    done
}

cat > "$STAGE/nfpm.yaml" <<YAML
name: retty
arch: $PACKAGE_ARCH
platform: linux
version: $VERSION
version_schema: semver
maintainer: horay97 <356155665+horay97@users.noreply.github.com>
description: A GPU-accelerated terminal emulator that mimics the look and feel of old cathode-tube screens.
homepage: https://github.com/horay97/retty
license: GPL-3.0-or-later
contents:
  - src: $PREFIX/
    dst: /usr/
    type: tree
overrides:
  deb:
    depends:
$( (tr ',' '\n' <<<"$DEB_DEPENDS" | sed 's/^ *//'; cat "$ROOT/packaging/linux/deb-depends") | list)
  rpm:
    depends:
$( (sort -u <<<"$RPM_DEPENDS"; cat "$ROOT/packaging/linux/rpm-depends") | list)
YAML

nfpm package -f "$STAGE/nfpm.yaml" -p deb -t "$OUT/$NAME.deb"
nfpm package -f "$STAGE/nfpm.yaml" -p rpm -t "$OUT/$NAME.rpm"
ls -l "$OUT/$NAME".*
