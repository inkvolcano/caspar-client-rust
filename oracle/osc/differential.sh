#!/bin/sh
# Builds oracle/osc/differential.cpp (oscpack's parser and stream, and the
# original src/Osc/OscSender.cpp) and runs caspar-osc's differential test
# against it.
#
#   oracle/osc/differential.sh /path/to/casparcg-client            # live: fresh random cases
#   BLESS=1 oracle/osc/differential.sh /path/to/casparcg-client    # rewrite the committed corpus
#
# Live mode takes CASPAR_OSC_DIFF_CASES (default 20000) and
# CASPAR_OSC_DIFF_SEED (default: from the clock; printed on failure).
# BLESS=1 rewrites crates/caspar-osc/tests/data/differential.{txt,golden}
# from the fixed seed, so the corpus is checked on every PR without C++.
# Needs qt6-base-dev. oscpack is found as in oracle/osc/build.sh.
set -eu
CLIENT="${1:?usage: oracle/osc/differential.sh /path/to/casparcg-client}"
PIN=0d6ec37812c74f9b7f8fa3527dc83636105f9d50
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT="$ROOT/target/oracle-osc-differential"
mkdir -p "$OUT"

if [ -f "$CLIENT/lib/oscpack/osc/OscReceivedElements.cpp" ]; then
    OSCPACK="$CLIENT/lib/oscpack"
elif [ -z "${OSCPACK:-}" ]; then
    OSCPACK="$OUT/oscpack"
    [ -d "$OSCPACK" ] || git clone -q https://github.com/CasparCG/oscpack "$OSCPACK"
    git -C "$OSCPACK" checkout -q "$PIN"
fi

QT="$(pkg-config --cflags --libs Qt6Core)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

"$MOC" "$CLIENT/src/Osc/OscSender.h" -o "$OUT/moc_OscSender.cpp"
g++ -std=c++17 -fPIC -O1 -w -DOSC_LIBRARY \
    -I"$CLIENT/src/Osc" -I"$OSCPACK" \
    "$ROOT/oracle/osc/differential.cpp" \
    "$CLIENT/src/Osc/OscSender.cpp" "$OUT/moc_OscSender.cpp" \
    "$OSCPACK/osc/OscReceivedElements.cpp" "$OSCPACK/osc/OscOutboundPacketStream.cpp" \
    "$OSCPACK/osc/OscTypes.cpp" "$OSCPACK/ip/IpEndpointName.cpp" \
    "$OSCPACK/ip/posix/UdpSocket.cpp" "$OSCPACK/ip/posix/NetworkingUtils.cpp" \
    $QT -o "$OUT/osc_differential"

export CASPAR_OSC_ORACLE="$OUT/osc_differential"
cd "$ROOT"
if [ "${BLESS:-}" = 1 ]; then
    CASPAR_OSC_DIFF_BLESS=1 cargo test -p caspar-osc --test differential -- --ignored bless --nocapture
    git -C "$CLIENT" rev-parse HEAD > crates/caspar-osc/tests/data/differential.ORIGINAL_COMMIT 2>/dev/null || true
else
    cargo test -p caspar-osc --test differential -- --ignored live --nocapture
fi
