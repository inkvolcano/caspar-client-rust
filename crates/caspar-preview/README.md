# caspar-preview

Live video, preview and audio: wave-2 item 20 of the Rust rewrite.

| Original (`src/Widgets`, `src/Ndi`)            | Here                                         |
|------------------------------------------------|----------------------------------------------|
| `LiveWidget`, `LiveDialog`                     | `live::LivePanel`, `live::LiveDialog`        |
| `PreviewWidget`                                | `preview::PreviewPanel`                      |
| `PreviewContentWidget`                         | `preview::content::PreviewContent`           |
| `PreviewAudioAnalyser`                         | `preview::audio_analyser`                    |
| `AudioMeterWidget`                             | `audio_meter::AudioMeter`                    |
| `AudioLevelsWidget`                            | `audio_levels::AudioLevelsPanel`             |
| `LoudnessMonitor`                              | `loudness_monitor`                           |
| `LoudnessReadout`                              | `loudness_readout`                           |
| `NdiSourceQuery`                               | `ndi_source_query`                           |
| `PresenterOutputDialog`                        | `presenter_output::PresenterOutputDialog`    |
| `ReferenceCapture`                             | `reference_capture`                          |
| `FrozenOutputs`                                | `frozen_outputs`                             |
| libVLC, Qt Multimedia                          | `media` (traits) and `media::ffmpeg`         |
| Qt WebEngine                                   | `preview::template_view` (wry, feature `webview`) |

`NdiViewerWidget` and `NdiPanelWidget` are **not** here. The thread that wires
NDI into the shell (wave-4 item 47) asked to port them in `caspar-panel-ndi`,
so they were left out to avoid two copies. `src/ndi.rs` (an adapter from
`caspar-ndi` to the `NdiRuntime` trait the loudness monitor and the reference
capture use) stays.

Try it: `cargo run -p caspar-preview --example preview` (see the top of
`examples/preview.rs` for the arguments that open real files and a stream).

## Decision: the decoder is FFmpeg, run as a child process

The original plays the server's UDP mpegts stream with libVLC, and previews
clips with Qt Multimedia (whose backend is FFmpeg too). Here both go through
the `ffmpeg` and `ffprobe` programs, started as child processes and read over
pipes. `media::MediaBackend` is the seam: the panels never see FFmpeg.

Why a child process and not a binding (`ffmpeg-next`, gstreamer):

- **Nothing to link.** CI builds on Linux, Windows and macOS with default
  features and no system libraries. A binding needs FFmpeg or GStreamer
  development packages on every builder and ships a dozen DLLs with pinned
  ABI. The child process needs one executable beside the client.
- **A bad file cannot take the client down.** The original's builds 218 and
  222 are both about Qt's FFmpeg plugin crashing the client on a clip with no
  audio track. A decoder in another process can only die by itself; the panel
  shows its last words as the placeholder.
- **Every codec the server plays.** The server is FFmpeg; the same program
  reads whatever it wrote.

How it is found: `CASPARCG_FFMPEG` / `CASPARCG_FFPROBE` if set, else `ffmpeg`
/ `ffprobe` beside the client's executable, else on `PATH`. When it is not
found the Live and Preview panels say so in place of a picture; everything
else works.

### The Live stream

The client binds the UDP port itself (so "port in use" is a message, not a
silent black panel), reads the MPEG-TS program tables (`media/ts.rs`) to list
the audio tracks, and feeds the datagrams to
`ffmpeg -f mpegts -i pipe:0 ... -f image2pipe -c:v pam -pix_fmt rgba pipe:1`.
Pictures come back as PAM images (`media/pam.rs`). The libVLC options map as:

| libVLC                                   | FFmpeg                                              |
|------------------------------------------|-----------------------------------------------------|
| `--deinterlace=-1 --deinterlace-mode=yadif` | `-vf yadif=deint=interlaced,...`                 |
| picture at its display aspect ratio      | narrower or shorter to square pixels (`setsar=1`)   |
| BT.709 above 576 lines, BT.601 below (no tag) | `in_color_matrix` by height (`media/picture.rs`) |
| `--network-caching=<NetworkCache>`       | `-max_delay <NetworkCache> ms`                      |
| `--verbose=<LogLevel>`                   | `-loglevel fatal` (0), `error` (1), `info` (2)      |
| `--no-audio` (`DisableAudioInStream`)    | no audio process is started                         |

plus `-flags low_delay -probesize 32768 -analyzeduration 0` (not `-fflags nobuffer`, which drops the first key frame while probing)
so a stream already running is picked up at its next keyframe.

Measured here (`tests/ffmpeg.rs`, x264 mpegts at 25 fps, software decode, in
a container): first picture **0.71 s** after a cold start and **0.68 s** when
joining a 1280x720 stream that was already running. The original's build 320
notes give libVLC about 1 s to pick up a running stream (and Qt Multimedia 7
to 8 s, which is why it kept libVLC), with 0.55 s latency at a 300 ms cache.

### Clips in the Preview panel

