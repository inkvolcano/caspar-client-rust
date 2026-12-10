#!/usr/bin/env bash
# Download the pinned FFmpeg build for one platform (packaging/ffmpeg/ffmpeg.lock),
# check it, and lay it out for a package:
#
#   packaging/ffmpeg/fetch.sh <platform> <out-dir>
#
#   platform  windows-x86_64 | macos-arm64 | macos-x86_64 | linux-x86_64
#             writes <out-dir>/ffmpeg[.exe], <out-dir>/ffprobe[.exe] and
#             <out-dir>/FFMPEG-NOTICE.txt (what it is, its licence, where its
#             source is) and <out-dir>/FFMPEG-LICENSE.txt (the GPL text)
#   platform  source
#             writes <out-dir>/ffmpeg-<version>-source.tar.xz, the source the
#             binaries were built from, published with each client release
#
# Every download must match the SHA-256 in the lock. A row still marked
# `unpinned` fails unless FFMPEG_ALLOW_UNPINNED=1, which is only for finding
# the hashes of a new release in a dry run; the hash is printed either way.
#
# Each binary has to carry FFmpeg's configure line with --enable-gpl and
# without --enable-nonfree: a nonfree build may not be redistributed at all.
#
# Runs under bash on Linux, macOS and Windows (Git Bash on the runner).
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
LOCK="${FFMPEG_LOCK:-$HERE/ffmpeg.lock}"

PLATFORM="${1:?usage: fetch.sh <platform> <out-dir>}"
OUT="${2:?usage: fetch.sh <platform> <out-dir>}"

VERSION="$(awk '$1 == "version" { print $2 }' "$LOCK")"
[ -n "$VERSION" ] || { echo "no version line in $LOCK" >&2; exit 1; }
ROWS="$(awk -v p="$PLATFORM" '$1 == p { print $2, $3, $4 }' "$LOCK")"
[ -n "$ROWS" ] || { echo "$PLATFORM is not in $LOCK" >&2; exit 1; }

case "$PLATFORM" in
    windows-*) EXE=.exe ;;
    *) EXE= ;;
esac

