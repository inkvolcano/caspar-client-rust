#!/usr/bin/env bash
# Builds text_render, the Qt side of the text rendering comparison
# (tests/visual/text/run.sh). Needs only Qt 6 (qt6-base-dev), cmake, ninja.
#
#   oracle/text_render/build.sh [build-dir]
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
BUILD="${1:-$HERE/../../target/visual/text/oracle}"
cmake -S "$HERE" -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release > /dev/null
cmake --build "$BUILD" > /dev/null
echo "$BUILD/text_render"
