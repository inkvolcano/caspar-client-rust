#!/usr/bin/env bash
# Builds and runs every oracle against one checkout of the original client,
# regenerating the golden files in place. Unlike oracle/build.sh, it keeps going
# when an oracle fails and reports which ones did, so one broken oracle does
# not hide what the others say. Used by the nightly workflow
# (.github/workflows/oracle-nightly.yml); runs the same on a workstation. The
# checkout given is not changed: the oracles build a copy of it in
# target/oracle-client with nick's decided fixes applied (oracle/README.md).
#
#   tools/ci/run-oracles.sh /path/to/casparcg-client [summary.md]
#
# The result table is always written to target/oracle-logs/summary.md and,
# when given, appended to summary.md as well (e.g. $GITHUB_STEP_SUMMARY).
#
# Needs what each oracle needs (see oracle/README.md); on Ubuntu 24.04:
#   g++ pkg-config git python3 qt6-base-dev qt6-base-dev-tools qt6-base-private-dev qt6-5compat-dev
#   libqt6sql6-sqlite libboost-dev libboost-thread-dev libboost-chrono-dev
# The oracles that build the whole client with CMake (smoke, visual_*,
# settings_window, inspector_window) also need cmake ninja-build
# qt6-multimedia-dev qt6-websockets-dev libvlc-dev libvlccore-dev
# gstreamer1.0-plugins-base gstreamer1.0-plugins-good xvfb xdotool imagemagick
# faketime; set CMAKE_CXX_COMPILER_LAUNCHER=ccache so they share one compile.
# oracle/suites (the original's own test suites, see oracle.yml) and oracle/perf
# (timings, not golden files) are left out. oracle/db needs the checkout's full
# history. Rows that every oracle in CI runs, and the ignored tests they drive:
# docs/testing/oracle-tests.md.
set -uo pipefail

CLIENT="$(cd "${1:?usage: tools/ci/run-oracles.sh /path/to/casparcg-client [summary.md]}" && pwd)"
SUMMARY="${2:-/dev/null}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
LOGS="$ROOT/target/oracle-logs"
mkdir -p "$LOGS"

failed=()
rows=()

# The summary table and failed.txt (which golden-drift-issue.py reads); also
# written when the run stops early, so a stop is reported and not taken for
# "nothing drifted".
write_summary() {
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
}

