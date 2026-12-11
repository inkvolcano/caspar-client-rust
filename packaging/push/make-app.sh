#!/usr/bin/env bash
# Build "CasparCG Template Push.app" into a folder, for the client's dmg to
# carry beside "CasparCG Client.app".
#
# Called by packaging/macos/package.sh when PUSH_BINARY is set, after it has
# parsed the version (SHORT_VERSION, BUILD_NUMBER) and before it makes the dmg.
#
#   packaging/push/make-app.sh <arch> <binary> <folder> [notices]
#
# notices is THIRD-PARTY-NOTICES.txt (packaging/notices/generate.sh, which
# covers Template Push's crates too); it goes into the bundle's Resources, as
# the client's does, so the app carries its notices when dragged out alone.
#
# The executable inside is "CasparCG Template Push", the C++ target's
# OUTPUT_NAME. Signed with MACOS_SIGN_NAME when that is set, as the client is;
# the tool only makes outbound HTTP(S) requests, so it takes no entitlements.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ARCH="${1:?usage: make-app.sh <arch> <binary> <folder>}"
BINARY="${2:?binary missing}"
FOLDER="${3:?folder missing}"
NOTICES="${4:-}"
: "${SHORT_VERSION:?SHORT_VERSION not set; call from package.sh}"
[ -f "$BINARY" ] || { echo "no Template Push binary at $BINARY" >&2; exit 1; }

if command -v lipo >/dev/null; then
    lipo "$BINARY" -verify_arch "$ARCH" || { echo "$BINARY is not $ARCH" >&2; exit 1; }
fi

NAME="CasparCG Template Push"
APP="$FOLDER/$NAME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BINARY" "$APP/Contents/MacOS/$NAME"
chmod 755 "$APP/Contents/MacOS/$NAME"
# As package.sh strips the client: debug map and local symbols out, before
# codesign.
strip -S -x "$APP/Contents/MacOS/$NAME"
printf 'APPL????' > "$APP/Contents/PkgInfo"
if [ -n "$NOTICES" ]; then
    cp "$NOTICES" "$APP/Contents/Resources/THIRD-PARTY-NOTICES.txt"
fi
sed -e "s/@SHORT_VERSION@/$SHORT_VERSION/" \
    -e "s/@BUNDLE_VERSION@/${BUILD_NUMBER:-$SHORT_VERSION}/" \
    -e "s/@MINIMUM_SYSTEM_VERSION@/${MACOS_MINIMUM_SYSTEM_VERSION:-11.0}/" \
    "$HERE/Info.plist.in" > "$APP/Contents/Info.plist"
if command -v plutil >/dev/null; then
    plutil -lint "$APP/Contents/Info.plist"
fi

if [ -n "${MACOS_SIGN_NAME:-}" ]; then
    echo "Signing Template Push..."
    codesign --force --timestamp --options runtime -s "$MACOS_SIGN_NAME" "$APP"
    codesign --verify --strict --verbose=2 "$APP"
fi
echo "Template Push: $APP"
