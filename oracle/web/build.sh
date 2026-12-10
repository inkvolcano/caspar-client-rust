#!/usr/bin/env bash
# Oracles for crates/caspar-web. Compiles the original src/Web against Qt 6
# and regenerates the golden files under crates/caspar-web/tests/data/.
#
#   oracle/web/build.sh /path/to/casparcg-client
set -euo pipefail
CLIENT="${1:?usage: oracle/web/build.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/../build/web"
DATA="$ROOT/crates/caspar-web/tests/data"
mkdir -p "$OUT"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc

# QUrl / QUrlQuery as HttpRequest uses them
g++ -std=c++17 -fPIC -O1 -w "$HERE/web_url_oracle.cpp" -o "$OUT/web_url_oracle" $(pkg-config --cflags --libs Qt6Core)
python3 "$HERE/web_url_corpus.py" | "$OUT/web_url_oracle" > "$DATA/url_golden.txt"

# HttpRequest + QNetworkAccessManager on the wire
printf '#pragma once\n#define WEB_EXPORT\n' > "$OUT/Shared.h"
"$MOC" "$SRC/Web/HttpRequest.h" -o "$OUT/moc_HttpRequest.cpp"
"$MOC" "$SRC/Web/HttpResponseLog.h" -o "$OUT/moc_HttpResponseLog.cpp"
g++ -std=c++17 -fPIC -O1 -w -I"$OUT" -I"$SRC/Web" -include "$OUT/Shared.h" \
    "$HERE/web_http_oracle.cpp" "$SRC/Web/HttpRequest.cpp" "$SRC/Web/HttpResponseLog.cpp" \
    "$OUT/moc_HttpRequest.cpp" "$OUT/moc_HttpResponseLog.cpp" \
    -o "$OUT/web_http_oracle" $(pkg-config --cflags --libs Qt6Core Qt6Network)
LANG=C LC_ALL= LANGUAGE= QT_LOGGING_RULES='*.debug=false;*.warning=false' \
    "$OUT/web_http_oracle" "$DATA/http_scenarios.txt" > "$DATA/http_golden.txt"

git -C "$CLIENT" rev-parse HEAD > "$DATA/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$DATA/ORIGINAL_COMMIT"
echo "caspar-web golden files regenerated"
