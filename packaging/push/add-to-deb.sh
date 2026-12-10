#!/usr/bin/env bash
# Put CasparCG Template Push into the client's deb tree, beside the client:
#
#   /usr/bin/casparcg-template-push
#
# Called by packaging/linux/make-deb.sh when PUSH_BINARY is set, before it
# works out Depends (dpkg-shlibdeps reads every binary under usr/bin).
#
#   packaging/push/add-to-deb.sh <binary> <package-root>
#
# No desktop file and no icon: the C++ tool had neither, and packaging parity
# (packaging/check-parity.py) holds the deb to the C++ one's single entry.
set -euo pipefail

BINARY="${1:?usage: add-to-deb.sh <binary> <package-root>}"
PKG="${2:?package root missing}"
[ -f "$BINARY" ] || { echo "no Template Push binary at $BINARY" >&2; exit 1; }

install -D -m 755 "$BINARY" "$PKG/usr/bin/casparcg-template-push"
strip --strip-unneeded "$PKG/usr/bin/casparcg-template-push"
echo "Template Push: /usr/bin/casparcg-template-push"
