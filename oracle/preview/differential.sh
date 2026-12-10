#!/usr/bin/env bash
# Differential check of caspar-preview against the original (work item 179).
#
#   oracle/preview/differential.sh /path/to/casparcg-client
#
# Builds oracle/build/preview_differential from the original's own headers,
# has the Rust test write its fixed-seed random cases, runs them through the
# oracle into crates/caspar-preview/tests/golden/differential.golden.gz, and
# then runs the test, plus a batch of fresh random cases straight against
# the oracle. More fresh cases:
#
#   CASPAR_PREVIEW_DIFF_ORACLE=oracle/build/preview_differential \
#   CASPAR_DIFF_CASES=20000 cargo test -p caspar-preview --test differential
#
# Needs Qt 6 development headers (Debian/Ubuntu: qt6-base-dev).
set -euo pipefail

CLIENT="${1:?usage: oracle/preview/differential.sh /path/to/casparcg-client}"
SRC="$(cd "$CLIENT/src" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/../build"
GOLDEN="$ROOT/crates/caspar-preview/tests/golden"
mkdir -p "$OUT" "$GOLDEN"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"

# -ffp-contract=off: no fused multiply-adds, so the filters round each step
# as Rust does.
g++ -std=c++17 -fPIC -O1 -ffp-contract=off -w \
    -I"$SRC/Common" -I"$QTINC" -I"$QTINC/QtCore" \
    -o "$OUT/preview_differential" "$HERE/differential.cpp" \
    $(pkg-config --libs Qt6Core)

# The test binary embeds the golden file, so one must exist to build it.
[ -s "$GOLDEN/differential.golden.gz" ] || : | gzip -9n > "$GOLDEN/differential.golden.gz"
CASES="$OUT/preview_differential.cases"
(cd "$ROOT" && CASPAR_DIFF_CASES_OUT="$CASES" \
    cargo test -q -p caspar-preview --test differential -- --ignored --exact write_cases)
QT_QPA_PLATFORM=offscreen "$OUT/preview_differential" < "$CASES" > "$OUT/differential.golden"
gzip -9n < "$OUT/differential.golden" > "$GOLDEN/differential.golden.gz"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT"
echo "wrote $(wc -l < "$OUT/differential.golden") cases to crates/caspar-preview/tests/golden/differential.golden.gz"

(cd "$ROOT" && CASPAR_PREVIEW_DIFF_ORACLE="$OUT/preview_differential" \
    cargo test -q -p caspar-preview --test differential)
