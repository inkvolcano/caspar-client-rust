#!/usr/bin/env bash
# Template preview parity (item 222): every scenario of
# crates/caspar-preview/tests/template_view/scenarios.txt in Qt WebEngine
# (the C++ client's template transport) and in the Rust Preview panel with
# the system web view, then compare.py over the results.
#
#   oracle/template_view/compare.sh /path/to/casparcg-client [OUT_DIR]
#
# Linux only. Needs qt6-webengine-dev, libwebkit2gtk-4.1-dev, Xvfb,
# ImageMagick (import) and python3-pil. See docs/visual/template-preview.md.
set -euo pipefail

CLIENT="${1:?usage: oracle/template_view/compare.sh /path/to/casparcg-client [OUT_DIR]}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="${2:-$ROOT/target/template-parity}"
FIX="$ROOT/crates/caspar-preview/tests/template_view"

"$HERE/build.sh" "$CLIENT"
cargo build -q --manifest-path "$ROOT/Cargo.toml" -p caspar-preview --features webview --example template_parity

rm -rf "$OUT"
mkdir -p "$OUT/qt" "$OUT/rust" "$OUT/report"

DISPLAY_NUM="${TEMPLATE_PARITY_DISPLAY:-:97}"
Xvfb "$DISPLAY_NUM" -screen 0 1280x800x24 -nolisten tcp >/dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2>/dev/null || true' EXIT
sleep 1
export DISPLAY="$DISPLAY_NUM"
# Qt WebEngine as root in a container needs the sandbox off. WebKitGTK on a
# software X server draws nothing in compositing mode.
export QTWEBENGINE_DISABLE_SANDBOX=1 WEBKIT_DISABLE_COMPOSITING_MODE=1

for scenario in $(awk '$1 == "scenario" { print $2 }' "$FIX/scenarios.txt"); do
    "$ROOT/oracle/build/template_view" "$FIX/templates" "$FIX/scenarios.txt" "$scenario" "$OUT/qt" 2>/dev/null \
        || echo "Qt harness failed on $scenario"
    "$ROOT/target/debug/examples/template_parity" "$scenario" "$OUT/rust" 2>/dev/null \
        || echo "Rust harness failed on $scenario"
done

# The Qt results are the golden file tests/template_view.rs checks the
# panel's scripts against, without a web view.
GOLDEN="$ROOT/crates/caspar-preview/tests/golden/template_view"
mkdir -p "$GOLDEN"
rm -f "$GOLDEN"/*.json
cp "$OUT"/qt/*.json "$GOLDEN/"
cp "$ROOT/oracle/build/template_view.commit" "$GOLDEN/ORIGINAL_COMMIT"

python3 "$HERE/compare.py" "$OUT/qt" "$OUT/rust" "$OUT/report"
