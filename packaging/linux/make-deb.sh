#!/usr/bin/env bash
# Package a built client as a .deb laid out like the C++ client's CPack deb,
# so installing it upgrades a C++ installation in place (same package name,
# same paths):
#
#   /usr/bin/casparcg-client
#   /usr/share/applications/casparcg-client.desktop
#   /usr/share/icons/casparcg-client/CasparCG.png
#   /usr/bin/casparcg-template-push        with PUSH_BINARY set (packaging/push/)
#   /usr/share/doc/casparcg-client/THIRD-PARTY-NOTICES.txt
#   /usr/lib/casparcg-client/ffmpeg, ffprobe     with FFMPEG_DIR (packaging/ffmpeg/build.sh's
#                                                output); not in /usr/bin, where they would
#                                                collide with the distribution's ffmpeg package.
#                                                caspar-preview looks in ../lib/casparcg-client
#
#   packaging/linux/make-deb.sh <version> <binary> [out-dir]
#
# Writes <out-dir>/casparcg-client-v<version>-linux-amd64.deb (out-dir defaults
# to target/package). DEB_MAINTAINER overrides the Maintainer field.
# THIRD_PARTY_NOTICES names the notices file (packaging/notices); without it the
# script generates one, which needs cargo-about.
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

parse_version "${1:?usage: make-deb.sh <version> <binary> [out-dir]}"
BINARY="${2:?binary missing}"
OUT="${3:-$ROOT/target/package}"
[ -f "$BINARY" ] || { echo "no binary at $BINARY" >&2; exit 1; }

ARCH="$(dpkg --print-architecture)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
PKG="$WORK/pkg"
resolve_notices "$WORK"

install -D -m 755 "$BINARY" "$PKG/usr/bin/casparcg-client"
strip --strip-unneeded "$PKG/usr/bin/casparcg-client"
install -D -m 644 "$HERE/casparcg-client.desktop" "$PKG/usr/share/applications/casparcg-client.desktop"
install -D -m 644 "$HERE/CasparCG.png" "$PKG/usr/share/icons/casparcg-client/CasparCG.png"
FFMPEG_COPYRIGHT=""
if [ -n "${FFMPEG_DIR:-}" ]; then
    for tool in ffmpeg ffprobe; do
        [ -f "$FFMPEG_DIR/$tool" ] || { echo "no $tool in $FFMPEG_DIR" >&2; exit 1; }
        install -D -m 755 "$FFMPEG_DIR/$tool" "$PKG/usr/lib/casparcg-client/$tool"
    done
    install -D -m 644 "$FFMPEG_DIR/FFMPEG-NOTICE.txt" "$PKG/usr/share/doc/casparcg-client/FFMPEG-NOTICE.txt"
    install -D -m 644 "$FFMPEG_DIR/FFMPEG-LICENSE.txt" "$PKG/usr/share/doc/casparcg-client/FFMPEG-LICENSE.txt"
    if grep -q -- '--enable-version3' "$FFMPEG_DIR/FFMPEG-NOTICE.txt"; then FFMPEG_LICENSE=GPL-3+; else FFMPEG_LICENSE=GPL-2+; fi
    FFMPEG_COPYRIGHT="
Files: usr/lib/casparcg-client/ffmpeg usr/lib/casparcg-client/ffprobe
Copyright: the FFmpeg developers
License: $FFMPEG_LICENSE
 FFmpeg programs built from the unmodified FFmpeg and zlib releases; how,
 and where that source is, is in /usr/share/doc/casparcg-client/FFMPEG-NOTICE.txt.
 The GNU General Public License is in /usr/share/common-licenses/ and
 /usr/share/doc/casparcg-client/FFMPEG-LICENSE.txt."
else
    echo "note: FFMPEG_DIR not set, so no FFmpeg in the deb: previews need ffmpeg on the PATH"
