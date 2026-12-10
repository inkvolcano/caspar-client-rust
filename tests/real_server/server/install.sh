#!/bin/sh
# Installs the official CasparCG Server 2.4.3 for Ubuntu 24.04 (its CEF
# package with it) and the media scanner 1.3.4, from the projects' own GitHub
# releases. The downloads are pinned by SHA-256. Run as root (or with sudo).
#
#   install.sh <scanner-dir>    the scanner goes to <scanner-dir>/scanner
set -eu
scanner_dir="$1"
release=https://github.com/CasparCG/server/releases/download/v2.4.3-stable
scanner=https://github.com/CasparCG/media-scanner/releases/download/v1.3.4/casparcg-scanner-v1.3.4-linux-x64.zip

downloads=$(mktemp -d)
cd "$downloads"
curl -fsSL -o server.deb "$release/casparcg-server-2.4_2.4.3.stable-noble1_amd64.deb"
curl -fsSL -o cef.deb "$release/casparcg-cef-117_117.2.5.gda4c36a%2B2-noble1.2_amd64.deb"
curl -fsSL -o scanner.zip "$scanner"
sha256sum -c <<SUMS
6a6a27449289453d184b3d2e6699df339849945222633db5369aca7987dfa48c  server.deb
fab0a1c30c2feff789ba69dbf86b3cac39dc6f9f156d2cac00234af342016039  cef.deb
e677920df7b0a5c9ccf2dfdc3974a6a512e9fd700978dc96eb2e6da1a828f296  scanner.zip
SUMS

apt-get update -qq
DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
  ./cef.deb ./server.deb xvfb xauth libgl1-mesa-dri ffmpeg unzip netcat-openbsd

mkdir -p "$scanner_dir"
unzip -q -o scanner.zip -d "$scanner_dir"
chmod +x "$scanner_dir/scanner"
