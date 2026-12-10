#!/usr/bin/env bash
# Prints the releases.txt rows for a casparcg-client checkout (full history):
# the last build of each version of src/Core/Commands.
#
#   oracle/rundown_history/list-releases.sh <casparcg-client checkout>
set -euo pipefail
cd "${1:?usage: list-releases.sh <casparcg-client checkout>}"
git log --reverse --format="%H %ad" --date=short -- src/Common/Version.h.in |
while read -r commit date; do
    build=$(git show "$commit:src/Common/Version.h.in" 2>/dev/null |
            sed -n 's/^#define DEV_BUILD_ID "\([0-9]*\)".*/\1/p')
    [ -n "$build" ] || continue
    tree=$(git rev-parse "$commit:src/Core/Commands" | cut -c1-8)
    echo "$build  $commit  $date  $tree"
done | awk 'NR > 1 && previous != $4 { print last } { previous = $4; last = $0 } END { print last }'