fi
install -D -m 644 "$NOTICES" "$PKG/usr/share/doc/casparcg-client/THIRD-PARTY-NOTICES.txt"
install -D -m 644 /dev/stdin "$PKG/usr/share/doc/casparcg-client/copyright" <<COPYRIGHT
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: caspar-client-rust
Source: https://github.com/inkvolcano/caspar-client-rust

Files: *
License: GPL-3
 On Debian systems the full text of the GNU General Public License version 3
 is in /usr/share/common-licenses/GPL-3.
 .
 The executable is built from Rust crates under their own GPLv3-compatible
 licences, and embeds fonts under theirs. Every one, with its full text, is in
 /usr/share/doc/casparcg-client/THIRD-PARTY-NOTICES.txt.
$FFMPEG_COPYRIGHT
COPYRIGHT

# CasparCG Template Push, beside the client, when PUSH_BINARY names a build of
# caspar-push (packaging/push/).
if [ -n "${PUSH_BINARY:-}" ]; then
    "$HERE/../push/add-to-deb.sh" "$PUSH_BINARY" "$PKG"
fi

# Libraries the binaries link against, as dpkg-shlibdeps finds them, plus the
# ones winit and glow open at run time (dlopen), which no linker sees: X11 and
# its extensions, xkbcommon and OpenGL. Without them the deb installs and the
# window never opens. And ca-certificates, which the updater, Sheets and the
# relay read for HTTPS (a bare system has none; Qt's QNAM used the same store).
mkdir -p "$WORK/shlibs/debian"
printf 'Source: casparcg-client\n\nPackage: casparcg-client\nArchitecture: any\n' > "$WORK/shlibs/debian/control"
SCANNED=("$PKG"/usr/bin/*)
for tool in ffmpeg ffprobe; do
    [ -f "$PKG/usr/lib/casparcg-client/$tool" ] && SCANNED+=("$PKG/usr/lib/casparcg-client/$tool")
done
LINKED="$(cd "$WORK/shlibs" && dpkg-shlibdeps -O "${SCANNED[@]}" | sed -n 's/^shlibs:Depends=//p')"
RUNTIME="ca-certificates, libgl1, libegl1, libx11-6, libx11-xcb1, libxcursor1, libxrandr2, libxi6, libxkbcommon0, libxkbcommon-x11-0"
DEPENDS="${LINKED:+$LINKED, }$RUNTIME"

# Installed-Size as dpkg-gencontrol counts it: each file's size rounded up to
# KiB, plus one per directory and link. Not `du`, whose answer depends on the
# file system the package was staged on (docs/reproducible-builds.md).
INSTALLED_SIZE="$(find "$PKG" -mindepth 1 \( -type f -printf '%s\n' \) -o -printf '1024\n' \
    | awk '{ kib += int(($1 + 1023) / 1024) } END { print kib }')"

mkdir -p "$PKG/DEBIAN"
sed -e "s/@VERSION@/$VERSION/" \
    -e "s/@ARCH@/$ARCH/" \
    -e "s/@MAINTAINER@/${DEB_MAINTAINER:-inkvolcano <38575210+inkvolcano@users.noreply.github.com>}/" \
    -e "s/@INSTALLED_SIZE@/$INSTALLED_SIZE/" \
    -e "s/@DEPENDS@/$DEPENDS/" \
    "$HERE/control.in" > "$PKG/DEBIAN/control"

# Every file's time the commit's, whatever dpkg-deb does with
# SOURCE_DATE_EPOCH (docs/reproducible-builds.md).
EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct)}"
find "$PKG" -exec touch -h -d "@$EPOCH" {} +

mkdir -p "$OUT"
DEB="$OUT/casparcg-client-v$VERSION-linux-$ARCH.deb"
SOURCE_DATE_EPOCH="$EPOCH" dpkg-deb --root-owner-group --build "$PKG" "$DEB" >/dev/null
dpkg-deb --info "$DEB"
dpkg-deb --contents "$DEB"
echo "$DEB"
