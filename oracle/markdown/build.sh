#!/usr/bin/env bash
# Build the release-notes Markdown oracle (item 328) and regenerate
# crates/caspar-common/tests/golden/markdown.golden from the files in
# crates/caspar-common/tests/markdown/ (real release bodies from
# casparcg-builds, the build 322 notes, the head of CHANGES.md, a server
# download text and one file with every construct).
#
#   oracle/markdown/build.sh [/path/to/casparcg-client]
#
# Qt's own setMarkdown, as UpdateDialog and ServerDownloadDialog call it; the
# checkout only records which commit those dialogs were read from. Pictures
# of each document go to oracle/markdown/build/pictures. Needs qt6-base-dev.
set -euo pipefail

CLIENT="${1:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
mkdir -p "$OUT/pictures"

g++ -std=c++17 -fPIC -O1 -w \
    $(pkg-config --cflags Qt6Widgets) \
    -o "$OUT/markdown_oracle" "$HERE/markdown_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets)

GOLDEN="$ROOT/crates/caspar-common/tests/golden"
CORPUS="$ROOT/crates/caspar-common/tests/markdown"
(cd "$CORPUS" && PICTURES="$OUT/pictures" QT_QPA_PLATFORM=offscreen \
    "$OUT/markdown_oracle" $(ls *.md | sort)) > "$GOLDEN/markdown.golden"
pkg-config --modversion Qt6Widgets > "$GOLDEN/markdown.QT_VERSION"
if [ -n "$CLIENT" ]; then
    git -C "$CLIENT" rev-parse HEAD > "$GOLDEN/markdown.ORIGINAL_COMMIT" 2>/dev/null || true
fi
echo "markdown.golden: $(wc -l < "$GOLDEN/markdown.golden") lines; pictures in $OUT/pictures"
