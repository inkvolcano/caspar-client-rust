# Video in the Preview and Live panels (item 393)

How the pictures are drawn, compared with the C++ client on the same media.
The C++ Preview panel gets its pictures from Qt Multimedia 6.5.3 (the shipped
Windows and macOS builds: `QMediaPlayer` into a `QVideoSink`,
`QVideoFrame::toImage()`, drawn by `PreviewContentWidget`); the Live panel from
libVLC drawing straight into the panel's `labelLiveSmall` (or the Live window).

## What was compared, and how

- **Qt's frames**: `oracle/preview_video/run.sh` plays six test clips through
  `QMediaPlayer` (FFmpeg media backend) and prints every frame's time, the size
  `toImage()` gives and a 16x9 grid of average colours. Qt 6.4.2 in the
  container; its `toImage()` falls back to the CPU there (no QRhi), so its
  colours are not the shipped ones (see below). Sizes, frame counts and times
  are.
- **Qt's colours**: read from Qt 6.5.3's source (`qvideotexturehelper.cpp`
  `colorMatrix()`, `qffmpegvideobuffer.cpp` `colorSpace()`/`colorRange()`,
  `qvideoframeconverter.cpp`). The matrices are copied into
  `crates/caspar-preview/tests/video_drawing.rs`, applied to the decoder's own
  YUV, and compared with what the Rust decoder writes, per clip and for the
  Live stream (compact, HD window, PAL window).
- **The server's stream**: CasparCG 2.4.3 `ffmpeg_consumer.cpp`: frames are
  converted with BT.709 coefficients, video range, the channel's pixel aspect
  ratio set; the encoder is not given a colour tag, so none reaches the
  stream.

## Findings and what changed

| Aspect | C++ client | Rust before | Rust now |
|---|---|---|---|
| Colour matrix, tagged picture | the tag | the tag | the tag (named explicitly) |
| Colour matrix, untagged, more than 576 lines | BT.709 (Qt: "HD video, assume BT709"; libVLC the same) | BT.601 (FFmpeg's default) | BT.709 |
| Colour matrix, untagged, 576 lines or fewer | BT.601 | BT.601 | BT.601 |
| Range | full only when the frame says so (`yuvj`, `pc`) | the same | the same (named explicitly) |
| Full-range BT.601 / BT.2020 (MJPEG, `yuvj` clips) | Qt's own matrix: red about 18 % too strong, blue 18 % too weak (known issue 70) | correct colours | Qt's colours (a `colorchannelmixer` after the conversion) |
| Preview: pixel aspect ratio | ignored (`toImage()` is the coded size; anamorphic SD shows 5:4) | ignored | ignored |
| Live: pixel aspect ratio | libVLC draws the display aspect (a PAL channel in the Live window is 16:9) | ignored (5:4) | made square by drawing narrower or shorter, never larger (a PAL 16:9 stream is 720x404) |
| Preview: interlaced material | not deinterlaced | not deinterlaced | not deinterlaced |
| Live: interlaced material | yadif on frames flagged interlaced (`--deinterlace=-1`) | the same | the same |
| Preview: frame timing | every frame shown at its time, a late frame shown at once, none dropped (`Renderer::timerInterval`) | one picture per 1/rate s by count, which drifts on a file with gaps or uneven timestamps | made constant-rate by FFmpeg (`-fps_mode cfr -r <rate>`) so count and time agree |
| Live: frame timing | libVLC's clock, late pictures dropped | the newest picture at each repaint | unchanged (difference `preview/networkcache`) |
| Picture after Stop / at the end | the last picture stays (an empty frame is not drawn: `map()` fails, `setImage` is not called) | the same | the same |
| Live after Disconnect | libVLC's window goes, `StreamNotAvailableSmall.png` shows | the same | the same |
| Letterbox | black (`fillRect(rect(), Qt::black)`; libVLC's black) | black | black |
| Scaling | Qt: full-size picture, `SmoothPixmapTransform` | 960 wide (`fast_bilinear`), then the GPU's bilinear | 960 wide (`bilinear`), then the GPU's bilinear (difference `preview/clips-decoded-most-960-pixels-wide`) |

The Live stream's height is only known with its first picture. The decoder
starts with a guess (the compact stream asks for 162 lines, so BT.601; the
Live window's built-in streams are 720 lines or more, so BT.709). If the
first picture says otherwise (an SD channel with a preset that sends the
channel's own size), a second decoder is started with the right matrix and
takes over with its first picture; the first decoder goes on showing the
stream until then, because with rare key frames (the "Original" preset) the
second may have nothing to decode for seconds. It is given up after 30 s.

An RGB clip (PNG, QuickTime Animation, FFV1 RGB) gets no matrix and no
full-range mix: Qt draws RGBA frames as they are.

## Measured

`cargo test -p caspar-preview --test video_drawing -- --nocapture` (needs
`ffmpeg`), mean and largest difference of the 16x9 grid against Qt's matrices,
in 8-bit levels:

| Clip | Matrix | Mean | Largest |
|---|---|---:|---:|
| 1280x720, no tags | BT.709 | 0.63 | 2.5 |
| 720x576, no tags | BT.601 | 1.20 | 3.1 |
| 1920x1080, tagged SMPTE 170M | BT.601 | 0.56 | 1.6 |
| 720x576, tagged BT.709 | BT.709 | 0.65 | 2.7 |
| 1280x720 MJPEG, full range | Qt's BT.601 full | 0.50 | 2.2 |
| Live compact stream 288x162 | BT.601 | 1.29 | 6.5 |
| Live window, 1280x720 | BT.709 | 0.63 | 2.6 |
| Live window, PAL 720x576 64:45 (drawn 720x404) | BT.601 | 1.74 | 4.4 |

Before the change the 1280x720 untagged clip was 7.7 levels off on average and
39 at most (BT.601 where Qt uses BT.709), and the MJPEG clip 6.7 and 36.

## Not covered

- HDR (PQ, HLG) tone mapping in Qt's shader: FFmpeg converts such a picture
  without tone mapping. Previewing HDR clips is rare on a CasparCG playout.
- Qt interpolates the scaled picture in gamma space, the GPU here in linear
  space (sRGB texture): edges of hard colour transitions differ by a level or
  two at most.
- libVLC would honour a colour tag in the stream; the server sends none, so
  the Live decoder follows the height alone (`preview/live-matrix-follows-height`).
