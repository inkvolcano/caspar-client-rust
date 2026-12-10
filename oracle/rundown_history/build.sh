#!/usr/bin/env bash
# Rundown and preset files from older builds of the C++ client (work item 293).
#
#   oracle/rundown_history/build.sh <casparcg-client checkout, full history>
#
# For each release in releases.txt: takes that commit's src/, compiles
# history_oracle.cpp against its own Core/Commands (unmodified) and has it
# open crates/caspar-commands/tests/compat/rundowns/everything.xml (every item
# type with every property set, written by the current client) and save it as
# a rundown and as an exported preset. That is what an operator on that build
# would have on disk. Then the current client's build of the same program
# opens each file and saves it again: what the C++ client makes of an old file
# today. The files land in crates/caspar-rundown-io/tests/compat/<build>/;
# tests/compat.rs there holds the Rust client to the current C++ one, row by
# row and field by field.
#
# Needs qt6-base-dev, qt6-5compat-dev and libboost-dev, as oracle/commands.
# A few minutes: each release's commands are compiled once (cached in build/).
set -euo pipefail

CLIENT=$(cd "${1:?usage: oracle/rundown_history/build.sh <casparcg-client checkout>}" && pwd)
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BUILD="$HERE/build"
OUT="$ROOT/crates/caspar-rundown-io/tests/compat"
INPUT="$ROOT/crates/caspar-commands/tests/compat/rundowns/everything.xml"
mkdir -p "$BUILD" "$OUT"

QTINC="$(pkg-config --variable=includedir Qt6Core 2>/dev/null || echo /usr/include/x86_64-linux-gnu/qt6)"
MOC="$(pkg-config --variable=libexecdir Qt6Core 2>/dev/null || echo /usr/lib/qt6/libexec)/moc"
[ -x "$MOC" ] || MOC=/usr/lib/qt6/libexec/moc
export QT_QPA_PLATFORM=offscreen
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"

