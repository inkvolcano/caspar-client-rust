#!/bin/sh
# Builds oracle/osc/osc_oracle.cpp against the original client and oscpack, runs
# it, and rewrites crates/caspar-osc/tests/data/*.golden.
#
#   apt install qt6-base-dev
#   CLIENT=/path/to/casparcg-client OSCPACK=/path/to/oscpack oracle/osc/run.sh
#
# OSCPACK must be CasparCG/oscpack at the commit the client's lib/oscpack
# submodule pins (0d6ec37812c74f9b7f8fa3527dc83636105f9d50).
set -eu
: "${CLIENT:?set CLIENT to a casparcg-client checkout}"
: "${OSCPACK:?set OSCPACK to a CasparCG/oscpack checkout}"
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT=$(mktemp -d)
QT="$(pkg-config --cflags --libs Qt6Core)"
MOC=/usr/lib/qt6/libexec/moc

$MOC "$CLIENT/src/Osc/OscSender.h" -o "$OUT/moc_OscSender.cpp"
g++ -std=c++17 -fPIC -O1 -DOSC_LIBRARY \
    -I"$CLIENT/src/Osc" -I"$OSCPACK" \
    "$ROOT/oracle/osc/osc_oracle.cpp" \
    "$CLIENT/src/Osc/OscSender.cpp" "$OUT/moc_OscSender.cpp" \
    "$OSCPACK/osc/OscReceivedElements.cpp" "$OSCPACK/osc/OscOutboundPacketStream.cpp" \
    "$OSCPACK/osc/OscTypes.cpp" "$OSCPACK/ip/IpEndpointName.cpp" \
    "$OSCPACK/ip/posix/UdpSocket.cpp" "$OSCPACK/ip/posix/NetworkingUtils.cpp" \
    $QT -o "$OUT/osc_oracle"
"$OUT/osc_oracle" "$ROOT/crates/caspar-osc/tests/data/"
rm -rf "$OUT"
echo "golden files written to crates/caspar-osc/tests/data/"
