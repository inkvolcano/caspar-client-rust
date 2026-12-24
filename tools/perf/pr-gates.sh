#!/usr/bin/env bash
# Performance gates for a pull request (work item 189, docs/performance-gates.md).
#
#   tools/perf/pr-gates.sh <head-bin-dir> [<base-bin-dir>] <out-dir>
#
# Each bin dir holds perf-gates and caspar-client built in release mode from
# one commit. Base and head are run in turns (base, head, base, head) on the
# same machine, then compared. When a gate fails, the workloads behind it are
# run once more on both sides and everything is compared again, so one noisy
# round on a shared runner does not fail a pull request; a real regression
# fails both times. Needs a display: run it under xvfb-run on Linux.
#
# Environment: ROUNDS (5), OSC_SECONDS (10), IDLE_SECONDS (30), HEAD_COMMIT,
# BASE_COMMIT, ONLY (the workloads to run, comma separated; all of them). Exit status: 0 passed, 1 a gate failed, 2 an error.
set -euo pipefail

if [ $# -eq 2 ]; then
  head_bin=$1; base_bin=""; out=$2
elif [ $# -eq 3 ]; then
  head_bin=$1; base_bin=$2; out=$3
else
  echo "usage: $0 <head-bin-dir> [<base-bin-dir>] <out-dir>" >&2
  exit 2
fi
mkdir -p "$out"
rounds=${ROUNDS:-5}
common=(--rounds "$rounds" --osc-seconds "${OSC_SECONDS:-10}" --idle-seconds "${IDLE_SECONDS:-30}")

run() { # side bin-dir pass [only]
  local side=$1 bin=$2 pass=$3 only=${4:-${ONLY:-}}
  local commit_var
  if [ "$side" = head ]; then commit_var=${HEAD_COMMIT:-}; else commit_var=${BASE_COMMIT:-}; fi
  local args=(run --out "$out/$side-$pass.json" --label "$side" --commit "$commit_var"
              --client "$bin/caspar-client" "${common[@]}")
  if [ -n "$only" ]; then args+=(--only "$only"); fi
  echo "::group::$side, pass $pass${only:+ ($only)}"
  "$bin/perf-gates" "${args[@]}"
  echo "::endgroup::"
}

compare() { # summary-file -> exit status of compare
  local heads=() bases=()
  for f in "$out"/head-*.json; do heads+=(--head "$f"); done
  if [ -n "$base_bin" ]; then
    for f in "$out"/base-*.json; do bases+=(--base "$f"); done
  fi
  set +e
  "$head_bin/perf-gates" compare "${heads[@]}" "${bases[@]}" \
    --summary "$1" --failed-workloads "$out/failed.txt"
  local status=$?
  set -e
  return $status
}

for pass in 1 2; do
  if [ -n "$base_bin" ]; then run base "$base_bin" "$pass"; fi
  run head "$head_bin" "$pass"
done

if compare "$out/summary.md"; then
  exit 0
else
  status=$?
  if [ "$status" -ne 1 ]; then exit "$status"; fi
fi

failed=$(tr -d '\n' < "$out/failed.txt")
echo "Gates failed for: $failed. Running those once more on both sides to confirm."
if [ -n "$base_bin" ]; then run base "$base_bin" 3 "$failed"; fi
run head "$head_bin" 3 "$failed"
if compare "$out/summary.md"; then
  echo "Passed on the confirming run: the first failure was noise."
  exit 0
fi
exit 1
