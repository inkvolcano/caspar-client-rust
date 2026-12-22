#!/usr/bin/env bash
# Writes crates/qtcompat/tests/golden/network.golden: QNetworkReply::errorString()
# for every case of cases.txt, from Qt itself.
#
#   oracle/network/run.sh
#
# Needs qt6-base-dev (Qt 6.4.2 wrote the committed file) and python3 with cryptography.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
# Qt reads the real clock, so its certificates are this year's.
CERTS="$OUT/certs"
mkdir -p "$CERTS"
python3 "$HERE/make_certs.py" "$CERTS" "$(date +%Y)"
g++ -std=c++17 -fPIC -O1 "$HERE/probe.cpp" -o "$OUT/probe" $(pkg-config --cflags --libs Qt6Network Qt6Core)

python3 "$HERE/servers.py" "$HERE/cases.txt" "$CERTS" > "$OUT/servers.txt" &
SERVERS=$!
trap 'kill $SERVERS' EXIT
until grep -q '^ready$' "$OUT/servers.txt" 2>/dev/null; do sleep 0.1; done
mapfile -t ARGS < <(grep -v '^ready$' "$OUT/servers.txt" | tr ' ' '\n')

{
    echo "# QNetworkReply::errorString() and status per case; Qt $(pkg-config --modversion Qt6Network), oracle/network/run.sh"
    QT_QPA_PLATFORM=offscreen "$OUT/probe" "$CERTS/trusted-ca.crt" "${ARGS[@]}" 2>/dev/null
} > "$ROOT/crates/qtcompat/tests/golden/network.golden"
cat "$ROOT/crates/qtcompat/tests/golden/network.golden"
