#!/usr/bin/env bash
# Build the control-states oracle (item 410) and regenerate
# crates/caspar-ui/tests/golden/control_states/<Theme>.golden and Qt's pictures.
#
#   oracle/control_states/build.sh /path/to/casparcg-client [png dir]
#
# Pass docs/visual/control-states/qt as the png dir to refresh the pictures
# in docs/visual/control-states.md.
#
# Needs qt6-base-dev (rcc from qt6-base-dev-tools); runs offscreen (Fusion, Qt 6.4 in CI).
set -euo pipefail

CLIENT="${1:?usage: build.sh /path/to/casparcg-client [png dir]}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
PNG="${2:-$(mktemp -d)}"
OUT="$HERE/build"
GOLDEN="$ROOT/crates/caspar-ui/tests/golden/control_states"
mkdir -p "$OUT" "$GOLDEN" "$PNG"

g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets Qt6Test) \
    -o "$OUT/states_oracle" "$HERE/states_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets Qt6Test)

# The client's images (check box ticks, arrows) as a binary resource.
# Widgets.qrc names some files the repository does not have (TriCaster
# images): keep the images that exist.
python3 - "$CLIENT/src/Widgets" "$OUT/Widgets.qrc" <<'PY'
import os, re, sys
src, out = sys.argv[1], sys.argv[2]
text = open(os.path.join(src, "Widgets.qrc")).read()
def keep(m):
    path = os.path.normpath(os.path.join(src, m.group(1)))
    if not m.group(1).startswith("Images/"):
        return ""
    return f'<file alias="{m.group(1)}">{path}</file>' if os.path.exists(path) else ""
text = re.sub(r"<file[^>]*>([^<]+)</file>", keep, text)
open(out, "w").write(text)
PY
/usr/lib/qt6/libexec/rcc -binary "$OUT/Widgets.qrc" -o "$OUT/Widgets.rcc"

export QT_QPA_PLATFORM=offscreen
for theme in Curve Flat Light; do
    "$OUT/states_oracle" "$CLIENT/src" "$theme" "$PNG" "$OUT/Widgets.rcc" > "$GOLDEN/$theme.golden" 2>/dev/null
done
pkg-config --modversion Qt6Widgets > "$GOLDEN/QT_VERSION"
git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/ORIGINAL_COMMIT" 2>/dev/null || true
echo "goldens in $GOLDEN, Qt pictures in $PNG"
