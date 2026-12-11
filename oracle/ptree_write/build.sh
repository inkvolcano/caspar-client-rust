#!/usr/bin/env bash
# Writes crates/caspar-commands/tests/golden/ptree_write.golden from Boost.
#
#   oracle/ptree_write/build.sh
#
# Needs libboost-dev (1.83 wrote the committed file) and qt6-base-dev.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
mkdir -p "$HERE/build"
g++ -std=c++17 -O1 -fPIC "$HERE/ptree_write_oracle.cpp" -o "$HERE/build/ptree_write_oracle" \
    $(pkg-config --cflags --libs Qt6Core)
G="$ROOT/crates/caspar-commands/tests/golden"
"$HERE/build/ptree_write_oracle" "$G/ptree.cases" "$G/ptree_write.cases" > "$G/ptree_write.golden"
