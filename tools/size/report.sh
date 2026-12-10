#!/usr/bin/env bash
# Sizes of a release build as the Linux packages ship it (item 370):
#
#   tools/size/report.sh <client-binary> <push-binary> [out.json]
#
# Prints, and writes as JSON with out.json, the client and Template Push
# binaries after `strip --strip-unneeded` (what make-deb.sh and
# make-appimage.sh ship), and the size of the .deb built from them by
# packaging/linux/make-deb.sh (with a placeholder notices file, which is a few
# hundred kB smaller than the real one). Sizes are in bytes.
#
# out.json is optional, for anyone who wants the figures as data; nothing in
# the repository reads it. The perf gates measure the binary themselves
# (caspar-perf-gates `size` workload, gate client_binary_mib). See
# docs/binary-size.md.
set -euo pipefail
# bc prints a decimal point; printf would read it by the locale.
export LC_ALL=C

CLIENT="${1:?usage: report.sh <client-binary> <push-binary> [out.json]}"
PUSH="${2:?push binary missing}"
OUT_JSON="${3:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

size_of() { stat -c %s "$1"; }

cp "$CLIENT" "$WORK/client" && strip --strip-unneeded "$WORK/client"
cp "$PUSH" "$WORK/push" && strip --strip-unneeded "$WORK/push"

VERSION=0.0.0
printf 'CasparCG Client v%s\n(placeholder for the size report)\n' "$VERSION" > "$WORK/notices.txt"
THIRD_PARTY_NOTICES="$WORK/notices.txt" PUSH_BINARY="$PUSH" \
    "$ROOT/packaging/linux/make-deb.sh" "$VERSION" "$CLIENT" "$WORK/deb" >/dev/null
DEB="$(ls "$WORK"/deb/*.deb)"

client=$(size_of "$WORK/client")
push=$(size_of "$WORK/push")
deb=$(size_of "$DEB")
printf '%-28s %12s %8s\n' "what" "bytes" "MiB"
for row in "client binary (stripped):$client" "template push (stripped):$push" "deb package:$deb"; do
    name="${row%%:*}"; bytes="${row##*:}"
    printf '%-28s %12d %8.1f\n' "$name" "$bytes" "$(echo "$bytes / 1048576" | bc -l)"
done
if [ -n "$OUT_JSON" ]; then
    printf '{"client_bytes": %d, "push_bytes": %d, "deb_bytes": %d}\n' "$client" "$push" "$deb" > "$OUT_JSON"
fi
