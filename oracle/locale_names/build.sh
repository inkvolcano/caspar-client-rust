#!/usr/bin/env bash
# Regenerates crates/caspar-web/src/qt_locales.rs from Qt (6.4.2 wrote the
# committed file); fails if caspar-web's rule no longer gives Qt's names.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
mkdir -p "$HERE/build"
g++ -std=c++17 -O1 -fPIC "$HERE/gen.cpp" -o "$HERE/build/gen" $(pkg-config --cflags --libs Qt6Core)
"$HERE/build/gen" > "$HERE/build/qt_locales.rs"
rustfmt --edition 2021 "$HERE/build/qt_locales.rs"
cp "$HERE/build/qt_locales.rs" "$ROOT/crates/caspar-web/src/qt_locales.rs"

# The cases: QLocale(raw).name() and QLocale::system().name() under
# LC_ALL/LC_MESSAGES/LANG/LANGUAGE, into caspar-web's golden file.
g++ -std=c++17 -O1 -fPIC "$HERE/system.cpp" -o "$HERE/build/system" $(pkg-config --cflags --libs Qt6Core)
GOLDEN="$ROOT/crates/caspar-web/tests/golden/locale_names.golden"
mkdir -p "$(dirname "$GOLDEN")"
python3 "$HERE/cases.py" | python3 "$HERE/run.py" "$HERE/build/system" > "$GOLDEN"
