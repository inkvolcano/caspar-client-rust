#!/bin/sh
# Installs an official CasparCG Server for Ubuntu 24.04 and the media scanner
# 1.3.4, from the projects' own GitHub releases (pinned by SHA-256), or for
# 2.3 Ubuntu's own package. Run as root (or with sudo).
#
#   install.sh <scanner-dir> [version]    version: 2.3, 2.4 (default) or 2.5
#
# The scanner goes to <scanner-dir>/scanner. start.sh starts the version
# named in CASPAR_SERVER_VERSION.
#
# - 2.4: v2.4.3-stable, `casparcg-server-2.4`, with CEF 117 (HTML templates).
# - 2.5: v2.5.0-stable, `casparcg-server-2.5`, with CEF 142.
# - 2.3: the 2.3 LTS line has no Linux package on its GitHub release, so this
#   is Ubuntu's casparcg-server 2.3.3+dfsg (`casparcg`): built without CEF,
#   and unable to open any clip on Ubuntu 24.04 (see common::plays_clips in
#   the tests).
set -eu
scanner_dir="$1"
version="${2:-2.4}"
scanner=https://github.com/CasparCG/media-scanner/releases/download/v1.3.4/casparcg-scanner-v1.3.4-linux-x64.zip

downloads=$(mktemp -d)
cd "$downloads"
curl -fsSL -o scanner.zip "$scanner"
echo "e677920df7b0a5c9ccf2dfdc3974a6a512e9fd700978dc96eb2e6da1a828f296  scanner.zip" | sha256sum -c

case "$version" in
  2.3)
    packages="casparcg-server"
    ;;
  2.4)
    release=https://github.com/CasparCG/server/releases/download/v2.4.3-stable
    curl -fsSL -o server.deb "$release/casparcg-server-2.4_2.4.3.stable-noble1_amd64.deb"
    curl -fsSL -o cef.deb "$release/casparcg-cef-117_117.2.5.gda4c36a%2B2-noble1.2_amd64.deb"
    sha256sum -c <<SUMS
6a6a27449289453d184b3d2e6699df339849945222633db5369aca7987dfa48c  server.deb
fab0a1c30c2feff789ba69dbf86b3cac39dc6f9f156d2cac00234af342016039  cef.deb
SUMS
    packages="./cef.deb ./server.deb"
    ;;
  2.5)
    release=https://github.com/CasparCG/server/releases/download/v2.5.0-stable
    curl -fsSL -o server.deb "$release/casparcg-server-2.5_2.5.0.stable-noble1_amd64.deb"
    curl -fsSL -o cef.deb "$release/casparcg-cef-142_142.0.17.g60aac24%2B2-noble1_amd64.deb"
    sha256sum -c <<SUMS
3e30fb9da8f096cdcf6857f2f51e64295548ae524c2a750fee575ea1d84ce86d  server.deb
052cdd35dfdadc28aeee7deb34f3adabda87674269e2b84dcb44a40f0e9c3d52  cef.deb
SUMS
    packages="./cef.deb ./server.deb"
    ;;
  *)
    echo "unknown server version '$version' (2.3, 2.4 or 2.5)" >&2
    exit 2
    ;;
esac

apt-get update -qq
# shellcheck disable=SC2086 # the package list is meant to split
DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
  $packages xvfb xauth libgl1-mesa-dri ffmpeg unzip netcat-openbsd

mkdir -p "$scanner_dir"
unzip -q -o scanner.zip -d "$scanner_dir"
chmod +x "$scanner_dir/scanner"
