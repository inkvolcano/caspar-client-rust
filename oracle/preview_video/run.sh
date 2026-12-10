#!/usr/bin/env bash
# Item 393: frames Qt Multimedia gives the C++ Preview panel for the test clips
# of crates/caspar-preview/tests/video_drawing.rs.
#
#   oracle/preview_video/run.sh [out-dir]
#
# Needs Qt 6 Multimedia (Debian/Ubuntu: qt6-multimedia-dev, which brings the
# FFmpeg media plugin) and ffmpeg. Prints one line per frame per clip.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="${1:-$HERE/../build/preview_video}"
mkdir -p "$OUT"

g++ -std=c++17 -fPIC -O1 -o "$OUT/probe" "$HERE/probe.cpp" \
    $(pkg-config --cflags --libs Qt6Core Qt6Gui Qt6Multimedia)

untagged="setparams=colorspace=unknown:color_primaries=unknown:color_trc=unknown"
make() { ffmpeg -hide_banner -loglevel error -y -f lavfi -i "$1" -frames:v 10 "${@:3}" "$OUT/$2"; }
make smptehdbars=size=1280x720:rate=25 hd-untagged.mpg -vf "$untagged" -c:v mpeg2video -q:v 2
make smptehdbars=size=720x576:rate=25 sd-untagged.mpg -vf "$untagged" -c:v mpeg2video -q:v 2
make smptehdbars=size=1920x1080:rate=25 hd-601.mpg -c:v mpeg2video -q:v 2 -colorspace smpte170m
make smptehdbars=size=720x576:rate=25 sd-709.mpg -c:v mpeg2video -q:v 2 -colorspace bt709
make testsrc2=size=1280x720:rate=25 hd-full.mov -vf "$untagged" -c:v mjpeg -q:v 2 -pix_fmt yuvj420p
make testsrc2=size=720x576:rate=25 sd-anamorphic.mpg -vf "setsar=64/45,$untagged" -c:v mpeg2video -q:v 2

for clip in hd-untagged.mpg sd-untagged.mpg hd-601.mpg sd-709.mpg hd-full.mov sd-anamorphic.mpg; do
    echo "== $clip"
    QT_MEDIA_BACKEND=ffmpeg QT_QPA_PLATFORM=offscreen timeout 30 "$OUT/probe" "$OUT/$clip" 2>/dev/null
done
