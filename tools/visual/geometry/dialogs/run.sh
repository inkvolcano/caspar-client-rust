#!/usr/bin/env bash
# Widget geometry differential for the dialogs (item 408): every dialog of
# the C++ client and of the Rust client, each widget's rect matched by kind
# and text, every rect off by more than 1 px reported.
#
#   tools/visual/geometry/dialogs/run.sh <casparcg-client checkout> [out-dir]
#
# Builds the two C++ harnesses (tests/visual/dialogs, tests/visual/settings;
# the client's libraries take ~25 min the first time), runs them beside the
# Rust examples with the geometry dumps on (GEOMETRY_OUT for the C++ half,
# CASPAR_GEOMETRY_DUMP for the Rust half), then compare.py. THEMES (default
# "Flat Curve Light") narrows the dialogs sweep; Settings runs in the
# fixture's theme (Flat). Writes <out>/report.md and <out>/report.json.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
client=$(cd "${1:?casparcg-client checkout}" && pwd)
out=$(realpath -m "${2:-$repo/target/visual/geometry-dialogs}")
mkdir -p "$out"
dialogs=$(bash "$repo/tests/visual/dialogs/build.sh" "$client" | tail -1)
settings=$(bash "$repo/tests/visual/settings/build.sh" "$client" | tail -1)
THEMES=${THEMES:-Flat Curve Light} SCALES=1 \
    bash "$repo/tests/visual/dialogs/capture.sh" "$dialogs" "$out/dialogs" >/dev/null
bash "$repo/tests/visual/settings/capture.sh" "$settings" "$out/settings" >/dev/null
report="$out/report.md"
: >"$report"
for theme in ${THEMES:-Flat Curve Light}; do
    python3 "$here/compare.py" "$out/dialogs/$theme-1/geometry/cpp" "$out/dialogs/$theme-1/geometry/rust" \
        --title "Dialogs, $theme, 100 %" --json "$out/dialogs-$theme.json" >>"$report"
    echo >>"$report"
done
python3 "$here/compare.py" "$out/settings/geometry/cpp" "$out/settings/geometry/rust" \
    --title "Settings and its dialogs, Flat, 100 %" --json "$out/settings.json" >>"$report"
echo "report in $report"
