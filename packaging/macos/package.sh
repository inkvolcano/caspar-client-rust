#!/usr/bin/env bash
# Package a built client as "CasparCG Client.app" inside a dmg, the way
# tools/build-macos.sh in the C++ client does.
#
#   packaging/macos/package.sh <arch> <version> <binary> [out-dir]
#
#   arch     arm64 or x86_64 (goes into the dmg name; the updater matches on it)
#   version  the release version, e.g. v2.3.1-321
#   binary   the release build of the caspar-client crate for that arch
#
# Writes <out-dir>/casparcg-client-<version>-macos-<arch>.dmg (out-dir defaults
# to target/package). Optional, as in the C++ build:
#
#   MACOS_SIGN_NAME                      codesign identity; unsigned without it
#   APPLEID APPLEIDPASS APPLEIDTEAM      notarise and staple the dmg
#   MACOS_MINIMUM_SYSTEM_VERSION         LSMinimumSystemVersion, default 11.0
#   PUSH_BINARY                          caspar-push for this arch: adds
#                                        "CasparCG Template Push.app" (packaging/push/)
#   THIRD_PARTY_NOTICES                  the notices file (packaging/notices);
#                                        generated now (needs cargo-about) without it
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
# shellcheck source=../version.sh
. "$HERE/../version.sh"
# shellcheck source=../notices/resolve.sh
. "$HERE/../notices/resolve.sh"

ARCH="${1:?usage: package.sh <arch> <version> <binary> [out-dir]}"
parse_version "${2:?version missing}"
BINARY="${3:?binary missing}"
OUT="${4:-$ROOT/target/package}"

case "$ARCH" in
    arm64|x86_64) ;;
    *) echo "$ARCH is not a supported cpu architecture, only arm64 and x86_64 are allowed." >&2; exit 1 ;;
esac
[ -f "$BINARY" ] || { echo "no binary at $BINARY" >&2; exit 1; }

# The binary has to be the architecture the dmg's name promises: the updater
# hands a -macos-arm64.dmg to every Apple silicon machine on the strength of
# its name alone.
if command -v lipo >/dev/null; then
    lipo "$BINARY" -verify_arch "$ARCH" || { echo "$BINARY is not $ARCH" >&2; exit 1; }
fi

NAME="CasparCG Client"
WORK="$(mktemp -d)"
trap '[ -n "${KEEP_WORK:-}" ] && echo "work dir $WORK" || rm -rf "$WORK"' EXIT
FOLDER="$WORK/$NAME"
APP="$FOLDER/$NAME.app"
resolve_notices "$WORK"

mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$OUT"
cp "$BINARY" "$APP/Contents/MacOS/casparcg-client"
chmod 755 "$APP/Contents/MacOS/casparcg-client"
# Debug map and local symbols out, as the Linux packages strip theirs: the
# dSYM (symbols.sh, made from the build before this) holds them, and strip
# keeps the UUID that cargo xtask symbolicate matches it by
# (docs/binary-size.md). Before codesign, which a strip would invalidate.
strip -S -x "$APP/Contents/MacOS/casparcg-client"
cp "$HERE/CasparCG.icns" "$APP/Contents/Resources/"
# In the bundle, so the notices go wherever the app is copied, and beside it in
# the dmg (below), where they are seen before installing.
cp "$NOTICES" "$APP/Contents/Resources/THIRD-PARTY-NOTICES.txt"
printf 'APPL????' > "$APP/Contents/PkgInfo"
sed -e "s/@SHORT_VERSION@/$SHORT_VERSION/" \
    -e "s/@BUNDLE_VERSION@/${BUILD_NUMBER:-$SHORT_VERSION}/" \
    -e "s/@MINIMUM_SYSTEM_VERSION@/${MACOS_MINIMUM_SYSTEM_VERSION:-11.0}/" \
    "$HERE/Info.plist.in" > "$APP/Contents/Info.plist"
if command -v plutil >/dev/null; then
    plutil -lint "$APP/Contents/Info.plist"
fi

if [ -n "${MACOS_SIGN_NAME:-}" ]; then
    echo "Signing..."
    codesign --deep --force --timestamp --options runtime -s "$MACOS_SIGN_NAME" \
        --entitlements "$HERE/entitlements.plist" "$APP"
    codesign --verify --strict --verbose=2 "$APP"
fi

# CasparCG Template Push beside the client, when PUSH_BINARY names a build of
# caspar-push for this arch (packaging/push/).
if [ -n "${PUSH_BINARY:-}" ]; then
    SHORT_VERSION="$SHORT_VERSION" BUILD_NUMBER="${BUILD_NUMBER:-}" \
        "$HERE/../push/make-app.sh" "$ARCH" "$PUSH_BINARY" "$FOLDER" "$NOTICES"
fi

# Beside the app, as in the C++ dmg: the licence, the change log and a link to
# /Applications to drag onto.
for doc in LICENSE CHANGELOG CHANGES.md; do
    if [ -f "$ROOT/$doc" ]; then cp "$ROOT/$doc" "$FOLDER/"; else echo "note: no $doc at the repository root, left out of the dmg"; fi
done
cp "$NOTICES" "$FOLDER/THIRD-PARTY-NOTICES.txt"
ln -s /Applications "$FOLDER/Applications"

# Every file in the image with the commit's time (docs/reproducible-builds.md).
# The dmg itself still differs from run to run: hdiutil writes its own UUIDs
# and times, which it cannot be told. What is inside it is the same.
EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct 2>/dev/null || date +%s)}"
STAMP="$(date -u -r "$EPOCH" +%Y%m%d%H%M.%S)"
find "$FOLDER" -exec touch -h -t "$STAMP" {} +

DMG="$OUT/casparcg-client-v$VERSION-macos-$ARCH.dmg"
rm -f "$DMG"
if command -v hdiutil >/dev/null; then
    # Sized from the folder, not fixed: the C++ build's fixed 180 MB ran out
    # once the app outgrew it.
    APP_MB=$(du -sm "$FOLDER" | cut -f1)
    SIZE="$((APP_MB * 13 / 10 + 50))m"
    echo "App folder is ${APP_MB} MB; disk image $SIZE"
    hdiutil create -size "$SIZE" -volname "$NAME" -srcfolder "$FOLDER" -ov -format UDZO "$DMG"
    hdiutil verify "$DMG"
else
    echo "hdiutil not found: this needs macOS" >&2
    exit 1
fi

if [ -n "${APPLEID:-}" ]; then
    echo "Notarizing..."
    xcrun notarytool submit "$DMG" --wait --apple-id "$APPLEID" --password "$APPLEIDPASS" --team-id "$APPLEIDTEAM"
    xcrun stapler staple "$DMG"
fi

echo "$DMG"
