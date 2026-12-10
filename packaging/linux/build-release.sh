#!/usr/bin/env bash
# Build the Linux release from this checkout, the way release-unix.yml does:
# the client with the release features and line tables, its symbols split off,
# CasparCG Template Push, the third-party notices, the deb and the AppImage.
#
#   packaging/linux/build-release.sh <version> [out-dir]
#
# Writes into <out-dir> (default target/package):
#   casparcg-client-v<version>-linux-amd64.deb
#   casparcg-client-v<version>-linux-x86_64.AppImage
#   casparcg-client-v<version>-linux-x86_64-symbols.tar.xz
#
# Runs in the reproducible environment (packaging/reproducible-env.sh), so two
# runs on the same commit give the same bytes wherever the checkout is and
# whenever it runs; packaging/linux/check-reproducible.sh checks that.
#
# Needs libasound2-dev, libwebkit2gtk-4.1-dev, desktop-file-utils, cargo-about
# (or THIRD_PARTY_NOTICES naming the file) and appimagetool on PATH or in
# APPIMAGETOOL.
set -euo pipefail
umask 022

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
VERSION_ARG="${1:?usage: build-release.sh <version> [out-dir]}"
OUT="${2:-$ROOT/target/package}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
cd "$ROOT"

eval "$("$HERE/../reproducible-env.sh" --export)"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
echo "SOURCE_DATE_EPOCH=$SOURCE_DATE_EPOCH ($(date -u -d "@$SOURCE_DATE_EPOCH" '+%F %T') UTC)"

# Line tables (function, file and line; no locals), split off by symbols.sh:
# the packages ship without them.
CARGO_PROFILE_RELEASE_DEBUG=line-tables-only \
    cargo build --release --locked -p caspar-client --features release
# Before packaging: this takes the debug info out of the binary that
# make-deb.sh and make-appimage.sh then package.
packaging/symbols.sh linux-x86_64 "$VERSION_ARG" "$TARGET/release/caspar-client" "$OUT"

cargo build --release --locked -p caspar-push

if [ -z "${THIRD_PARTY_NOTICES:-}" ]; then
    THIRD_PARTY_NOTICES="$(mktemp -d)/THIRD-PARTY-NOTICES.txt"
    packaging/notices/generate.sh "$VERSION_ARG" "$THIRD_PARTY_NOTICES"
fi
export THIRD_PARTY_NOTICES

desktop-file-validate packaging/linux/casparcg-client.desktop
PUSH_BINARY="$TARGET/release/caspar-push" \
    packaging/linux/make-deb.sh "$VERSION_ARG" "$TARGET/release/caspar-client" "$OUT"
packaging/linux/make-appimage.sh "$VERSION_ARG" "$TARGET/release/caspar-client" "$OUT"
