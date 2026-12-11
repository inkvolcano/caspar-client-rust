#!/usr/bin/env bash
# Build ffmpeg and ffprobe for one platform from the FFmpeg release pinned in
# packaging/ffmpeg/ffmpeg.lock, and lay them out for a package:
#
#   packaging/ffmpeg/build.sh <platform> <out-dir>
#
#   platform  linux-x86_64     native, on the oldest supported Ubuntu (glibc floor)
#             windows-x86_64   cross-compiled on Linux with mingw-w64 (needs
#                              gcc-mingw-w64-x86-64 and nasm)
#             macos-arm64      native on an Apple silicon runner
#             macos-x86_64     cross-compiled on an Apple silicon runner (needs nasm)
#
# Writes <out-dir>/ffmpeg[.exe], <out-dir>/ffprobe[.exe],
# <out-dir>/FFMPEG-NOTICE.txt (what they are, how they were built, where the
# source is) and <out-dir>/FFMPEG-LICENSE.txt (the GPL text).
#
# Why built here and not downloaded: the third-party static builds bundle
# libraries under their own terms (one ships --enable-nonfree, which may not be
# redistributed at all), and every one of them would have to be published as
# source with each release. This build uses FFmpeg's own code only:
# --disable-autodetect keeps every external library out but one: zlib, built
# here from its pinned tarball too, which FFmpeg's PNG, APNG, EXR and other
# decoders need (QuickTime graphics with alpha are often PNG). The FFmpeg and
# zlib tarballs, which each release publishes, are the complete source. The
# client only decodes (any codec the server plays, FFmpeg's native decoders)
# and writes PAM pictures and PCM, so it needs nothing else.
#
# FFMPEG_SOURCE=<tarball> and ZLIB_SOURCE=<tarball> build from tarballs
# already downloaded (and checked); otherwise fetch.sh downloads them. JOBS
# sets the parallelism.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
PLATFORM="${1:?usage: build.sh <platform> <out-dir>}"
OUT="${2:?usage: build.sh <platform> <out-dir>}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

VERSION="$(awk '$1 == "version" { print $2 }' "${FFMPEG_LOCK:-$HERE/ffmpeg.lock}")"
TARBALL="${FFMPEG_SOURCE:-}"
if [ -z "$TARBALL" ]; then
    TARBALL="$("$HERE/fetch.sh" source "$WORK/download" | tail -n 1)"
fi
ZLIB_TARBALL="${ZLIB_SOURCE:-}"
if [ -z "$ZLIB_TARBALL" ]; then
    ZLIB_TARBALL="$("$HERE/fetch.sh" zlib "$WORK/download" | tail -n 1)"
fi
tar -xf "$TARBALL" -C "$WORK"
mkdir -p "$WORK/zlib-src"
tar -xf "$ZLIB_TARBALL" -C "$WORK/zlib-src"
ZSRC="$(find "$WORK/zlib-src" -mindepth 1 -maxdepth 1 -type d -name 'zlib-*' | head -n 1)"
[ -d "$ZSRC" ] || { echo "$ZLIB_TARBALL did not unpack to a zlib-* folder" >&2; exit 1; }
SRC="$(find "$WORK" -mindepth 1 -maxdepth 1 -type d -name 'ffmpeg-*' | head -n 1)"
[ -d "$SRC" ] || { echo "$TARBALL did not unpack to an ffmpeg-* folder" >&2; exit 1; }

if command -v nproc >/dev/null; then JOBS="${JOBS:-$(nproc)}"; else JOBS="${JOBS:-$(sysctl -n hw.ncpu)}"; fi

# What every platform gets. GPL (version 3, the client's own licence) so the
# GPL-only filters are there too; nothing external, so nothing else to publish.
FLAGS=(
    --enable-gpl --enable-version3
    --disable-autodetect
    --enable-static --disable-shared
    --disable-ffplay --disable-doc --disable-debug
    --enable-ffmpeg --enable-ffprobe
    --enable-zlib
    # Relative to the FFmpeg tree, where configure and make run, so no
    # temporary path ends up in the configure line the programs carry.
    --extra-cflags=-Izlib --extra-ldflags=-Lzlib
)
EXE=
AR=ar
case "$PLATFORM" in
    linux-x86_64)
        ZCC=(gcc)
        FLAGS+=(--extra-ldflags=-Wl,--as-needed) ;;
    windows-x86_64)
        EXE=.exe
        ZCC=(x86_64-w64-mingw32-gcc); AR=x86_64-w64-mingw32-ar
        FLAGS+=(--target-os=mingw32 --arch=x86_64 --cross-prefix=x86_64-w64-mingw32-
                --enable-cross-compile --pkg-config=false
                # No libwinpthread-1.dll or libgcc DLL beside the exe.
                --extra-ldflags=-static) ;;
    macos-arm64)
        ZCC=(clang -mmacosx-version-min=11.0)
        FLAGS+=(--arch=aarch64 --extra-cflags=-mmacosx-version-min=11.0
                --extra-ldflags=-mmacosx-version-min=11.0) ;;
    macos-x86_64)
        ZCC=(clang -arch x86_64 -mmacosx-version-min=11.0)
        FLAGS+=(--arch=x86_64 --enable-cross-compile --target-os=darwin
                --cc="clang -arch x86_64" --cxx="clang++ -arch x86_64"
                --extra-cflags=-mmacosx-version-min=11.0
                --extra-ldflags="-arch x86_64 -mmacosx-version-min=11.0") ;;
    *) echo "$PLATFORM is not a platform build.sh knows" >&2; exit 1 ;;