# nick's "fix both" decisions (docs/decisions-for-nick.md): the golden files
# describe the C++ client with those fixes, so they go into a scratch copy of
# the checkout before any build. Idempotent, and a no-op once the C++ client
# has them upstream. When an edit no longer fits the C++ source, nothing is
# built: the goldens would describe the wrong client.
SCRATCH="$ROOT/target/oracle-client"
rm -rf "$SCRATCH"
mkdir -p "$SCRATCH"
# Every folder holding a CMakeCache.txt (build-oracle and the like, from
# earlier runs on the checkout itself) stays behind: its cache names the
# checkout's paths, and CMake refuses to configure the copy with it.
# --touch: every copied file is newer than any object built from an earlier
# copy (maybe of another checkout), so make and Ninja rebuild what changed
# instead of keeping the earlier client's objects; ccache keeps that cheap.
tar -C "$CLIENT" --exclude-tag-all=CMakeCache.txt -cf - . | tar -C "$SCRATCH" --touch -xf -
# The CMake oracles that build in this tree keep their folders between runs.
# One last configured for another source (the checkout itself, before the
# copy existed) would fail the same way, so it starts again empty. Folders
# configured on the copy, or on a source of their own under oracle/
# (clone_factory's and inspector_window's copies, text_render, bidi_text,
# lcd, emoji_fonts) are kept; anything else, including the default checkout
# at target/oracle/casparcg-client, starts again.
find "$ROOT/oracle" -name CMakeCache.txt -print 2>/dev/null | while read -r cache; do
    home="$(sed -n 's/^CMAKE_HOME_DIRECTORY:INTERNAL=//p' "$cache")"
    case "$home" in
        "$SCRATCH/src"|"$ROOT"/oracle/*) ;;
        *) echo "oracle build folder $(dirname "$cache") was configured for $home: starting it again"
           rm -rf "$(dirname "$cache")" ;;
    esac
done
if ! python3 "$ROOT/oracle/decided_fixes/apply.py" "$SCRATCH" > >(tee "$LOGS/decided_fixes.log") 2>&1; then
    rows+=("| \`decided_fixes\` | **failed** | 0 s |")
    failed+=("decided_fixes")
    echo "::error title=oracle decided_fixes failed::see $LOGS/decided_fixes.log"
    write_summary
    exit 1
fi
CLIENT="$SCRATCH"
export CASPARCG_CLIENT="$CLIENT"

# One oracle may take this long (ORACLE_TIMEOUT seconds, default an hour;
# the slowest, playout_window, takes about 40 minutes). A hung one (web's HTTP
# oracle on Qt 6.5.3, 2026-12-20) then fails by name instead of using up the
# job's time limit, and the oracles after it still run.
ORACLE_TIMEOUT="${ORACLE_TIMEOUT:-3600}"

run() {
    local name="$1"; shift
    local log="$LOGS/$name.log"
    local start=$SECONDS
    local status=0
    echo "::group::oracle $name"
    timeout --kill-after=30 "$ORACLE_TIMEOUT" "$@" > >(tee "$log") 2>&1 || status=$?
    if [ "$status" = 0 ]; then
        rows+=("| \`$name\` | ok | $((SECONDS - start)) s |")
    elif [ "$status" = 124 ] || [ "$status" = 137 ]; then
        rows+=("| \`$name\` | **timed out** | $((SECONDS - start)) s |")
        failed+=("$name")
        echo "::error title=oracle $name timed out::stopped after $ORACLE_TIMEOUT s; see $log"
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
    case "$name" in
        # Needs Qt WebEngine, and with qt6-webengine-dev installed the client's
        # CMake builds PreviewWidget against it, which the CMake oracles
        # (settings_window, tables, tooltips, ...) do not link: the nightly
        # leaves WebEngine out, so this one is listed as skipped there.
        template_view)
            if ! pkg-config --exists Qt6WebEngineWidgets; then
                rows+=("| \`$name\` | skipped (no Qt WebEngine) | 0 s |")
                continue
            fi
            run "$name" "$script" "$CLIENT" ;;
        # Also N fresh random call sequences live against the C++ manager
        # (crates/caspar-db/tests/differential.rs live_random_sequences).
        db_differential) run "$name" "$script" "$CLIENT" "${DB_DIFF_LIVE:-100}" ;;
        *) run "$name" "$script" "$CLIENT" ;;
    esac
done

# The oracles that predate the oracle/<name>/build.sh convention.
run common_rules "$ROOT/oracle/common_rules/run.sh"
run db_oracle "$ROOT/oracle/db_oracle.sh" "$CLIENT"
run gpi sh -c '"$1" "$2" > "$3"' sh "$ROOT/oracle/gpi/run.sh" "$CLIENT" "$ROOT/oracle/gpi/golden.txt"
# Builds oracle/build/gpi/differential_oracle, which the nightly tests run on
# fresh seeds (GPI_ORACLE).
run gpi_differential "$ROOT/oracle/gpi/differential.sh" "$CLIENT"
# Fresh random OSC packets through oscpack and the original OscSender
# (crates/caspar-osc/tests/differential.rs live); the committed corpus is
# checked on every PR without C++.
run osc_differential env CASPAR_OSC_DIFF_CASES="${OSC_DIFF_CASES:-5000}" \
    "$ROOT/oracle/osc/differential.sh" "$CLIENT"
# The smoke show played on the Rust client's own window, compared with the
# transcript oracle/smoke/build.sh just captured from the C++ one.
run smoke_rust "$ROOT/oracle/smoke/rust.sh"

write_summary

if [ ${#failed[@]} -gt 0 ]; then
    echo "oracles failed: ${failed[*]}" >&2
    exit 1
fi
echo "all oracles ran"
