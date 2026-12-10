#!/bin/sh
# The media the tests play, made with ffmpeg into $1/media:
#   AMB.mp4  4 s of 720p50 test pattern with a 1 kHz tone (200 frames)
#   CARD.png a red 1280x720 still
set -eu
media="$1/media"
mkdir -p "$media"
ffmpeg -loglevel error -y -f lavfi -i testsrc=size=1280x720:rate=50:duration=4 \
  -f lavfi -i sine=frequency=1000:duration=4 \
  -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest "$media/AMB.mp4"
ffmpeg -loglevel error -y -f lavfi -i color=c=red:size=1280x720 -frames:v 1 "$media/CARD.png"
