#!/bin/sh
# Compile the original gpio-client.cpp with the scripted box and run it.
# Needs g++, boost (apt install libboost-dev libboost-thread-dev libboost-chrono-dev).
# Usage: oracle/gpi/run.sh /path/to/casparcg-client > oracle/gpi/golden.txt
set -e
src="${1:?path to a casparcg-client checkout}"
here="$(cd "$(dirname "$0")" && pwd)"
out="$here/../build"
mkdir -p "$out"
g++ -std=c++17 -O1 -I"$src/src/Gpi" "$here/gpi_oracle.cpp" "$src/src/Gpi/gpio-client.cpp" \
    -o "$out/gpi_oracle" -lboost_thread -lboost_chrono -lpthread -lutil
exec "$out/gpi_oracle"
