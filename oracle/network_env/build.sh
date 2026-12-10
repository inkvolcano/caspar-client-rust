#!/usr/bin/env bash
# Network-environment oracle (work items 297 and 298).
#
#   oracle/network_env/build.sh
#
# Builds net_oracle.cpp against the distro's Qt 6 (which reads the system
# proxy through libproxy, as the Linux client packages do) and runs its
# `proxy` verb for every case in proxy_cases.txt, each with only that case's
# environment. Writes crates/qtcompat/tests/golden/proxy.txt, which
# crates/qtcompat/tests/proxy.rs holds qtcompat::proxy to.
#
# The `connect`, `lookup` and `get` verbs are for the hand checks written up
# in docs/network-environment.md (address order, 30 s per address, "[::1]",
# what goes through an HTTP proxy); they need real hosts and are not part of
# the golden file.
#
# Needs: apt install qt6-base-dev g++ python3. Takes a few seconds.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BUILD="$HERE/build"
mkdir -p "$BUILD"

g++ -std=c++17 -O1 -fPIC "$HERE/net_oracle.cpp" -o "$BUILD/net_oracle" \
    $(pkg-config --cflags --libs Qt6Core Qt6Network)

python3 "$HERE/run_proxy.py" "$BUILD/net_oracle" "$HERE/proxy_cases.txt" \
    > "$ROOT/crates/qtcompat/tests/golden/proxy.txt"
echo "wrote crates/qtcompat/tests/golden/proxy.txt"
