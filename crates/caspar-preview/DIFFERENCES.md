# caspar-preview: deliberate differences from the C++ client

Everything else is meant to behave as the original does; where the oracle
covers it, byte for byte.

## Decoding

- **FFmpeg as a child process** replaces libVLC (Live) and Qt Multimedia
  (Preview). See README.md for why and for the option mapping.
- **`NetworkCache`** was libVLC's `--network-caching`; it is FFmpeg's
  `-max_delay` here. Same meaning (how long to wait for late packets), not
  the same buffer model, so the same number does not give the same latency.
- **`LogLevel`** was libVLC's `--verbose` (0, 1, 2). It maps to FFmpeg's
  `fatal`, `error` and `info`.
- **A stream port that is already in use says so** in the Live panel. libVLC
  failed silently and the panel stayed black.
- **Mute survives a reconnect.** The original keeps the menu's Mute ticked but
  makes a new libVLC player on every start without muting it, so a ticked
  Mute could be audible. Here the tick is what you hear.
- **Server names with a comma or colon work in "Connect to".** The original
  parses the server and channel back out of the menu text.
- **Clips are decoded at most 960 pixels wide** for the Preview panel; Qt
  decoded at full size and scaled when painting.
- **Sound needs the `audio-out` feature.** Without it the stream and clips
  play silently; the meters work either way.

## Preview panel

- **The web view is the system's (wry), not Chromium everywhere.** On Windows
  it is WebView2 (Chromium); on macOS and Linux it is WebKit. The placeholder
  for a build without it says "the web view" where the original says
  "Qt WebEngine".
  Item 222 compared it with Qt WebEngine on 15 template scenarios
  (`oracle/template_view`, [docs/visual/template-preview.md](../../docs/visual/template-preview.md)):
  the scripts, the calls the templates get, their data and the order are the
  same. Two things WebKit draws differently: a body background image or
  gradient is painted only over the panel's size before the page is scaled
  down (top-left third of the preview at 1920x1080), and, without the fix
  below, an overlay scroll bar on a template box that scrolls.
- **Scroll bars are hidden by a style sheet** the view puts in each page
  before the template's own (`::-webkit-scrollbar` and `scrollbar-width`).
  The original turns `ShowScrollBars` off, which wry has no setting for.
- **A selection is opened when the panel is next drawn**, whether it was
  visible or not when the selection came. The original opens at once when
  visible and on the next show when hidden; the result is the same.
- **Media names with `[`, `?` or `*` are matched literally.** The original
  passes the name to `QDir` as a wildcard, so `clip [v2]` never finds
  `clip [v2].mov`.
- **Transport and menu glyphs are painted** (▶ ⏸ ■ ≡): egui's built-in fonts
  do not have them all.

## Meters and loudness

- **An OSC message with fewer channels than the meter's number is skipped.**
  The original indexes the argument list without a check.
- **A following meter with no command does not subscribe.** The original
  dereferences a null command when the device changes with nothing selected.
- **Meters and loudness are polled, not timer-driven.** `AudioLevelsPanel`
  takes in the readings of every tab each time it is drawn; the shell calls
  `LoudnessMonitors::poll` once a frame. A panel that is never drawn does not
  consume its OSC queue until it is.

## Differential check (item 179)

`tests/differential.rs` runs random inputs through the stream command and its
presets, the presenter output and reference capture rules, the NDI source
list parser, `Loudness::Meter` on random audio buffers, `PeakEstimate` and
`MeterBallistics::Meter`, and compares them with the original headers
(`oracle/preview/differential.sh`). Loudness and meter readings are compared
bit for bit. The committed golden file holds 1,600 seeded cases; with the
oracle built, each run adds fresh ones (`CASPAR_PREVIEW_DIFF_ORACLE`,
`CASPAR_DIFF_SEED`, `CASPAR_DIFF_CASES`). 90,000 fresh cases matched when it
was added.

- **`%N` in a server name or a transition word is not re-substituted**, as in
  the rest of the port (caspar-common DIFFERENCES.md). These cases are left
  out of the comparison by `deliberate()`.
- Fixed in caspar-common when it was added: `MeterBallistics::setClipDb(NaN)`
  now gives -20 as Qt's `qBound` does (the port gave 0), and `qt_json` now
  drops a byte order mark that opens an unescaped string, as Qt 6.4's
  `QJsonDocument::fromJson` does.

## Other

- **`FrozenOutputs::frozen_channels` is sorted** by server, then channel. The
  original returns `QHash` order, which is arbitrary.
- **Reference images are PNG files written by the `image` crate.** Same
  pixels and the same embedded mark, not the same bytes as Qt's encoder.
- **`NdiViewerWidget` and `NdiPanelWidget` are not in this crate**: they are
  ported in `caspar-panel-ndi` (wave-4 item 47).
