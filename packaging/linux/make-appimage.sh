#!/usr/bin/env bash
# Package a built client as an AppImage: one file that runs on most x86_64
# desktops without installing anything. The deb stays the package the updater
# picks (ClientRelease::assetFor takes the .deb on Linux); this is for
# machines that are not Debian or Ubuntu.
#
#   packaging/linux/make-appimage.sh <version> <binary> [out-dir]
#
# Writes <out-dir>/casparcg-client-v<version>-linux-x86_64.AppImage. Needs
# appimagetool on PATH, or APPIMAGETOOL pointing at it. THIRD_PARTY_NOTICES as
# for make-deb.sh. APPIMAGE_RUNTIME names the AppImage runtime file, else the
# pinned one is downloaded. FFMPEG_DIR (packaging/ffmpeg/build.sh's output)
# puts ffmpeg and ffprobe in usr/bin beside the client, which looks for them there.
set -euo pipefail
# Directories the script creates go into the package as they are: never
# group- or world-writable, whatever umask the caller (a container) has.
umask 022

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
# shellcheck source=../version.sh
. "$HERE/../version.sh"
# shellcheck source=../notices/resolve.sh
. "$HERE/../notices/resolve.sh"

parse_version "${1:?usage: make-appimage.sh <version> <binary> [out-dir]}"
BINARY="${2:?binary missing}"
OUT="${3:-$ROOT/target/package}"
TOOL="${APPIMAGETOOL:-appimagetool}"
[ -f "$BINARY" ] || { echo "no binary at $BINARY" >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
APPDIR="$WORK/CasparCG_Client.AppDir"
resolve_notices "$WORK"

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
install -D -m 644 "$ROOT/LICENSE" "$APPDIR/usr/share/doc/casparcg-client/LICENSE"
install -D -m 644 "$NOTICES" "$APPDIR/usr/share/doc/casparcg-client/THIRD-PARTY-NOTICES.txt"
# The deb's desktop file names absolute paths; inside an AppImage both are
# looked up by name instead.
sed -e 's|^Exec=.*|Exec=casparcg-client|' -e 's|^Icon=.*|Icon=casparcg-client|' \
    -e '$a Categories=AudioVideo;Video;' \
    "$HERE/casparcg-client.desktop" > "$APPDIR/casparcg-client.desktop"
# The newest glibc symbol version the binary uses: the oldest glibc it runs
# on. AppRun checks it first, so a machine that is too old gets a sentence
# instead of the loader's "version `GLIBC_2.35' not found".
GLIBC_NEEDED="$(objdump -T "$APPDIR/usr/bin/casparcg-client" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)"
[ -n "$GLIBC_NEEDED" ] || { echo "could not read the binary's glibc version" >&2; exit 1; }
sed "s/@GLIBC_NEEDED@/$GLIBC_NEEDED/" > "$APPDIR/AppRun" <<'APPRUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
NEED=@GLIBC_NEEDED@
HAVE="$(getconf GNU_LIBC_VERSION 2>/dev/null | cut -d' ' -f2)"
if [ -n "$HAVE" ] && [ "$(printf '%s\n%s\n' "$NEED" "$HAVE" | sort -V | head -n1)" != "$NEED" ]; then
  echo "CasparCG Client needs glibc $NEED or newer, and this system has $HAVE." >&2
  echo "Ubuntu 22.04, Debian 12, Fedora 36 or newer will run it." >&2
  exit 1
fi
exec "$HERE/usr/bin/casparcg-client" "$@"
APPRUN
chmod 755 "$APPDIR/AppRun"

# The same bytes on every run (docs/reproducible-builds.md). The runtime (the
# ELF stub in front of the image) is a fixed release, checked, not the
# "continuous" one appimagetool fetches by default, which changes under us.
# Every file's time is the commit's: mksquashfs -all-time, because
# appimagetool rewrites the desktop file (X-AppImage-Version) after anything
# here could touch it. appimagetool sets the image's own time itself and has
# mksquashfs refuse SOURCE_DATE_EPOCH beside that, so it runs without it.
RUNTIME_URL="https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64"
RUNTIME_SHA256="2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"
RUNTIME="${APPIMAGE_RUNTIME:-}"
if [ -z "$RUNTIME" ]; then
    RUNTIME="$WORK/runtime-x86_64"
    curl -sSfL -o "$RUNTIME" "$RUNTIME_URL"
fi
echo "$RUNTIME_SHA256  $RUNTIME" | sha256sum -c - >/dev/null \
    || { echo "$RUNTIME is not the pinned AppImage runtime ($RUNTIME_URL)" >&2; exit 1; }
EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct)}"
find "$APPDIR" -exec touch -h -d "@$EPOCH" {} +

mkdir -p "$OUT"
IMAGE="$OUT/casparcg-client-v$VERSION-linux-x86_64.AppImage"
rm -f "$IMAGE"
# CI runners and containers have no FUSE, so the tool (itself an AppImage)
# unpacks itself instead of mounting.
env -u SOURCE_DATE_EPOCH APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 VERSION="$VERSION" \
    "$TOOL" --no-appstream --runtime-file "$RUNTIME" \
    --mksquashfs-opt -all-time --mksquashfs-opt "$EPOCH" "$APPDIR" "$IMAGE"
chmod 755 "$IMAGE"
echo "$IMAGE"
