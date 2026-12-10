#!/usr/bin/env bash
# The environment that makes a release build reproducible: the same commit
# built in another folder, by another user, at another time, gives the same
# bytes in the binaries and in every package (docs/reproducible-builds.md).
#
#   packaging/reproducible-env.sh >> "$GITHUB_ENV"         in a workflow
#   eval "$(packaging/reproducible-env.sh --export)"       in a shell
#
# Prints:
#
#   SOURCE_DATE_EPOCH         the commit's time (git log %ct), unless already
#                             set. dpkg-deb, mksquashfs (AppImage), tar and the
#                             zip/dmg steps use it for every timestamp they
#                             write, instead of the time of the build.
#   CARGO_ENCODED_RUSTFLAGS   RUSTFLAGS plus --remap-path-prefix for the
#                             checkout (/build), the target folder when it is
#                             elsewhere (/target) and CARGO_HOME (/cargo), so
#                             panic messages and line tables carry no folder
#                             of the machine that built them. Encoded (0x1f
#                             between flags) so a folder with a space works.
#   CFLAGS, CXXFLAGS          -ffile-prefix-map for the same folders, for C
#                             code a -sys crate compiles with the cc crate
#                             (aws-lc-sys, under rustls). The cc crate splits
#                             these on spaces, so the checkout and CARGO_HOME
#                             must not have one.
#                             (Not on Windows: MSVC has no such flag.)
#                             Also the linker flags: /Brepro on Windows,
#                             -oso_prefix on macOS.
#   TZ, LC_ALL                UTC and C, for any tool that formats a date or
#                             sorts by locale.
#   CARGO_PROFILE_RELEASE_LTO, CARGO_PROFILE_RELEASE_CODEGEN_UNITS
#                             fat and 1: the release size settings
#                             (docs/binary-size.md). Here, so the packages and
#                             check-reproducible.sh build the same thing; not
#                             in [profile.release], which every test and perf
#                             build uses. size.yml sets the same two.
#
# Run it from the checkout the build will use: the remapped folders are this
# script's checkout and its environment.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
CARGO_DIR="${CARGO_HOME:-$HOME/.cargo}"
EXPORT=""
[ "${1:-}" = "--export" ] && EXPORT="export "

# Native folder form on Windows runners (Git Bash), where rustc sees
# C:\a\... rather than /c/a/...
native() {
    if command -v cygpath >/dev/null 2>&1; then cygpath -w "$1"; else printf '%s' "$1"; fi
}

epoch="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct)}"

# Last match wins in rustc, so the most specific folders come last.
flags=()
if [ -n "${CARGO_ENCODED_RUSTFLAGS:-}" ]; then
    IFS=$'\x1f' read -r -a flags <<<"$CARGO_ENCODED_RUSTFLAGS"
elif [ -n "${RUSTFLAGS:-}" ]; then
    read -r -a flags <<<"$RUSTFLAGS"
fi
maps=""
add() {
    flags+=("--remap-path-prefix=$(native "$1")=$2")
    case "$(uname -s)" in
        MINGW*|MSYS*|CYGWIN*) ;;
        *) maps="${maps:+$maps }-ffile-prefix-map=$1=$2" ;;
    esac
}
add "$CARGO_DIR" /cargo
add "$ROOT" /build
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
    target="$(cd "$CARGO_TARGET_DIR" 2>/dev/null && pwd || printf '%s' "$CARGO_TARGET_DIR")"
    case "$target/" in
        "$ROOT"/*) ;;
        *) add "$target" /target ;;
    esac
fi

case "$(uname -s)" in
    # MSVC's link.exe writes the time of the link into the exe and derives
    # the PDB's GUID from it unless told /Brepro. (The PDB path in the exe is
    # already only its name: rustc passes /PDBALTPATH:%_PDB% since 1.78.)
    MINGW*|MSYS*|CYGWIN*) flags+=("-Clink-arg=/Brepro") ;;
    # ld64 records each object file's full path (N_OSO) for dsymutil when the
    # debug info stays in the objects (split-debuginfo=unpacked). Relative to
    # the checkout instead: symbols.sh runs dsymutil from there.
    Darwin) flags+=("-Clink-arg=-Wl,-oso_prefix,$ROOT/") ;;
esac

encoded="$(IFS=$'\x1f'; printf '%s' "${flags[*]}")"

line() {
    if [ -n "$EXPORT" ]; then
        printf '%s%s=%q\n' "$EXPORT" "$1" "$2"
    else
        printf '%s=%s\n' "$1" "$2"
    fi
}
line SOURCE_DATE_EPOCH "$epoch"
line CARGO_ENCODED_RUSTFLAGS "$encoded"
# RUSTFLAGS would win over nothing (CARGO_ENCODED_RUSTFLAGS comes first in
# cargo) but would confuse a reader: clear it.
line RUSTFLAGS ""
case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) ;;
    *)
        line CFLAGS "${CFLAGS:+$CFLAGS }$maps"
        line CXXFLAGS "${CXXFLAGS:+$CXXFLAGS }$maps"
        ;;
esac
line TZ UTC
line LC_ALL C
line CARGO_PROFILE_RELEASE_LTO fat
line CARGO_PROFILE_RELEASE_CODEGEN_UNITS 1
