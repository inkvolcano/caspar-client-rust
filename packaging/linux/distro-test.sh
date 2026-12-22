#!/usr/bin/env bash
# Install a Linux package on the distribution this runs on, the way a venue
# would, and start it: the check behind the linux-distros workflow.
#
#   packaging/linux/distro-test.sh deb      <casparcg-client-…-linux-amd64.deb>
#   packaging/linux/distro-test.sh appimage <casparcg-client-…-linux-x86_64.AppImage>
#   packaging/linux/distro-test.sh appimage-too-old <….AppImage>
#
# Runs as root in a fresh container (apt or dnf). It
#
#   1. installs the deb with apt (so a wrong Depends fails here), or the
#      AppImage's runtime packages as packaging/linux/appimage-runtime.txt lists them;
#   2. checks every library the binary links resolves (ldd), and that the
#      libraries the window and sound open at run time (dlopen, which no
#      linker sees) are installed;
#   3. runs --version;
#   4. starts the client under Xvfb with an empty home folder for
#      SMOKE_SECONDS (default 10), and requires that it is still running then,
#      that its main window is mapped, and that its log has no panic.
#
# Prints what it found and exits non-zero on the first failure.
set -euo pipefail

KIND="${1:?usage: distro-test.sh deb|appimage|appimage-too-old <file>}"
FILE="$(readlink -f "${2:?package missing}")"
SECONDS_UP="${SMOKE_SECONDS:-10}"
[ -f "$FILE" ] || { echo "no package at $FILE" >&2; exit 1; }

. /etc/os-release
echo "== $PRETTY_NAME, glibc $(ldd --version | head -1 | grep -o '[0-9.]*$')"

fail() { echo "FAIL: $*" >&2; exit 1; }

# Libraries the client opens with dlopen: winit (X11 and its extensions,
# xkbcommon, Wayland) and glutin (EGL and GLX). The NDI Runtime is
# loaded too, but only when installed, so it is not required.
DLOPENED="libEGL.so.1 libGL.so.1 libX11.so.6 libX11-xcb.so.1 libXcursor.so.1 libXrandr.so.2 libXi.so.6 libxkbcommon.so.0 libxkbcommon-x11.so.0"
WAYLAND="libwayland-client.so.0 libwayland-egl.so.1"

# A distribution older than the binary's glibc floor: the AppImage must
# refuse with its own sentence, not the loader's error.
if [ "$KIND" = appimage-too-old ]; then
  WORK="$(mktemp -d)"
  (cd "$WORK" && "$FILE" --appimage-extract >/dev/null)
  set +e
  OUT="$("$WORK/squashfs-root/AppRun" --version 2>&1)"
  status=$?
  set -e
  echo "$OUT"
  [ "$status" -eq 1 ] && grep -q "needs glibc" <<<"$OUT" || fail "expected the glibc message and exit 1, got $status"
  echo "== PASS: appimage refuses on $PRETTY_NAME"
  exit 0
fi

case "$KIND:$ID" in
  deb:ubuntu | deb:debian)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -q >/dev/null
    # Only the test's own tools, without Recommends, so the package's Depends
    # alone have to be enough.
    apt-get install -y -q --no-install-recommends xvfb x11-utils >/dev/null
    apt-get install -y -q --no-install-recommends "$FILE"
    BIN=/usr/bin/casparcg-client
    dpkg-query -W -f='Depends: ${Depends}\n' casparcg-client
    ;;
  appimage:fedora | appimage:almalinux | appimage:rocky | appimage:rhel | appimage:centos)
    # What packaging/README.md tells a Fedora user to install.
    dnf install -y -q --setopt=install_weak_deps=False /usr/bin/Xvfb /usr/bin/xwininfo \
      $(sed -n 's/^#dnf: //p' "$(dirname "$0")/appimage-runtime.txt") >/dev/null
    ;;
  appimage:ubuntu | appimage:debian)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -q >/dev/null
    pkgs=$(sed -n 's/^#apt: //p' "$(dirname "$0")/appimage-runtime.txt")
    if apt-cache show libasound2t64 >/dev/null 2>&1; then
      pkgs=$(printf '%s\n' "$pkgs" | sed 's/\blibasound2\b/libasound2t64/')
    fi
    apt-get install -y -q --no-install-recommends xvfb x11-utils $pkgs >/dev/null
    ;;
  *) fail "don't know how to test a $KIND on $ID" ;;
esac

if [ "$KIND" = appimage ]; then
  # No FUSE in a container: unpack it and run what AppRun runs. The AppRun
  # itself is run too (for --version), since it is what a user starts.
  WORK="$(mktemp -d)"
  (cd "$WORK" && "$FILE" --appimage-extract >/dev/null)
  BIN="$WORK/squashfs-root/AppRun"
  ELF="$WORK/squashfs-root/usr/bin/casparcg-client"
else
  ELF="$BIN"
fi

if command -v objdump >/dev/null; then
  echo "== glibc the binary needs: $(objdump -T "$ELF" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)"
fi

echo "== linked libraries"
if ldd "$ELF" | grep -E 'not found|version .* not found'; then
  fail "libraries missing (above)"
fi

echo "== libraries opened at run time"
# Read the cache once: `ldconfig -p | grep -q` under pipefail fails whenever
# grep stops reading early.
CACHE="$(ldconfig -p)"
missing=""
for lib in $DLOPENED; do
  grep -q "^[[:space:]]$lib " <<<"$CACHE" || missing="$missing $lib"
done
[ -z "$missing" ] || fail "not installed:$missing"
for lib in $WAYLAND; do
  grep -q "^[[:space:]]$lib " <<<"$CACHE" || echo "note: $lib not installed (only needed on Wayland)"
done

echo "== --version"
"$BIN" --version

echo "== start under Xvfb for $SECONDS_UP s"
export HOME="$(mktemp -d)"
LOG="$HOME/client.log"
# -displayfd: Xvfb picks a free display and says which, so containers that
# share a network namespace don't fight over :99.
Xvfb -displayfd 3 -screen 0 1280x800x24 -nolisten tcp 3>"$HOME/display" >/dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2>/dev/null || true' EXIT
for _ in $(seq 100); do [ -s "$HOME/display" ] && break; sleep 0.1; done
[ -s "$HOME/display" ] || fail "Xvfb did not start"
export DISPLAY=":$(head -n1 "$HOME/display")"
"$BIN" >"$LOG" 2>&1 &
CLIENT=$!
sleep "$SECONDS_UP"
if ! kill -0 "$CLIENT" 2>/dev/null; then
  wait "$CLIENT" && status=0 || status=$?
  cat "$LOG"
  fail "client exited with $status within $SECONDS_UP s"
fi
WINDOWS="$(xwininfo -root -tree)"
kill "$CLIENT"; wait "$CLIENT" 2>/dev/null || true
if grep -E 'panicked|\[F\]' "$LOG"; then
  fail "client log shows a panic (above)"
fi
grep -q '"CasparCG Client' <<<"$WINDOWS" || {
  echo "$WINDOWS"; cat "$LOG"; fail "no CasparCG Client window was mapped"; }
grep -m1 '"CasparCG Client' <<<"$WINDOWS"
echo "== PASS: $KIND on $PRETTY_NAME"
