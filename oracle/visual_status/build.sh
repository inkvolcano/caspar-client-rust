#!/usr/bin/env bash
# The C++ side of the status panels' visual parity (item 184): renders every
# fixture in tests/visual/status/fixtures with the original client's real
# panels and writes the pictures, and every text each panel shows with its
# rectangle, to tests/visual/status/golden/. A text or layout change in the
# original then shows as golden drift in the oracle nightly.
#
#   oracle/visual_status/build.sh /path/to/casparcg-client
#
# The Rust side and the side-by-side pictures in docs/visual/status/ come from
# tests/visual/status/run.sh, which this calls with VISUAL_STATUS_CPP_ONLY=1.
# Needs what that needs: cmake, ninja-build and the full client's build
# dependencies (see oracle/smoke/build.sh), plus xvfb and faketime. The C++
# build is cached in target/visual/cpp.
set -euo pipefail

CLIENT="${1:?usage: oracle/visual_status/build.sh /path/to/casparcg-client}"
HERE="$(cd "$(dirname "$0")" && pwd)"
VISUAL_STATUS_CPP_ONLY=1 exec "$HERE/../../tests/visual/status/run.sh" "$CLIENT"
