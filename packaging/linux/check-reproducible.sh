#!/usr/bin/env bash
# Build the Linux release twice from the checked-out commit and fail if any
# byte differs (docs/reproducible-builds.md).
#
#   packaging/linux/check-reproducible.sh [work-dir]
#
# The two builds run one after the other (so at different times), from two
# worktrees of HEAD at different paths and depths, each with its own target
# folder, under different umasks and time zones. They share CARGO_HOME, as two
# runs on one machine do; reproducible-env.sh maps it to /cargo either way.
#
# Compares the three release assets of packaging/linux/build-release.sh and
# the client binary they were made from (line tables split off, symbol table
# not yet stripped). On a difference it prints which files inside
# the deb or AppImage differ, and runs diffoscope on them when it is installed,
# writing <work-dir>/diffoscope.txt. Exit status 1 when anything differs.
#
# Needs what build-release.sh needs. Leaves <work-dir> (default
# target/reproducible) with a/ and b/ outputs to look at.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
WORK="${1:-$ROOT/target/reproducible}"
VERSION_ARG="${REPRO_VERSION:-v0.0.0-0}"
mkdir -p "$WORK"
WORK="$(cd "$WORK" && pwd)"

# One notices file for both runs would hide a difference in it: let each run
# make its own unless the caller insists.
unset THIRD_PARTY_NOTICES

A="$WORK/a/src"
B="$WORK/b/somewhere/much/deeper/src"
cleanup() {
    git -C "$ROOT" worktree remove --force "$A" 2>/dev/null || true
    git -C "$ROOT" worktree remove --force "$B" 2>/dev/null || true
}
trap cleanup EXIT
cleanup
rm -rf "$WORK/a" "$WORK/b"
mkdir -p "$(dirname "$A")" "$(dirname "$B")"
git -C "$ROOT" worktree add --detach "$A" HEAD >/dev/null
git -C "$ROOT" worktree add --detach "$B" HEAD >/dev/null

build() { # <checkout> <out> <umask> <tz>
    echo "::group::build in $1"
    (
        cd "$1"
        umask "$3"
        unset CARGO_TARGET_DIR
        TZ="$4" packaging/linux/build-release.sh "$VERSION_ARG" "$2"
        cp target/release/caspar-client "$2/caspar-client.binary"
    )
    echo "::endgroup::"
}
build "$A" "$WORK/a/out" 022 UTC
# A second apart at least, whatever the speed of the machine, so that a time
# of build cannot hide behind the same second.
sleep 2
build "$B" "$WORK/b/out" 077 Pacific/Auckland

status=0
for f in "$WORK"/a/out/*; do
    name="$(basename "$f")"
    other="$WORK/b/out/$name"
    if [ ! -f "$other" ]; then
        echo "MISSING in second build: $name"
        status=1
    elif cmp -s "$f" "$other"; then
        echo "same      $(sha256sum "$f" | cut -c1-16)  $name"
    else
        echo "DIFFERENT $name"
        status=1
    fi
done
for f in "$WORK"/b/out/*; do
    [ -f "$WORK/a/out/$(basename "$f")" ] || { echo "MISSING in first build: $(basename "$f")"; status=1; }
done
[ "$status" = 0 ] && { echo "reproducible: both builds are byte for byte the same"; exit 0; }

# Unpack what differs so the report names files, not just packages.
unpack() { # <package> <dir>
    mkdir -p "$2"
    case "$1" in
        *.deb) dpkg-deb -R "$1" "$2" ;;
        *.AppImage)
            offset="$("$1" --appimage-offset 2>/dev/null || APPIMAGE_EXTRACT_AND_RUN=1 "$1" --appimage-offset)"
            unsquashfs -q -n -o "$offset" -d "$2/squashfs" "$1" >/dev/null
            head -c "$offset" "$1" > "$2/runtime" ;;
        *.tar.xz) tar -xJf "$1" -C "$2" ;;
    esac
}
for f in "$WORK"/a/out/*; do
    name="$(basename "$f")"
    cmp -s "$f" "$WORK/b/out/$name" && continue
    case "$name" in *.deb|*.AppImage|*.tar.xz) ;; *) continue ;; esac
    unpack "$f" "$WORK/a/unpacked/$name"
    unpack "$WORK/b/out/$name" "$WORK/b/unpacked/$name"
    echo "--- files that differ inside $name:"
    diff -rq "$WORK/a/unpacked/$name" "$WORK/b/unpacked/$name" | sed "s|$WORK/||g" || true
done
if command -v diffoscope >/dev/null 2>&1; then
    diffoscope --text "$WORK/diffoscope.txt" "$WORK/a/out" "$WORK/b/out" || true
    echo "diffoscope report: $WORK/diffoscope.txt"
    head -c 20000 "$WORK/diffoscope.txt"
fi
exit 1
