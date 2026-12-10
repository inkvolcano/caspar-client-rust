#!/usr/bin/env bash
# Builds and runs every oracle against one checkout of the original client,
# regenerating the golden files in place. Unlike oracle/build.sh, it keeps going
# when an oracle fails and reports which ones did, so one broken oracle does
# not hide what the others say. Used by the nightly workflow
# (.github/workflows/oracle-nightly.yml); runs the same on a workstation.
#
#   tools/ci/run-oracles.sh /path/to/casparcg-client [summary.md]
#
# The result table is always written to target/oracle-logs/summary.md and,
# when given, appended to summary.md as well (e.g. $GITHUB_STEP_SUMMARY).
#
# Needs what each oracle needs (see oracle/README.md); on Ubuntu 24.04:
#   g++ pkg-config git python3 qt6-base-dev qt6-base-dev-tools qt6-base-private-dev qt6-5compat-dev
#   libqt6sql6-sqlite libboost-dev libboost-thread-dev libboost-chrono-dev
# oracle/suites (the original's own test suites, see oracle.yml) and oracle/perf
# (timings, not golden files) are left out. oracle/db needs the checkout's full
# history.
set -uo pipefail

CLIENT="$(cd "${1:?usage: tools/ci/run-oracles.sh /path/to/casparcg-client [summary.md]}" && pwd)"
SUMMARY="${2:-/dev/null}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
LOGS="$ROOT/target/oracle-logs"
mkdir -p "$LOGS"
export CASPARCG_CLIENT="$CLIENT"

failed=()
rows=()

run() {
    local name="$1"; shift
    local log="$LOGS/$name.log"
    local start=$SECONDS
    echo "::group::oracle $name"
    if "$@" > >(tee "$log") 2>&1; then
        rows+=("| \`$name\` | ok | $((SECONDS - start)) s |")
    else
        rows+=("| \`$name\` | **failed** | $((SECONDS - start)) s |")
        failed+=("$name")
        echo "::error title=oracle $name failed::see $log"
    fi
    echo "::endgroup::"
}

run amcp+ndi env ORACLE_ROOT_ONLY=1 "$ROOT/oracle/build.sh" "$CLIENT"

for script in "$ROOT"/oracle/*/build.sh; do
    name="$(basename "$(dirname "$script")")"
    case "$name" in
        # The original's own test suites: their own workflow, oracle.yml.
        suites) continue ;;
        # Timings of the C++ on this machine, not a golden file: run it by hand
        # (docs/performance.md).
        perf) continue ;;
    esac
    run "$name" "$script" "$CLIENT"
done

# The oracles that predate the oracle/<name>/build.sh convention.
run common_rules "$ROOT/oracle/common_rules/run.sh"
run db_oracle "$ROOT/oracle/db_oracle.sh" "$CLIENT"
run gpi sh -c '"$1" "$2" > "$3"' sh "$ROOT/oracle/gpi/run.sh" "$CLIENT" "$ROOT/oracle/gpi/golden.txt"
# Builds oracle/build/gpi/differential_oracle, which the nightly tests run on
# fresh seeds (GPI_ORACLE).
run gpi_differential "$ROOT/oracle/gpi/differential.sh" "$CLIENT"

{
    echo "### Oracles against casparcg-client $(git -C "$CLIENT" rev-parse --short HEAD 2>/dev/null || echo '(unknown commit)')"
    echo
    echo "| Oracle | Result | Time |"
    echo "|---|---|---|"
    printf '%s\n' "${rows[@]}"
    echo
} > "$LOGS/summary.md"
cat "$LOGS/summary.md" >> "$SUMMARY"
# One failed oracle name per line; empty when all ran.
: > "$LOGS/failed.txt"
for name in "${failed[@]}"; do echo "$name" >> "$LOGS/failed.txt"; done

if [ ${#failed[@]} -gt 0 ]; then
    echo "oracles failed: ${failed[*]}" >&2
    exit 1
fi
echo "all oracles ran"
