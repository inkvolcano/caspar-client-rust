#!/usr/bin/env bash
# Wire traffic on connect and at idle, C++ against Rust (item 413).
#
#   oracle/wire/build.sh /path/to/casparcg-client [scene ...]
#
# Builds the whole original client with CMake (as oracle/smoke/build.sh
# does) and target/release/caspar-client, then records both, side by side,
# in each scene of capture.py (default: idle autorefresh reconnect late; the
# first two take ten and a half minutes) and compares them with compare.py.
# Exits 1 when any scene differs; the transcripts and the comparison are in
# oracle/wire/build/<scene>/ and summary.txt beside them.
#
# Needs what oracle/smoke/build.sh needs, plus tcpdump and strace (tcpdump
# through `sudo -n` when not root). See docs/parity/wire-traffic.md.
set -uo pipefail

CLIENT="${1:?usage: oracle/wire/build.sh /path/to/casparcg-client [scene ...]}"
CLIENT="$(cd "$CLIENT" && pwd)"
shift
SCENES=("${@:-idle autorefresh reconnect late}")
read -r -a SCENES <<< "${SCENES[*]}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
BUILD="${BUILD:-$HERE/build}"
mkdir -p "$BUILD"

# CPP_BINARY: a C++ client already built from that checkout, to skip the
# CMake build.
CPP="${CPP_BINARY:-}"
if [ -z "$CPP" ]; then
    cmake -S "$CLIENT/src" -B "$BUILD/cpp" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_FLAGS=-w \
        > "$BUILD/cmake.log" || exit 1
    cmake --build "$BUILD/cpp" --target shell > "$BUILD/build.log" || exit 1
    CPP="$BUILD/cpp/Shell/casparcg-client"
fi
cargo build --release -p caspar-client --manifest-path "$ROOT/Cargo.toml" || exit 1
RUST="$ROOT/target/release/caspar-client"

# One display per client, so the two run at the same time.
XVFBS=()
trap 'kill "${XVFBS[@]}" 2> /dev/null || true' EXIT
for display in :87 :88; do
    Xvfb "$display" -screen 0 1600x1000x24 > /dev/null 2>&1 &
    XVFBS+=($!)
done
sleep 1

: > "$BUILD/summary.txt"
status=0
for scene in "${SCENES[@]}"; do
    DISPLAY=:87 python3 "$HERE/capture.py" "$CPP" "$scene" "$BUILD/$scene/cpp" &
    cpp=$!
    DISPLAY=:88 python3 "$HERE/capture.py" "$RUST" "$scene" "$BUILD/$scene/rust" &
    rust=$!
    wait $cpp; cpp_status=$?
    wait $rust; rust_status=$?
    if [ $cpp_status -ne 0 ] || [ $rust_status -ne 0 ]; then
        # A capture that never recorded is a setup problem, not a difference.
        status=1
        echo "$scene: NOT RECORDED (capture failed: C++ $cpp_status, Rust $rust_status)" | tee -a "$BUILD/summary.txt"
        continue
    fi
    python3 "$HERE/compare.py" transcript "$BUILD/$scene/cpp" > "$BUILD/$scene/cpp.transcript"
    python3 "$HERE/compare.py" transcript "$BUILD/$scene/rust" > "$BUILD/$scene/rust.transcript"
    if python3 "$HERE/compare.py" "$BUILD/$scene/cpp" "$BUILD/$scene/rust" > "$BUILD/$scene/compare.txt"; then
        echo "$scene: same" | tee -a "$BUILD/summary.txt"
    else
        status=1
        echo "$scene: DIFFERENT" | tee -a "$BUILD/summary.txt"
        sed 's/^/    /' "$BUILD/$scene/compare.txt" | tee -a "$BUILD/summary.txt"
    fi
done
exit $status
