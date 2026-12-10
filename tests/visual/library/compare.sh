#!/usr/bin/env bash
# Side-by-side (C++ | Rust | difference) images and a score per shot.
#
#   tests/visual/library/compare.sh <cpp-dir> <rust-dir> <out-dir>
#
# The score is the share of pixels whose colour differs by more than 10%
# (ImageMagick `compare -metric AE -fuzz 10%`). It is a guide for spotting
# changes between runs, not a pass mark: font rasterisers differ, so text
# alone gives a few percent.
set -euo pipefail
CPP="${1:?usage: compare.sh <cpp-dir> <rust-dir> <out-dir>}"
RUST="${2:?usage: compare.sh <cpp-dir> <rust-dir> <out-dir>}"
OUT="${3:?usage: compare.sh <cpp-dir> <rust-dir> <out-dir>}"
mkdir -p "$OUT"
printf '%-28s %8s\n' shot differs
for cpp in "$CPP"/*.png; do
    name=$(basename "$cpp" .png)
    rust="$RUST/$name.png"
    [ -f "$rust" ] || { printf '%-28s %8s\n' "$name" "no rust"; continue; }
    size=$(identify -format '%wx%h' "$cpp")
    # Same canvas for both, top-left anchored (the Rust window can be a
    # pixel off the requested size).
    convert "$rust" -background black -extent "$size" "$OUT/.rust.png"
    ae=$(compare -metric AE -fuzz 10% "$cpp" "$OUT/.rust.png" "$OUT/.diff.png" 2>&1 >/dev/null || true)
    total=$(( ${size%x*} * ${size#*x} ))
    pct=$(awk -v a="${ae%% *}" -v t="$total" 'BEGIN { printf "%.1f%%", 100 * a / t }')
    montage -font DejaVu-Sans -pointsize 12 -background '#202020' -fill white \
        -label 'C++' "$cpp" -label 'Rust' "$OUT/.rust.png" \
        -label 'difference' "$OUT/.diff.png" \
        -tile 3x1 -geometry +6+6 "$OUT/$name.png"
    printf '%-28s %8s\n' "$name" "$pct"
done
rm -f "$OUT/.rust.png" "$OUT/.diff.png"
