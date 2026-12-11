#!/usr/bin/env bash
# The long soak, by hand: 8 hours unless told otherwise.
#
#   crates/caspar-soak/soak.sh            # 8 hours
#   crates/caspar-soak/soak.sh 12h        # any duration
#   crates/caspar-soak/soak.sh 8h --sample 30s
#
# Samples go to soak-<time>/samples.csv as they are taken, so a run can be
# watched (tail -f) or plotted while it goes; the verdict is written to
# soak-<time>/summary.md at the end. Exit status 1 means something grew.
set -euo pipefail

duration="${1:-8h}"
shift || true

root="$(cd "$(dirname "$0")/../.." && pwd)"
out="${SOAK_OUT:-$root/soak-$(date +%Y%m%d-%H%M%S)}"
mkdir -p "$out"

cargo build --release --locked -p caspar-soak --manifest-path "$root/Cargo.toml"
echo "Soaking for $duration; samples in $out/samples.csv"
# Frames over 50 ms, with the part that ran long (item 268).
export CASPARCG_FRAME_WATCHDOG_FILE="$out/long-frames.txt"
"$root/target/release/caspar-soak" \
  --duration "$duration" \
  --csv "$out/samples.csv" \
  --summary "$out/summary.md" \
  "$@" | tee "$out/run.log"