# Builds history_oracle from the src/ tree in $1 into $1/history_oracle.
compile() {
    local tree=$1 src=$1/src
    if [ -x "$tree/history_oracle" ] && [ "$tree/history_oracle" -nt "$HERE/history_oracle.cpp" ]; then
        return 0
    fi
    local flags=(-std=c++17 -fPIC -O1 -w
                 -DCASPAR_LIBRARY -DCOMMON_LIBRARY -DCORE_LIBRARY
                 -I"$src/Caspar" -I"$src/Common" -I"$src/Core" -I"$src"
                 -I"$QTINC" -I"$QTINC/QtCore" -I"$QTINC/QtGui" -I"$QTINC/QtWidgets"
                 -I"$QTINC/QtNetwork" -I"$QTINC/QtCore5Compat")
    if grep -q '"hardout"' "$src/Widgets/Rundown/RundownTreeWidget.cpp"; then
        flags+=(-DWRITES_HARD_OUT=1)
    else
        flags+=(-DWRITES_HARD_OUT=0)
    fi
    local sources=("$src"/Core/Commands/*.cpp)
    for f in Core/CloneGroupRegistry.cpp Core/Models/KeyValueModel.cpp Common/Xml.cpp \
             Caspar/AmcpDevice.cpp Caspar/CasparDevice.cpp Common/Timecode.cpp; do
        [ -f "$src/$f" ] && sources+=("$src/$f")
    done
    sources+=("$src"/Caspar/Models/*.cpp)
    mkdir -p "$tree/obj"
    for header in "$src"/Core/Commands/*.h "$src/Core/CloneGroupRegistry.h" \
                  "$src/Caspar/AmcpDevice.h" "$src/Caspar/CasparDevice.h"; do
        [ -f "$header" ] || continue
        if grep -q Q_OBJECT "$header"; then
            "$MOC" "$header" -o "$tree/obj/moc_$(basename "$header" .h).cpp"
            sources+=("$tree/obj/moc_$(basename "$header" .h).cpp")
        fi
    done
    printf '"%s"\n' "${flags[@]}" > "$tree/flags.rsp"
    local objects=()
    for source in "${sources[@]}"; do
        objects+=("$tree/obj/$(basename "$(dirname "$source")")_$(basename "$source" .cpp).o")
    done
    paste -d '\n' <(printf '%s\n' "${sources[@]}") <(printf '%s\n' "${objects[@]}") |
        tr '\n' '\0' | xargs -0 -n 2 -P "$(nproc)" sh -c '[ -f "$2" ] || g++ @"$0" -c "$1" -o "$2"' "$tree/flags.rsp"
    # A command that reaches for the rest of the client (the database, the
    # event bus) does so only when it plays, never when it reads or writes
    # itself, so what is left unresolved is never called here.
    g++ @"$tree/flags.rsp" -o "$tree/history_oracle" "$HERE/history_oracle.cpp" "${objects[@]}" \
        -lQt6Widgets -lQt6Gui -lQt6Core -lQt6Network -lQt6Core5Compat \
        -Wl,--unresolved-symbols=ignore-all
}

# The current client: opens every old file and saves it again.
CURRENT="$BUILD/current"
rm -rf "$CURRENT/src"
mkdir -p "$CURRENT"
git -C "$CLIENT" archive HEAD src | tar -x -C "$CURRENT"
compile "$CURRENT"

grep -v '^#' "$HERE/releases.txt" | while read -r build commit date tree; do
    [ -n "$build" ] || continue
    dir="$BUILD/$build"
    if [ ! -d "$dir/src" ]; then
        mkdir -p "$dir"
        git -C "$CLIENT" archive "$commit" src | tar -x -C "$dir"
    fi
    if ! compile "$dir" > "$dir/compile.log" 2>&1; then
        echo "build $build ($date): its commands do not compile at $commit (see $dir/compile.log); skipped"
        continue
    fi
    rm -rf "${OUT:?}/$build"
    mkdir -p "$OUT/$build"
    "$dir/history_oracle" write "$INPUT" "$OUT/$build/rundown.xml" "$OUT/$build/preset.xml"
    "$CURRENT/history_oracle" resave "$OUT/$build/rundown.xml" "$OUT/$build/rundown.saved.xml"
    "$CURRENT/history_oracle" resave "$OUT/$build/preset.xml" "$OUT/$build/preset.saved.xml"
    # Stored compressed: the files are large and alike (gzip -n: no name or
    # time in the header, so the same file compresses to the same bytes).
    for f in "$OUT/$build"/*.xml; do gzip -9nf "$f"; done
    printf '%s\n%s\n' "$commit" "$date" > "$OUT/$build/COMMIT"
    echo "build $build ($date): $(zcat "$OUT/$build/rundown.xml.gz" | grep -c '<type>') items"
done
# Named layouts: the first LayoutPreset.h (build 201, before the panel list
# came from PanelRegistry and gained iNews) and the current one, read by the
# current client. Saved in the database, not in files, so one text file.
layout() {
    local tree=$1
    g++ -std=c++17 -fPIC -O1 -w -I"$tree/src/Common" -I"$tree/src" \
        $(pkg-config --cflags Qt6Core) "$HERE/layout_preset.cpp" \
        $(pkg-config --libs Qt6Core) -o "$tree/layout_preset"
}
LAYOUT_OLD="$BUILD/layout-201"
if [ ! -d "$LAYOUT_OLD/src" ]; then
    mkdir -p "$LAYOUT_OLD"
    git -C "$CLIENT" archive 0c63e1a06f84690c42252c6d7246ec9846570035 src | tar -x -C "$LAYOUT_OLD"
fi
layout "$LAYOUT_OLD"
layout "$CURRENT"
{
    echo "# Written by oracle/rundown_history/build.sh: build, scope, the layout that build saved,"
    echo "# and what the current C++ client's LayoutPreset::deserialise makes of it."
    for build in 201 current; do
        tree=$LAYOUT_OLD
        [ "$build" = current ] && tree=$CURRENT
        "$tree/layout_preset" write | "$CURRENT/layout_preset" read | sed "s/^/$build\t/"
    done
} > "$OUT/layout-presets.txt"

git -C "$CLIENT" rev-parse HEAD > "$OUT/ORIGINAL_COMMIT"
