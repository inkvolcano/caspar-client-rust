#!/usr/bin/env bash
# Regenerate the release-notes golden files from the original tools/release-notes.py.
#
#   oracle/release_notes/build.sh /path/to/casparcg-client
#
# Needs python3 and git. The checkout needs enough history to reach build 318
# (git fetch --depth=200 is plenty); with less, the real-history case is skipped
# and the committed one is kept.
#
# Two kinds of case, both in crates/caspar-docs/tests/golden/release_notes/:
#   synthetic-*.diff  hand-written diffs for the edges (moved sections, rules,
#                     blank lines, CRLF, Unicode whitespace); committed as is.
#   real-<N>.diff     the original's CHANGES.md diff since build N, taken here
#                     from the checkout exactly as release-notes.py takes it.
set -euo pipefail

CLIENT="${1:?usage: oracle/release_notes/build.sh /path/to/casparcg-client}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
CASES="$ROOT/crates/caspar-docs/tests/golden/release_notes"

for build in 318; do
    base=""
    marker="DEV_BUILD_ID \"$build\""
    for commit in $(git -C "$CLIENT" log --format=%H -S "$marker" -- src/Common/Version.h.in); do
        if git -C "$CLIENT" show "$commit^:src/Common/Version.h.in" 2>/dev/null | grep -qF "$marker" &&
           ! git -C "$CLIENT" show "$commit:src/Common/Version.h.in" | grep -qF "$marker"; then
            base="$commit^"
            break
        fi
    done
    if [ -z "$base" ]; then
        echo "build $build not found in $CLIENT's history; keeping real-$build.diff" >&2
        continue
    fi
    git -C "$CLIENT" diff -U1000000 "$base" HEAD -- CHANGES.md > "$CASES/real-$build.diff"
done

python3 "$HERE/oracle.py" "$CLIENT" "$CASES"

# The replay must give what the original gives end to end, from its own git.
for build in 318; do
    [ -f "$CASES/real-$build.golden" ] || continue
    if ! diff <(python3 "$CLIENT/tools/release-notes.py" --since-build "$build") \
              <(cat "$CASES/real-$build.golden"; [ -s "$CASES/real-$build.golden" ] && echo) > /dev/null; then
        echo "real-$build: the replay differs from release-notes.py run on the checkout" >&2
        exit 1
    fi
done
git -C "$CLIENT" rev-parse HEAD > "$CASES/ORIGINAL_COMMIT" 2>/dev/null || echo unknown > "$CASES/ORIGINAL_COMMIT"