esac

# zlib: the inflate and deflate parts FFmpeg calls, as a static library that
# configure finds through the -I and -L above (before any system zlib).
mkdir -p "$SRC/zlib"
(
    cd "$SRC/zlib"
    for c in adler32 compress crc32 deflate infback inffast inflate inftrees trees uncompr zutil; do
        "${ZCC[@]}" -O2 -c "$ZSRC/$c.c" -o "$c.o"
    done
    "$AR" rcs libz.a ./*.o
    cp "$ZSRC/zlib.h" "$ZSRC/zconf.h" .
)
ZLIB_VERSION="$(sed -n 's/^#define ZLIB_VERSION "\(.*\)"$/\1/p' "$ZSRC/zlib.h")"

echo "building FFmpeg $VERSION for $PLATFORM ($JOBS jobs): ${FLAGS[*]}" >&2
(
    cd "$SRC"
    ./configure "${FLAGS[@]}" >"$WORK/configure.log" 2>&1 || {
        tail -n 40 "$WORK/configure.log" >&2; tail -n 60 ffbuild/config.log >&2; exit 1; }
    make -j"$JOBS" >"$WORK/make.log" 2>&1 || { tail -n 60 "$WORK/make.log" >&2; exit 1; }
)

for tool in ffmpeg ffprobe; do
    cp "$SRC/$tool$EXE" "$OUT/$tool$EXE"
    chmod 755 "$OUT/$tool$EXE"
    case "$PLATFORM" in
        windows-*) x86_64-w64-mingw32-strip "$OUT/$tool$EXE" ;;
        macos-*) strip -x "$OUT/$tool$EXE" ;;
        *) strip --strip-unneeded "$OUT/$tool$EXE" ;;
    esac
    echo "$tool$EXE: $(du -k "$OUT/$tool$EXE" | cut -f1) KB" >&2
done

CONFIG="$(sed -n 's/^#define FFMPEG_CONFIGURATION "\(.*\)"$/\1/p' "$SRC/config.h")"
SOURCE_URL="$(awk '$1 == "source" { print $4 }' "${FFMPEG_LOCK:-$HERE/ffmpeg.lock}")"
SOURCE_SHA="$(awk '$1 == "source" { print $3 }' "${FFMPEG_LOCK:-$HERE/ffmpeg.lock}")"

ZLIB_URL="$(awk '$1 == "zlib" { print $4 }' "${FFMPEG_LOCK:-$HERE/ffmpeg.lock}")"
ZLIB_SHA="$(awk '$1 == "zlib" { print $3 }' "${FFMPEG_LOCK:-$HERE/ffmpeg.lock}")"
{
    echo "FFmpeg $VERSION (ffmpeg$EXE and ffprobe$EXE)"
    echo "================================================"
    echo
    echo "CasparCG Client ships ffmpeg$EXE and ffprobe$EXE from FFmpeg"
    echo "(https://ffmpeg.org) with its own executable. They are separate"
    echo "programs: the client starts them to read and play media for its"
    echo "previews and live video. FFmpeg is a trademark of Fabrice Bellard."
    echo
    echo "They are licensed under the GNU General Public License, version 3 or"
    echo "later. The full text comes with this package (FFMPEG-LICENSE.txt) and"
    echo "is at https://www.gnu.org/licenses/gpl-3.0.html."
    echo
    echo "Source"
    echo "------"
    echo "They were built from the unmodified FFmpeg $VERSION release and zlib"
    echo "$ZLIB_VERSION, and nothing else. Both are published with every CasparCG"
    echo "Client release, as ffmpeg-$VERSION-source.tar.xz and $(basename "$ZLIB_URL"):"
    echo "  $SOURCE_URL"
    echo "  (sha256 $SOURCE_SHA)"
    echo "  $ZLIB_URL"
    echo "  (sha256 $ZLIB_SHA)"
    echo "The build script is packaging/ffmpeg/build.sh in"
    echo "https://github.com/inkvolcano/caspar-client-rust."
    echo
    echo "Configuration:"
    echo "$CONFIG"
    echo
    echo "zlib $ZLIB_VERSION"
    echo "----------"
    cat "$ZSRC/LICENSE"
} > "$OUT/FFMPEG-NOTICE.txt"
cp "$SRC/COPYING.GPLv3" "$OUT/FFMPEG-LICENSE.txt"

ls -l "$OUT" >&2
