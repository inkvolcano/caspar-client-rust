#!/usr/bin/env bash
# Every scene of fixture.txt in the three themes at 100 % and 250 %, C++ and
# Rust (work item 379).
#
#   tests/visual/media/sweep.sh /path/to/casparcg-client
#
# Writes docs/visual/media/<Theme>-<scale>/ (side-by-side and difference
# pictures) and docs/visual/media/<Theme>-<scale>.md (the score table).
# THEMES="Flat" SCALES="1" SCENES="..." narrow the sweep; RUST_ONLY=1 reuses
# the C++ pictures in target/visual/media/cpp-<Theme>-<scale>.
set -euo pipefail
CLIENT="${1:?usage: tests/visual/media/sweep.sh /path/to/casparcg-client}"
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$ROOT"
for theme in ${THEMES:-Flat Curve Light}; do
    for scale in ${SCALES:-1 2.5}; do
        tag="$theme-${scale/./}"
        cpp="target/visual/media/cpp-$tag"
        if [ "${RUST_ONLY:-0}" != 1 ]; then
            SCALE=$scale oracle/visual_media/build.sh "$CLIENT" "$cpp" "$theme" > /dev/null
        fi
        THEME=$theme SCALE=$scale RUST="target/visual/media/rust-$tag" OUT="docs/visual/media/$tag" \
            tests/visual/media/run.sh "$cpp" > "docs/visual/media/$tag.md.tmp"
        # compare.py links media/NN.png; the pictures are in media/<tag>/.
        sed "s#](media/#]($tag/#" "docs/visual/media/$tag.md.tmp" > "docs/visual/media/$tag.md"
        rm "docs/visual/media/$tag.md.tmp"
        echo "$tag done"
    done
done
