#!/bin/sh
# Builds oracle/osc/osc_oracle.cpp against the original client and oscpack, runs
# it, and rewrites crates/caspar-osc/tests/data/*.golden.
#
#   oracle/osc/build.sh /path/to/casparcg-client
#
# Needs qt6-base-dev. oscpack is taken from the checkout's lib/oscpack
# submodule when it is populated, else from $OSCPACK, else cloned into a
# temporary folder at the commit the client pins.
set -eu
CLIENT="${1:?usage: oracle/osc/build.sh /path/to/casparcg-client}"
PIN=0d6ec37812c74f9b7f8fa3527dc83636105f9d50
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT=$(mktemp -d)
trap 'rm -rf "$OUT"' EXIT

if [ -f "$CLIENT/lib/oscpack/osc/OscReceivedElements.cpp" ]; then
    OSCPACK="$CLIENT/lib/oscpack"
elif [ -z "${OSCPACK:-}" ]; then
    OSCPACK="$OUT/oscpack"
    git clone -q https://github.com/CasparCG/oscpack "$OSCPACK"
    git -C "$OSCPACK" checkout -q "$PIN"
fi

QT="$(pkg-config --cflags --libs Qt6Core)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

"$MOC" "$CLIENT/src/Osc/OscSender.h" -o "$OUT/moc_OscSender.cpp"
g++ -std=c++17 -fPIC -O1 -w -DOSC_LIBRARY \
    -I"$CLIENT/src/Osc" -I"$OSCPACK" \
    "$ROOT/oracle/osc/osc_oracle.cpp" \
    "$CLIENT/src/Osc/OscSender.cpp" "$OUT/moc_OscSender.cpp" \
    "$OSCPACK/osc/OscReceivedElements.cpp" "$OSCPACK/osc/OscOutboundPacketStream.cpp" \
    "$OSCPACK/osc/OscTypes.cpp" "$OSCPACK/ip/IpEndpointName.cpp" \
    "$OSCPACK/ip/posix/UdpSocket.cpp" "$OSCPACK/ip/posix/NetworkingUtils.cpp" \
    $QT -o "$OUT/osc_oracle"
"$OUT/osc_oracle" "$ROOT/crates/caspar-osc/tests/data/"
git -C "$CLIENT" rev-parse HEAD > "$ROOT/crates/caspar-osc/tests/data/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$ROOT/crates/caspar-osc/tests/data/ORIGINAL_COMMIT"
echo "caspar-osc golden files written to crates/caspar-osc/tests/data/"
