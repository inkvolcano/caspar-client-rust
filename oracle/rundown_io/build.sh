#!/bin/sh
# Runs the original client's own open, save, auto-save and recovery functions
# (cut out of its sources unchanged) on crates/caspar-rundown-io/tests/scenario.txt
# and writes the golden file the crate's tests compare against.
#
#   oracle/rundown_io/build.sh /path/to/casparcg-client
#
# Needs g++, pkg-config, python3 and qt6-base-dev.
set -eu
client=${1:?usage: oracle/rundown_io/build.sh /path/to/casparcg-client}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
build="$root/target/oracle/rundown_io"
tests="$root/crates/caspar-rundown-io/tests"
mkdir -p "$build"

widgets="$client/src/Widgets"
{
    python3 "$here/extract.py" "$widgets/RundownVersionsDialog.cpp" \
        versionsKept RundownVersionsDialog::keepVersion
    python3 "$here/extract.py" "$widgets/Rundown/RundownTreeWidget.cpp" \
        RundownTreeWidget::openRundown RundownTreeWidget::saveRundown \
        RundownTreeWidget::openAutoSaveCopy RundownTreeWidget::checkForSave \
        RundownTreeWidget::autoSaveStemFor RundownTreeWidget::writeAutoSaveCopy
    python3 "$here/extract.py" "$widgets/Rundown/RundownWidget.cpp" \
        RundownWidget::autoSaveDirectory RundownWidget::autoSaveEnabled \
        RundownWidget::autoSaveMinutes RundownWidget::applyAutoSaveSettings \
        RundownWidget::pendingAutoSaves RundownWidget::autoSaveOriginalPath \
        RundownWidget::clearAutoSaves RundownWidget::autoSaveTick \
        RundownWidget::activeTreeWidget RundownWidget::deleteTabFromPane \
        RundownWidget::checkForSaveBeforeQuit RundownWidget::openRundown
    python3 "$here/extract.py" "$widgets/MainWindow.cpp" MainWindow::offerAutoSaveRecovery
} > "$build/original.inc"

g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Core) -I"$build" -I"$client/src/Common" \
    "$here/oracle.cpp" $(pkg-config --libs Qt6Core) -o "$build/oracle"

rm -rf "$build/work"
mkdir -p "$build/work"
LC_ALL=C.UTF-8 "$build/oracle" "$build/work" "$tests/scenario.txt" > "$tests/golden/scenario.txt"
git -C "$client" rev-parse HEAD > "$tests/golden/ORIGINAL_COMMIT" 2>/dev/null || true
pkg-config --modversion Qt6Core > "$tests/golden/QT_VERSION"
echo "wrote $tests/golden/scenario.txt"

# The names per operating system (names_oracle.cpp, item 221).
g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Core) -I"$client/src/Common" \
    "$here/names_oracle.cpp" $(pkg-config --libs Qt6Core) -o "$build/names_oracle"
LC_ALL=C.UTF-8 "$build/names_oracle" "$tests/names.txt" > "$tests/golden/names.txt"
echo "wrote $tests/golden/names.txt"
