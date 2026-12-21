#!/bin/sh
# The media the tests play, made with ffmpeg into $1/media:
#   AMB.mp4  4 s of 720p50 test pattern with a 1 kHz tone (200 frames)
#   CARD.png a red 1280x720 still
#   CORNERS.png   a 1280x720 still, a colour in each quarter (transforms.rs)
#   QUARTERS.mp4  the same as a 20 s clip with a 1 kHz tone
#   TALL.png      1280x7200, one colour, for the image scroller
set -eu
media="$1/media"
mkdir -p "$media"
ffmpeg -loglevel error -y -f lavfi -i testsrc=size=1280x720:rate=50:duration=4 \
  -f lavfi -i sine=frequency=1000:duration=4 \
  -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest "$media/AMB.mp4"
ffmpeg -loglevel error -y -f lavfi -i color=c=red:size=1280x720 -frames:v 1 "$media/CARD.png"
# A quarter each of four colours, so a picture shows where each part went.
quarters="format=rgb24"
quarters="$quarters,drawbox=x=640:y=0:w=640:h=360:color=0x28B446:t=fill"
quarters="$quarters,drawbox=x=640:y=360:w=640:h=360:color=0x3250D2:t=fill"
quarters="$quarters,drawbox=x=0:y=360:w=640:h=360:color=0xD2BE3C:t=fill"
ffmpeg -loglevel error -y -f lavfi -i color=c=0xC83C28:size=1280x720 \
  -vf "$quarters" -frames:v 1 "$media/CORNERS.png"
ffmpeg -loglevel error -y -loop 1 -framerate 50 -t 20 -i "$media/CORNERS.png" \
  -f lavfi -i sine=frequency=1000:duration=20 \
  -vf "scale=out_color_matrix=bt709:out_range=tv" -colorspace bt709 -color_range tv \
  -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac -shortest "$media/QUARTERS.mp4"
ffmpeg -loglevel error -y -f lavfi -i color=c=0xC83C28:size=1280x7200 \
  -frames:v 1 "$media/TALL.png"
