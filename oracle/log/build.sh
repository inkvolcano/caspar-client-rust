#!/bin/sh
# Runs the original client's log message handler (cut out of src/Shell/Main.cpp)
# and writes the golden files crates/caspar-log/tests/golden/ replays.
#
#   oracle/log/build.sh /path/to/casparcg-client
#
# Needs g++, pkg-config and qt6-base-dev. The time stamp and thread id of each
# line are masked in the golden files ([TIME] [THREAD]); the test checks their
# shape separately.
set -eu
client=${1:?usage: oracle/log/build.sh /path/to/casparcg-client}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
build="$root/target/oracle/log"
golden="$root/crates/caspar-log/tests/golden"
mkdir -p "$build" "$golden"

# messageHandler and the logKeepDays it reads, exactly as in Main.cpp.
awk '/^\/\/ Settings > Client logs kept/{on=1} /^void loadDatabase/{on=0} on' \
    "$client/src/Shell/Main.cpp" > "$build/handler.inc"
grep -q 'void messageHandler' "$build/handler.inc"

g++ -std=c++17 -fPIC -O1 -w $(pkg-config --cflags Qt6Core) -I"$build" -I"$client/src/Common" \
    "$here/oracle.cpp" $(pkg-config --libs Qt6Core) -o "$build/oracle"

mask() {
    sed -E 's/^\[[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]{3}\] \[[0-9a-f]+\] /[TIME] [THREAD] /'
}

for run in keep0 keep30 fatal; do
    home="$build/home-$run"
    rm -rf "$home"; mkdir -p "$home"
    case $run in
        keep0) keep=0; extra= ;;
        keep30) keep=30; extra= ;;
        fatal) keep=0; extra=fatal ;;
    esac
    status=0
    "$build/oracle" "$home" "$keep" $extra > "$build/$run.out" 2> "$build/$run.err" || status=$?
    {
        echo "exit: $status"
        cat "$build/$run.out"
        echo "--- file"
        mask < "$home/.CasparCG/Client/Logs/Client_$(date +%Y-%m-%d).log"
        echo "--- stderr"
        mask < "$build/$run.err" | grep -v "^Aborted"
    } > "$golden/$run.txt"
done
git -C "$client" rev-parse HEAD > "$golden/ORIGINAL_COMMIT" 2>/dev/null || true
echo "wrote $golden"
