#!/usr/bin/env bash
# Keep a release build's debug symbols apart from the binary, as a release
# asset, so a crash report from a venue can be read back to function and line
# (`cargo xtask symbolicate`, docs/crash-reports.md). The Windows .pdb is
# packed by packaging/windows/package.ps1 as casparcg-client-<tag>-symbols.zip.
#
#   packaging/symbols.sh <platform> <version> <binary> [out-dir]
#
#   platform  linux-x86_64, macos-arm64 or macos-x86_64
#
# Writes <out-dir>/casparcg-client-v<version>-<platform>-symbols.tar.xz
# (out-dir defaults to target/package). "symbols" in the name keeps the
# updater from ever taking it for a client (ClientRelease::asset_for), and
# .tar.xz matches none of the package endings it looks for.
#
# Linux: the binary must be built with debug info
# (CARGO_PROFILE_RELEASE_DEBUG=line-tables-only). The DWARF is copied out to
# casparcg-client.debug and then removed from <binary> itself, which is left
# with a .gnu_debuglink to it, so the packages made from <binary> afterwards
# carry none (make-deb.sh and make-appimage.sh strip the symbol table too).
#
# macOS: the binary must be built with debug info and
# CARGO_PROFILE_RELEASE_SPLIT_DEBUGINFO=packed, which has rustc gather the
# DWARF into <binary>.dSYM with dsymutil when it links; that becomes
# casparcg-client.dSYM. Without <binary>.dSYM dsymutil runs here over
# the object files. <binary> is not changed.
set -euo pipefail
umask 022

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
# shellcheck source=version.sh
. "$HERE/version.sh"

USAGE="usage: symbols.sh <linux-x86_64|macos-arm64|macos-x86_64> <version> <binary> [out-dir]"
PLATFORM="${1:?$USAGE}"
parse_version "${2:?$USAGE}"
BINARY="${3:?$USAGE}"
OUT="${4:-$ROOT/target/package}"
[ -f "$BINARY" ] || { echo "no binary at $BINARY" >&2; exit 1; }
BINARY="$(cd "$(dirname "$BINARY")" && pwd)/$(basename "$BINARY")"

TAG="v$VERSION"
# The same bytes on every run (docs/reproducible-builds.md): names sorted,
# no owner, every time SOURCE_DATE_EPOCH (else the commit's time).
EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct 2>/dev/null || echo 0)}"
pack() { # <archive> <dir> <entry>
    if [ "$(uname -s)" = Darwin ]; then
        # bsdtar: no --sort or --mtime; touch everything and list it in order.
        find "$2/$3" -exec touch -h -t "$(date -r "$EPOCH" +%Y%m%d%H%M.%S)" {} +
        (cd "$2" && find "$3" | LC_ALL=C sort | tar -cf - --uid 0 --gid 0 --uname "" --gname "" -n -T -) | xz -T1 -6 > "$1"
    else
        tar -C "$2" --sort=name --mtime="@$EPOCH" --owner=0 --group=0 --numeric-owner \
            --pax-option=exthdr.name=%d/PaxHeaders/%f,delete=atime,delete=ctime \
            -cf - "$3" | xz -T1 -6 > "$1"
    fi
}
ASSET="casparcg-client-$TAG-$PLATFORM-symbols.tar.xz"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"

case "$PLATFORM" in
    linux-*)
        DEBUG="$WORK/casparcg-client.debug"
        if ! objdump -h "$BINARY" | grep -q '\.debug_line'; then
            echo "$BINARY has no line tables: build it with CARGO_PROFILE_RELEASE_DEBUG=line-tables-only" >&2
            exit 1
        fi
        objcopy --only-keep-debug --compress-debug-sections=zlib "$BINARY" "$DEBUG"
        objcopy --strip-debug --add-gnu-debuglink="$DEBUG" "$BINARY"
        # The build ID ties the two together; gdb and debuginfod match on it.
        id() { readelf -n "$1" 2>/dev/null | sed -n 's/^ *Build ID: *//p'; }
        if [ "$(id "$BINARY")" != "$(id "$DEBUG")" ]; then
            echo "the build IDs of $BINARY and its .debug differ" >&2
            exit 1
        fi
        echo "build ID $(id "$BINARY")"
        pack "$OUT/$ASSET" "$WORK" casparcg-client.debug
        ;;
    macos-*)
        DSYM="$WORK/casparcg-client.dSYM"
        if [ -d "$BINARY.dSYM" ]; then
            # split-debuginfo=packed: rustc ran dsymutil itself, at link
            # time, while the object files it read still existed.
            # -L: cargo may have uplifted it as a link to the one in deps/.
            cp -RL "$BINARY.dSYM" "$DSYM"
        else
            # From the checkout: reproducible-env.sh links with -oso_prefix,
            # so the binary names its object files relative to it.
            (cd "$ROOT" && dsymutil "$BINARY" -o "$DSYM")
        fi
        DWARF="$(find "$DSYM/Contents/Resources/DWARF" -type f | head -n1)"
        # Into a file first: under pipefail, grep -q closing the pipe early
        # fails dwarfdump with SIGPIPE, and macOS grep has no \| in basic
        # patterns.
        dwarfdump --debug-line "$DWARF" >"$WORK/debug-line.txt"
        if ! grep -qE 'include_directories|file_names|Line table' "$WORK/debug-line.txt"; then
            echo "$DSYM has no line tables: build with debug info and split-debuginfo=packed" >&2
            # What there was to read: the object files the binary names
            # (N_OSO) and the start of what dwarfdump found.
            echo "object files named by $BINARY: $(nm -ap "$BINARY" | grep -c ' OSO ' || true)" >&2
            nm -ap "$BINARY" | grep ' OSO ' | head -n 5 >&2 || true
            head -n 20 "$WORK/debug-line.txt" >&2
            exit 1
        fi
        # The UUIDs tie the two together; atos and lldb match on them.
        uuids() { dwarfdump --uuid "$1" | awk '{print $2}' | sort; }
        if [ "$(uuids "$BINARY")" != "$(uuids "$DSYM")" ]; then
            echo "the UUIDs of $BINARY and its dSYM differ" >&2
            exit 1
        fi
        echo "UUID $(uuids "$BINARY")"
        pack "$OUT/$ASSET" "$WORK" casparcg-client.dSYM
        ;;
    *)
        echo "$USAGE" >&2
        exit 1
        ;;
esac
echo "  $ASSET  $(du -h "$OUT/$ASSET" | cut -f1)"
