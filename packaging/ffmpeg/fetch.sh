#!/usr/bin/env bash
# Download the FFmpeg source release pinned in packaging/ffmpeg/ffmpeg.lock
# and check it against the lock's SHA-256:
#
#   packaging/ffmpeg/fetch.sh source <out-dir>
#
# Writes <out-dir>/ffmpeg-<version>-source.tar.xz and prints its path. build.sh
# builds from it, and release.yml publishes it with every release, so the GPL
# programs in the packages go out with their complete source.
#
# A row still marked `unpinned` fails unless FFMPEG_ALLOW_UNPINNED=1, which is
# only for finding the hash of a new release in a dry run; the hash is printed
# either way.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
LOCK="${FFMPEG_LOCK:-$HERE/ffmpeg.lock}"

PLATFORM="${1:?usage: fetch.sh source <out-dir>}"
OUT="${2:?usage: fetch.sh source <out-dir>}"

VERSION="$(awk '$1 == "version" { print $2 }' "$LOCK")"
[ -n "$VERSION" ] || { echo "no version line in $LOCK" >&2; exit 1; }
ROWS="$(awk -v p="$PLATFORM" '$1 == p { print $2, $3, $4 }' "$LOCK")"
[ -n "$ROWS" ] || { echo "$PLATFORM is not in $LOCK" >&2; exit 1; }

sha256_of() {
    if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1
    else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"

# Download one row and check its hash. Prints the file's path.
download() {
    local url="$1" want="$2" file
    file="$WORK/$(basename "$url")"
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

read -r _ want url <<<"$ROWS"
file="$(download "$url" "$want")"
cp "$file" "$OUT/ffmpeg-$VERSION-source.tar.xz"
echo "$OUT/ffmpeg-$VERSION-source.tar.xz"

