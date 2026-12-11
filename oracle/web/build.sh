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

# Differential check (item 178): random scenarios, Qt run three times
DIFF="$DATA/differential"
mkdir -p "$DIFF"
python3 "$HERE/web_http_random.py" 1500 178 > "$OUT/random_scenarios.txt"
for run in 1 2 3; do
    LANG=C LC_ALL= LANGUAGE= QT_LOGGING_RULES='*.debug=false;*.warning=false' WEB_ORACLE_SETTLE_MS=40 \
        "$OUT/web_http_oracle" "$OUT/random_scenarios.txt" > "$OUT/random_run$run.txt"
done
python3 "$HERE/web_http_variants.py" "$OUT/random_golden.txt" "$OUT/random_variants.txt" \
    "$OUT/random_run1.txt" "$OUT/random_run2.txt" "$OUT/random_run3.txt"
gzip -n -9 < "$OUT/random_scenarios.txt" > "$DIFF/scenarios.txt.gz"
gzip -n -9 < "$OUT/random_golden.txt" > "$DIFF/golden.txt.gz"
gzip -n -9 < "$OUT/random_variants.txt" > "$DIFF/variants.txt.gz"

# Authentication-heavy random run (item 364, mutation testing): replayed by
# the same differential test after the default run
AUTHDIR="$DATA/differential-auth"
mkdir -p "$AUTHDIR"
WEB_RANDOM_AUTH=1 python3 "$HERE/web_http_random.py" 800 363 > "$OUT/auth_scenarios.txt"
for run in 1 2 3; do
    LANG=C LC_ALL= LANGUAGE= QT_LOGGING_RULES='*.debug=false;*.warning=false' WEB_ORACLE_SETTLE_MS=40 \
        "$OUT/web_http_oracle" "$OUT/auth_scenarios.txt" > "$OUT/auth_run$run.txt"
done
python3 "$HERE/web_http_variants.py" "$OUT/auth_golden.txt" "$OUT/auth_variants.txt" \
    "$OUT/auth_run1.txt" "$OUT/auth_run2.txt" "$OUT/auth_run3.txt"
gzip -n -9 < "$OUT/auth_scenarios.txt" > "$AUTHDIR/scenarios.txt.gz"
gzip -n -9 < "$OUT/auth_golden.txt" > "$AUTHDIR/golden.txt.gz"
gzip -n -9 < "$OUT/auth_variants.txt" > "$AUTHDIR/variants.txt.gz"

# Hand-written credential-cache sequences (item 364, mutation testing)
CASES="$DATA/differential-auth-cases"
mkdir -p "$CASES"
python3 "$HERE/auth_cases.py" > "$CASES/scenarios.txt"
for run in 1 2 3 4 5; do
    LANG=C LC_ALL= LANGUAGE= QT_LOGGING_RULES='*.debug=false;*.warning=false' WEB_ORACLE_SETTLE_MS=40 \
        "$OUT/web_http_oracle" "$CASES/scenarios.txt" > "$OUT/cases_run$run.txt"
done
python3 "$HERE/web_http_variants.py" "$CASES/golden.txt" "$CASES/variants.txt" \
    "$OUT/cases_run1.txt" "$OUT/cases_run2.txt" "$OUT/cases_run3.txt" "$OUT/cases_run4.txt" "$OUT/cases_run5.txt"

# QLocale(name).name() for http::qlocale_name (item 364)
g++ -std=c++17 -fPIC -O1 -w "$HERE/locale_oracle.cpp" -o "$OUT/locale_oracle" $(pkg-config --cflags --libs Qt6Core)
"$OUT/locale_oracle" en nl de fr es it pt sv da nb no nn fi is pl cs sk sl hr sr hu ro bg el tr ru uk et lv lt \
    ja zh ko ar he hi th vi id ms ca eu gl cy ga af de_AT de-CH zh-Hans-CN zh_TW sr-Latn pt_PT en_GB es-419 \
    C POSIX nl_BE NL_nl de.UTF-8 sr@latin > "$DATA/locale_golden.txt"

git -C "$CLIENT" rev-parse HEAD > "$DATA/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$DATA/ORIGINAL_COMMIT"
echo "caspar-web golden files regenerated"