`ffprobe -print_format json` says what the file is (duration, size, whether
there is audio at all, which is what the original waits for before it dares
start its audio decoder, and the picture's colour tags). Video is decoded
scaled to at most 960 wide, converted with the colour matrix Qt 6.5's
`QVideoFrame::toImage()` picks (`media/picture.rs`), made constant-rate
(`-fps_mode cfr`) and paced by a wall clock; seeking restarts the process with
`-ss`. How the pictures compare with the original's is in
[docs/visual/video-drawing.md](../../docs/visual/video-drawing.md). The meters'
audio is a second process writing float PCM, analysed into
`AudioLevelTrack` exactly as the original does.

### Sound

Hearing the stream or a previewed clip needs an audio device. That is the
cargo feature **`audio-out`** (cpal, the same crate `caspar-ndi` uses for its
`playback` feature), off by default because it needs ALSA headers to build on
Linux (`libasound2-dev`). Meters never need it. Note that
`DisableAudioInStream` is `true` in a new database, so the Live panel is
silent out of the box in the original too.

## Decision: templates render in the system web view (wry)

Qt WebEngine is replaced by [wry](https://crates.io/crates/wry): WebView2 on
Windows, WKWebView on macOS, WebKitGTK on Linux. It is the cargo feature
**`webview`**, off by default, which mirrors the original exactly: there it is
the build flag `CASPARCG_HAS_WEBENGINE`, and a build without it shows
"Template preview needs ..., and this client was built without it."
A build *with* the feature on a computer whose system web view will not
start (on Windows: no WebView2 Runtime) degrades the same way and says why
instead (`set_template_view_unavailable`, `NO_WEBVIEW2_RUNTIME`); on Windows
the web view's profile is kept in `~/.CasparCG/Client/WebView2`, because
WebView2's default (beside the exe) is not writable under Program Files.

Why wry and not an embedded Chromium (CEF): the panel needs "load a local
file, run a line of JavaScript, tell me when it loaded", which every system
web view does, and CEF would add about 200 MB and its own process model. On
Windows the web view **is** Chromium (WebView2), the engine CasparCG's own
HTML producer uses, so what the operator sees matches what the server will
render. On Linux and macOS it is WebKit, and a template that leans on
Chromium-only behaviour can look different there.

The panel talks to `preview::template_view::TemplateView`; the shell makes
the `WryTemplateView` from its window handle and hands it over with
`PreviewPanel::set_template_view`. Build needs on Linux:
`libwebkit2gtk-4.1-dev` (and an X11 window: wry cannot make a child web view
on Wayland).

Checked here under Xvfb: an `.html` template loads inside the panel, is
scaled from 1920x1080 by the fit script, and Play / Next / Update / Stop run.

## How the panels are driven

No Qt signals: every panel is a struct with `ui(&mut self, ui: &mut egui::Ui)`
that polls what it needs. Things that carried a timer in the original take the
time as an argument (`tick(now_ms)`, `pump(now_ms)`, `poll(now_ms)`), so the
tests run on a made-up clock. Events the original got from `EventManager`
are methods: `library_item_selected`, `rundown_item_selected`,
`target_changed`, `disconnect_stream`, `toggle_fullscreen`,
`close_application`.

The shell owns a `LoudnessMonitors` and should call its `poll` once a frame,
so loudness goes on being measured while no readout is on screen, as it does
in the original.

## What the panels use from the client (`src/services.rs`)

- **Rules**: `Common/AudioLevelTrack.h`, `MeterBallistics.h`,
  `LoudnessMeter.h`, `TemplatePreviewData.h`, `PresenterOutputRules.h`,
  `ReferenceCaptureRules.h`, `ReferenceImage.h`, `NdiInputRules.h`,
  `FrozenRules.h`, `StreamCommand.h` and the `Global.h` constants come from
  `caspar-common` (re-exported through `services` so the panels have one
  place to look). This crate first carried its own ports of the first eight;
  they were dropped for `caspar-common`'s once those merged, and this crate's
  589 oracle cases pass against them unchanged.
- **Services** (traits): `Settings`, `Library`, `Devices`, `OscHub`,
  `NdiRuntime`, `ServerConfig`, `RunSheetServer`, `OgrafLibrary`,
  `SelectedCommand`. The shell implements them over the running client in
  `caspar-ui/src/host/preview.rs`; `NdiRuntime` is `ndi::NdiSystem` here.
  `services::mock` has in-memory versions for the tests and the example.
- **`src/qt.rs`**: Qt helpers this crate needed and `qtcompat` does not have:
  `QString::number(x, 'f', n)` with Qt's rounding, `QUrl::toPercentEncoding`,
  `QSize::scaled(KeepAspectRatio)`. For the owner of `qtcompat`:
  **`qtcompat::fmt_f` rounds exact ties to even, Qt rounds them away from
  zero** (`50.625` is `"50.63"` in Qt); the version here is checked against
  Qt 6.4.

## Tests

- `cargo test -p caspar-preview`: 100 unit tests of the panels and helpers,
  against in-memory services and a scripted media backend. (The checks of
  `tools/test-meter`, `test-loudness`, `test-preview`, `test-templatepreview`,
  `test-presenteroutput`, `test-referencecapture` and `test-ndiinput` are in
  `caspar-common` with the rules they test.)
- `tests/golden.rs`: 589 cases written by the original C++ (`Common` headers
  compiled against Qt 6.4.2 by `oracle/preview/build.sh`) and compared byte
  for byte.
- `tests/ffmpeg.rs`: eight end-to-end tests against a real `ffmpeg` (a stream
  sent over UDP, clips played, sought and metered). They print a line and
  pass when `ffmpeg` with libx264 is not installed, which is the case on CI.
