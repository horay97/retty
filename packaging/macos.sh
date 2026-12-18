#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
OUT="$TARGET_DIR/package"
STAGE="$OUT/stage"
TARGET=aarch64-apple-darwin
VERSION="$(cargo pkgid --manifest-path "$ROOT/Cargo.toml" -p retty-app | sed 's/.*[#@]//')"
NAME="retty-$VERSION-macos-aarch64"

cargo build --manifest-path "$ROOT/Cargo.toml" --release --locked --target "$TARGET" -p retty-app
BINARY="$TARGET_DIR/$TARGET/release/retty"
MINIMUM="$(otool -l "$BINARY" | awk '/cmd LC_BUILD_VERSION$/ {b=1} b && $1 == "minos" {print $2; exit}')"
for library in $(otool -L "$BINARY" | awk 'NR > 1 {print $1}'); do
    case "$library" in
        /System/*|/usr/lib/*) ;;
        *) echo "retty links a library outside the system: $library" >&2; exit 1 ;;
    esac
done

rm -rf "$STAGE" "$OUT/$NAME".*
APP="$STAGE/retty.app/Contents"
mkdir -p "$APP/MacOS" "$APP/Resources" "$STAGE/$NAME/bin" "$STAGE/$NAME/share/retty"
cp "$BINARY" "$APP/MacOS/retty"
strip -x "$APP/MacOS/retty"
cp -R "$ROOT/assets/fonts" "$ROOT/assets/shell-integration" "$APP/Resources/"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@MINIMUM@/$MINIMUM/g" "$ROOT/packaging/macos/Info.plist" > "$APP/Info.plist"
xcrun actool "$ROOT/assets/icons/retty.icon" --compile "$APP/Resources" \
    --platform macosx --target-device mac --minimum-deployment-target "$MINIMUM" \
    --app-icon retty --output-partial-info-plist "$STAGE/icon.plist" >/dev/null
codesign --force --sign - "$STAGE/retty.app"

cp "$APP/MacOS/retty" "$STAGE/$NAME/bin/"
cp -R "$ROOT/assets/fonts" "$ROOT/assets/shell-integration" "$STAGE/$NAME/share/retty/"
codesign --force --sign - "$STAGE/$NAME/bin/retty"
tar -C "$STAGE" -czf "$OUT/$NAME.tar.gz" "$NAME"

VOLUME=retty
DISK="$STAGE/disk"
mkdir -p "$DISK/.background"
ditto "$STAGE/retty.app" "$DISK/retty.app"
ln -s /Applications "$DISK/Applications"
tiffutil -cathidpicheck "$ROOT/packaging/macos/background.png" "$ROOT/packaging/macos/background@2x.png" \
    -out "$DISK/.background/background.tiff" >/dev/null 2>&1
hdiutil create -quiet -volname "$VOLUME" -srcfolder "$DISK" -fs HFS+ -format UDRW -ov "$STAGE/disk.dmg"
if [ -e "/Volumes/$VOLUME" ]; then
    echo "Eject /Volumes/$VOLUME first: Finder lays out the new disk image by its name." >&2
    exit 1
fi
DEVICE="$(hdiutil attach -readwrite -noverify -noautoopen "$STAGE/disk.dmg" | grep -Eo '^/dev/disk[0-9]+' | head -1)"
trap 'hdiutil detach -quiet -force "$DEVICE" 2>/dev/null || true' EXIT
for attempt in 1 2 3; do
    osascript - "$VOLUME" <<'APPLESCRIPT' && break
on run argv
    tell application "Finder"
        tell disk (item 1 of argv)
            open
            set current view of container window to icon view
            set toolbar visible of container window to false
            set statusbar visible of container window to false
            set pathbar visible of container window to false
            set the bounds of container window to {200, 120, 860, 552}
            set options to the icon view options of container window
            set arrangement of options to not arranged
            set icon size of options to 128
            set text size of options to 12
            set background picture of options to file ".background:background.tiff"
            set position of item "retty.app" of container window to {180, 185}
            set position of item "Applications" of container window to {480, 185}
            update without registering applications
            delay 1
            close
        end tell
    end tell
end run
APPLESCRIPT
    if [ "$attempt" = 3 ]; then
        echo "Finder could not lay out the disk image." >&2
        exit 1
    fi
    sleep 2
done
sync
hdiutil detach -quiet "$DEVICE"
trap - EXIT
hdiutil convert -quiet "$STAGE/disk.dmg" -format ULFO -ov -o "$OUT/$NAME.dmg"

ls -l "$OUT/$NAME".*