sha256_of() {
    if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1
    else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

unzip_into() {
    if command -v unzip >/dev/null; then unzip -q -o "$1" -d "$2"
    elif command -v 7z >/dev/null; then 7z x -y -o"$2" "$1" >/dev/null
    else echo "neither unzip nor 7z found" >&2; return 1; fi
}

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"

# Download one row and check its hash. Prints the file's path.
download() {
    local url="$1" want="$2" file
    file="$WORK/$(basename "$url")"
    # Several rows can share a file name (ffmpeg.zip for two platforms).
    [ -e "$file" ] && file="$WORK/$RANDOM-$(basename "$url")"
    echo "fetching $url" >&2
    curl -sSfL --retry 4 --retry-delay 5 -o "$file" "$url"
    local got
    got="$(sha256_of "$file")"
    echo "  sha256 $got" >&2
    # What the build server says, when it says anything: a second opinion for
    # whoever pins a new release, not a check (the lock is the check).
    local published
    if published="$(curl -sSfL "$url.sha256" 2>/dev/null)"; then
        echo "  upstream $url.sha256: $(printf '%s' "$published" | head -c 200)" >&2
    fi
    if [ "$want" = unpinned ]; then
        if [ "${FFMPEG_ALLOW_UNPINNED:-}" = 1 ]; then
            echo "::warning::$url is not pinned in packaging/ffmpeg/ffmpeg.lock; its sha256 is $got" >&2
        else
            echo "$url is not pinned in $LOCK; its sha256 is $got" >&2
            return 1
        fi
    elif [ "$got" != "$want" ]; then
        echo "$url has sha256 $got, but $LOCK pins $want" >&2
        return 1
    fi
    printf '%s\n' "$file"
}

if [ "$PLATFORM" = source ]; then
    read -r _ want url <<<"$ROWS"
    file="$(download "$url" "$want")"
    cp "$file" "$OUT/ffmpeg-$VERSION-source.tar.xz"
    echo "$OUT/ffmpeg-$VERSION-source.tar.xz"
    exit 0
fi

SOURCES=()
while read -r tools want url; do
    file="$(download "$url" "$want")"
    dir="$WORK/unpacked-$RANDOM"
    mkdir -p "$dir"
    unzip_into "$file" "$dir"
    for tool in ${tools//,/ }; do
        found="$(find "$dir" -type f -name "$tool$EXE" | head -n 1)"
        [ -n "$found" ] || { echo "$url holds no $tool$EXE" >&2; exit 1; }
        cp "$found" "$OUT/$tool$EXE"
        chmod 755 "$OUT/$tool$EXE"
    done
    SOURCES+=("$url (sha256 $want)")
done <<<"$ROWS"

# The configure line FFmpeg compiles into every program (what -version prints
# after "configuration:"). Read from the file rather than by running it: the
# x86_64 macOS build is packaged on an arm64 runner.
configuration() {
    LC_ALL=C grep -a -o -- '[[:print:]]*--enable-gpl[[:print:]]*' "$1" | head -n 1 || true
}

CONFIG=""
for tool in ffmpeg ffprobe; do
    bin="$OUT/$tool$EXE"
    config="$(configuration "$bin")"
    [ -n "$config" ] || { echo "$bin is not a GPL build (no --enable-gpl in its configure line)" >&2; exit 1; }
    case " $config " in
        *" --enable-nonfree "*) echo "$bin is a nonfree build, which may not be redistributed" >&2; exit 1 ;;
    esac
    CONFIG="$config"
    echo "$tool$EXE: $(du -k "$bin" | cut -f1) KB" >&2
done

case " $CONFIG " in
    *" --enable-version3 "*) LICENCE="the GNU General Public License, version 3 or later" ;;
    *) LICENCE="the GNU General Public License, version 2 or later" ;;
esac

{
    echo "FFmpeg $VERSION (ffmpeg$EXE and ffprobe$EXE)"
    echo "================================================"
    echo
    echo "CasparCG Client ships ffmpeg$EXE and ffprobe$EXE from FFmpeg"
    echo "(https://ffmpeg.org) beside its own executable. They are separate,"
    echo "unmodified programs: the client starts them to read and play media for"
    echo "its previews and live video. FFmpeg is a trademark of Fabrice Bellard."
    echo
    echo "These builds are licensed under $LICENCE."
    echo "The full text of the GNU GPL version 3 comes with this package"
    echo "(FFMPEG-LICENSE.txt) and is at https://www.gnu.org/licenses/gpl-3.0.html."
    echo
    echo "Source"
    echo "------"
    echo "The FFmpeg $VERSION source these programs were built from is published with"
    echo "every CasparCG Client release, as ffmpeg-$VERSION-source.tar.xz, and at"
    echo "https://ffmpeg.org/releases/ffmpeg-$VERSION.tar.xz."
    echo
    echo "Build"
    echo "-----"
    for s in "${SOURCES[@]}"; do echo "$s"; done
    case "$PLATFORM" in
        windows-*)
            echo "Built by Gyan Doshi: https://www.gyan.dev/ffmpeg/builds/ lists the"
            echo "libraries compiled in and their versions." ;;
        *)
            echo "Built by Martin Riedl: the build scripts, with the versions and"
            echo "source locations of every library compiled in, are at"
            echo "https://git.martin-riedl.de/ffmpeg/build-script." ;;
    esac
    echo
    echo "Configuration:"
    echo "$CONFIG"
} > "$OUT/FFMPEG-NOTICE.txt"

# The GPL text travels with the notice that points at it.
cp "$ROOT/LICENSE" "$OUT/FFMPEG-LICENSE.txt"

ls -l "$OUT" >&2
