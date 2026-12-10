#!/usr/bin/env bash
# Package a built client as an AppImage: one file that runs on most x86_64
# desktops without installing anything. The deb stays the package the updater
# picks (ClientRelease::assetFor takes the .deb on Linux); this is for
# machines that are not Debian or Ubuntu.
#
#   packaging/linux/make-appimage.sh <version> <binary> [out-dir]
#
# Writes <out-dir>/casparcg-client-v<version>-linux-x86_64.AppImage. Needs
# appimagetool on PATH, or APPIMAGETOOL pointing at it. FFMPEG_DIR
# (packaging/ffmpeg/fetch.sh's output) puts ffmpeg and ffprobe in usr/bin
# beside the client, which looks for them there.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
# shellcheck source=../version.sh
. "$HERE/../version.sh"

parse_version "${1:?usage: make-appimage.sh <version> <binary> [out-dir]}"
BINARY="${2:?binary missing}"
OUT="${3:-$ROOT/target/package}"
TOOL="${APPIMAGETOOL:-appimagetool}"
[ -f "$BINARY" ] || { echo "no binary at $BINARY" >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
APPDIR="$WORK/CasparCG_Client.AppDir"

install -D -m 755 "$BINARY" "$APPDIR/usr/bin/casparcg-client"
strip --strip-unneeded "$APPDIR/usr/bin/casparcg-client"
install -D -m 644 "$HERE/CasparCG.png" "$APPDIR/usr/share/icons/hicolor/200x200/apps/casparcg-client.png"
if [ -n "${FFMPEG_DIR:-}" ]; then
    for tool in ffmpeg ffprobe; do
        [ -f "$FFMPEG_DIR/$tool" ] || { echo "no $tool in $FFMPEG_DIR" >&2; exit 1; }
        install -D -m 755 "$FFMPEG_DIR/$tool" "$APPDIR/usr/bin/$tool"
    done
    install -D -m 644 "$FFMPEG_DIR/FFMPEG-NOTICE.txt" "$APPDIR/usr/share/doc/casparcg-client/FFMPEG-NOTICE.txt"
    install -D -m 644 "$FFMPEG_DIR/FFMPEG-LICENSE.txt" "$APPDIR/usr/share/doc/casparcg-client/FFMPEG-LICENSE.txt"
else
    echo "note: FFMPEG_DIR not set, so no FFmpeg in the AppImage: previews need ffmpeg on the PATH"
fi
cp "$HERE/CasparCG.png" "$APPDIR/casparcg-client.png"
ln -s casparcg-client.png "$APPDIR/.DirIcon"
# The deb's desktop file names absolute paths; inside an AppImage both are
# looked up by name instead.
sed -e 's|^Exec=.*|Exec=casparcg-client|' -e 's|^Icon=.*|Icon=casparcg-client|' \
    -e '$a Categories=AudioVideo;Video;' \
    "$HERE/casparcg-client.desktop" > "$APPDIR/casparcg-client.desktop"
cat > "$APPDIR/AppRun" <<'APPRUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/casparcg-client" "$@"
APPRUN
chmod 755 "$APPDIR/AppRun"

mkdir -p "$OUT"
IMAGE="$OUT/casparcg-client-v$VERSION-linux-x86_64.AppImage"
rm -f "$IMAGE"
# CI runners and containers have no FUSE, so the tool (itself an AppImage)
# unpacks itself instead of mounting.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 VERSION="$VERSION" "$TOOL" --no-appstream "$APPDIR" "$IMAGE"
chmod 755 "$IMAGE"
echo "$IMAGE"
