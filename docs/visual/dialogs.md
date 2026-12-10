# Dialogs: C++ vs Rust (item 381)

Every dialog the C++ client opens, drawn by the original Qt code and by the
Rust port, in Flat, Curve and Light at 100 % and 250 %. Widget rects, measured
against Qt to the pixel: [geometry-dialogs.md](geometry-dialogs.md).

## Run it

```sh
# once: build the C++ harness inside a casparcg-client checkout (~25 min)
tests/visual/dialogs/build.sh <casparcg-client checkout>
# sweep (about 2 minutes, Xvfb, xdotool, imagemagick)
tests/visual/dialogs/capture.sh <checkout>/build/VisualDialogs/visual_dialogs /tmp/vd/sweep
# one theme, one scale, some scenes
THEMES=Flat SCALES=1 tests/visual/dialogs/capture.sh <bin> /tmp/vd/one about preset
```

The C++ half (`tests/visual/dialogs/capture.cpp`) includes the original
`Main.cpp`, so it loads the same database, stylesheets and fonts as the
client. The Rust half is `crates/caspar-ui/examples/visual_dialogs.rs`. Both
read the same fixture database (`tests/visual/settings/fixture.sql`); the
theme is the `Theme` configuration row, the scale is `QT_SCALE_FACTOR` /
egui zoom. Rust windows are captured from the X server (`xdotool` +
`import -window`) because they are real system windows now.

## What changed

- **Every dialog is a separate system window** (`caspar_common::os_window::OsWindow`,
  an egui immediate viewport). Title in the OS title bar, size and
  centring over the main window as Qt does, modal dialogs block the main
  window (clicking it raises the dialog), title-bar close = Cancel/reject.
  When the platform cannot open windows (tests, `embed_viewports`) the dialog
  falls back to an in-window egui window.
- Help, About, What's New, Update and Bug Report are **modal** like `exec()`.
- Message boxes: Qt's own 32 px Information/Question/Warning/Critical
  pictures (taken from Qt 6.4), text 19 px right of the icon, width from the
  text like QMessageBox.
- `caspar_common::dialog::input_box`: QInputDialog look (200 px minimum,
  label, field, OK/Cancel) for Save Layout, Auto-Loop Custom Delay, Timed
  Channel Lock, As-Run day, Add machine (Template Push), panel-settings input.
- About: `.ui` geometry (logo, five lines, licence, NDI line, OK) and the
  original CasparCG logo; title "About" like the C++.
- Preset name dialog: the original Preset picture, "Name" row, 290x98 fixed.
- Update dialog sizes to its text like the C++.
- Server download dialog: the "Choose..." button and its "Install Into"
  folder dialog were missing.
- A dialog opened in the first frames of the program was black on X11
  (the main window was not mapped yet); dialogs now wait for frame 3.
- DIFFERENCES entries `ui/help-windows-not-modal` and
  `ui/export-run-log-boxes-egui-windows` are gone (now matched), and
  `docs/decisions-for-nick.md` says so.

## Pictures

Each picture is C++ | Rust | difference, Flat at 100 % unless named.

| Dialog | Picture |
|---|---|
| about | ![about](dialogs/about.png) |
| box-information | ![box-information](dialogs/box-information.png) |
| box-question | ![box-question](dialogs/box-question.png) |
| box-question-three | ![box-question-three](dialogs/box-question-three.png) |
| box-warning | ![box-warning](dialogs/box-warning.png) |
| help | ![help](dialogs/help.png) |
| import-servers | ![import-servers](dialogs/import-servers.png) |
| input-as-run-day | ![input-as-run-day](dialogs/input-as-run-day.png) |
| input-auto-loop-delay | ![input-auto-loop-delay](dialogs/input-auto-loop-delay.png) |
| input-save-layout | ![input-save-layout](dialogs/input-save-layout.png) |
| input-timed-lock | ![input-timed-lock](dialogs/input-timed-lock.png) |
| key-value | ![key-value](dialogs/key-value.png) |
| log-viewer | ![log-viewer](dialogs/log-viewer.png) |
| open-from-repository | ![open-from-repository](dialogs/open-from-repository.png) |
| preset | ![preset](dialogs/preset.png) |
| server-download | ![server-download](dialogs/server-download.png) |
| update | ![update](dialogs/update.png) |
| whats-new | ![whats-new](dialogs/whats-new.png) |
| about, Curve | ![](dialogs/Curve-about.png) |
| three-button question, Light | ![](dialogs/Light-box-question-three.png) |
| question, Flat 250 % | ![](dialogs/Flat-250-box-question.png) |
| preset, Light 250 % | ![](dialogs/Light-250-preset.png) |

## All themes and scales

Pixels that differ, after both pictures are put on the same canvas. Most of
what is left is text anti-aliasing (see `docs/visual/text.md`) and the
button pictures of item 362.

| Theme | Scale | Dialog | C++ | Rust | Pixels that differ |
|---|---|---|---|---|---|
| Flat | 1 | about | 541x278 | 541x278 | 6% |
| Flat | 1 | box-information | 405x83 | 405x80 | 5% |
| Flat | 1 | box-question-three | 279x83 | 280x80 | 12% |
| Flat | 1 | box-question | 406x83 | 406x80 | 7% |
| Flat | 1 | box-warning | 247x83 | 247x80 | 5% |
| Flat | 1 | help | 540x460 | 540x460 | 11% |
| Flat | 1 | import-servers | 680x520 | 680x520 | 2% |
| Flat | 1 | input-as-run-day | 200x96 | 200x90 | 14% |
| Flat | 1 | input-auto-loop-delay | 200x96 | 200x90 | 13% |
| Flat | 1 | input-save-layout | 200x96 | 200x90 | 12% |
| Flat | 1 | input-timed-lock | 207x96 | 207x90 | 14% |
| Flat | 1 | key-value | 400x400 | 400x400 | 3% |
| Flat | 1 | log-viewer | 980x600 | 980x600 | 4% |
| Flat | 1 | open-from-repository | 679x521 | 679x521 | 1% |
| Flat | 1 | presenter-output | C++ only |  |  |
| Flat | 1 | preset | 290x98 | 290x98 | 6% |
| Flat | 1 | server-download | 760x640 | 760x640 | 6% |
| Flat | 1 | update | 600x159 | 600x144 | 9% |
| Flat | 1 | whats-new | 700x740 | 700x740 | 7% |
| Flat | 2.5 | about | 1353x695 | 1353x695 | 5% |
| Flat | 2.5 | box-information | 1013x208 | 1013x200 | 4% |
| Flat | 2.5 | box-question-three | 698x208 | 700x200 | 10% |
| Flat | 2.5 | box-question | 1015x208 | 1015x200 | 5% |
| Flat | 2.5 | box-warning | 618x208 | 618x200 | 4% |
| Flat | 2.5 | help | 1350x1150 | 1350x1150 | 9% |
| Flat | 2.5 | import-servers | 1700x1300 | 1700x1300 | 1% |
| Flat | 2.5 | input-as-run-day | 500x240 | 500x228 | 12% |
| Flat | 2.5 | input-auto-loop-delay | 500x240 | 500x228 | 11% |
| Flat | 2.5 | input-save-layout | 500x240 | 500x228 | 10% |
| Flat | 2.5 | input-timed-lock | 518x240 | 518x228 | 12% |
| Flat | 2.5 | key-value | 1000x1000 | 1000x1000 | 2% |
| Flat | 2.5 | log-viewer | 2450x1500 | 2450x1500 | 3% |
| Flat | 2.5 | open-from-repository | 1698x1303 | 1698x1303 | 1% |
| Flat | 2.5 | presenter-output | C++ only |  |  |
| Flat | 2.5 | preset | 725x245 | 725x245 | 5% |
| Flat | 2.5 | server-download | 1900x1600 | 1900x1600 | 4% |
| Flat | 2.5 | update | 1500x398 | 1500x363 | 8% |
| Flat | 2.5 | whats-new | 1750x1850 | 1750x1850 | 6% |
| Curve | 1 | about | 541x278 | 541x278 | 6% |
| Curve | 1 | box-information | 405x86 | 405x80 | 4% |
| Curve | 1 | box-question-three | 279x86 | 280x80 | 9% |
| Curve | 1 | box-question | 406x86 | 406x80 | 5% |
| Curve | 1 | box-warning | 247x86 | 247x80 | 4% |
| Curve | 1 | help | 540x460 | 540x460 | 10% |
| Curve | 1 | import-servers | 680x520 | 680x520 | 1% |
| Curve | 1 | input-as-run-day | 200x99 | 200x90 | 9% |
| Curve | 1 | input-auto-loop-delay | 200x99 | 200x90 | 8% |
| Curve | 1 | input-save-layout | 200x99 | 200x90 | 6% |
| Curve | 1 | input-timed-lock | 207x99 | 207x90 | 8% |
| Curve | 1 | key-value | 400x400 | 400x400 | 1% |
| Curve | 1 | log-viewer | 980x600 | 980x600 | 3% |
| Curve | 1 | open-from-repository | 679x521 | 679x521 | 0% |
| Curve | 1 | presenter-output | C++ only |  |  |
| Curve | 1 | preset | 290x98 | 290x98 | 7% |
| Curve | 1 | server-download | 760x640 | 760x640 | 4% |
| Curve | 1 | update | 600x162 | 600x144 | 8% |
| Curve | 1 | whats-new | 700x740 | 700x740 | 6% |
| Curve | 2.5 | about | 1353x695 | 1353x695 | 5% |
| Curve | 2.5 | box-information | 1013x215 | 1013x200 | 3% |
| Curve | 2.5 | box-question-three | 698x215 | 700x200 | 8% |
| Curve | 2.5 | box-question | 1015x215 | 1015x200 | 4% |
| Curve | 2.5 | box-warning | 618x215 | 618x200 | 3% |
| Curve | 2.5 | help | 1350x1150 | 1350x1150 | 8% |
| Curve | 2.5 | import-servers | 1700x1300 | 1700x1300 | 1% |
| Curve | 2.5 | input-as-run-day | 500x248 | 500x228 | 8% |
| Curve | 2.5 | input-auto-loop-delay | 500x248 | 500x228 | 8% |
| Curve | 2.5 | input-save-layout | 500x248 | 500x228 | 5% |
| Curve | 2.5 | input-timed-lock | 518x248 | 518x228 | 7% |
| Curve | 2.5 | key-value | 1000x1000 | 1000x1000 | 1% |
| Curve | 2.5 | log-viewer | 2450x1500 | 2450x1500 | 2% |
| Curve | 2.5 | open-from-repository | 1698x1303 | 1698x1303 | 0% |
| Curve | 2.5 | presenter-output | C++ only |  |  |
| Curve | 2.5 | preset | 725x245 | 725x245 | 6% |
| Curve | 2.5 | server-download | 1900x1600 | 1900x1600 | 3% |
| Curve | 2.5 | update | 1500x405 | 1500x363 | 7% |
| Curve | 2.5 | whats-new | 1750x1850 | 1750x1850 | 5% |
| Light | 1 | about | 541x278 | 541x278 | 6% |
| Light | 1 | box-information | 405x85 | 405x80 | 5% |
| Light | 1 | box-question-three | 279x85 | 280x80 | 13% |
| Light | 1 | box-question | 406x85 | 406x80 | 7% |
| Light | 1 | box-warning | 247x85 | 247x80 | 6% |
| Light | 1 | help | 540x460 | 540x460 | 11% |
| Light | 1 | import-servers | 680x520 | 680x520 | 2% |
| Light | 1 | input-as-run-day | 200x101 | 200x90 | 15% |
| Light | 1 | input-auto-loop-delay | 200x101 | 200x90 | 15% |
| Light | 1 | input-save-layout | 200x101 | 200x90 | 13% |
| Light | 1 | input-timed-lock | 207x101 | 207x90 | 14% |
| Light | 1 | key-value | 400x400 | 400x400 | 3% |
| Light | 1 | log-viewer | 980x600 | 980x600 | 4% |
| Light | 1 | open-from-repository | 679x521 | 679x521 | 1% |
| Light | 1 | presenter-output | C++ only |  |  |
| Light | 1 | preset | 290x98 | 290x98 | 6% |
| Light | 1 | server-download | 760x640 | 760x640 | 6% |
| Light | 1 | update | 600x164 | 600x144 | 10% |
| Light | 1 | whats-new | 700x740 | 700x740 | 86% |
| Light | 2.5 | about | 1353x695 | 1353x695 | 5% |
| Light | 2.5 | box-information | 1013x213 | 1013x200 | 5% |
| Light | 2.5 | box-question-three | 698x213 | 700x200 | 12% |
| Light | 2.5 | box-question | 1015x213 | 1015x200 | 7% |
| Light | 2.5 | box-warning | 618x213 | 618x200 | 5% |
| Light | 2.5 | help | 1350x1150 | 1350x1150 | 9% |
| Light | 2.5 | import-servers | 1700x1300 | 1700x1300 | 1% |
| Light | 2.5 | input-as-run-day | 500x253 | 500x228 | 13% |
| Light | 2.5 | input-auto-loop-delay | 500x253 | 500x228 | 15% |
| Light | 2.5 | input-save-layout | 500x253 | 500x228 | 12% |
| Light | 2.5 | input-timed-lock | 518x253 | 518x228 | 15% |
| Light | 2.5 | key-value | 1000x1000 | 1000x1000 | 3% |
| Light | 2.5 | log-viewer | 2450x1500 | 2450x1500 | 3% |
| Light | 2.5 | open-from-repository | 1698x1303 | 1698x1303 | 1% |
| Light | 2.5 | presenter-output | C++ only |  |  |
| Light | 2.5 | preset | 725x245 | 725x245 | 7% |
| Light | 2.5 | server-download | 1900x1600 | 1900x1600 | 4% |
| Light | 2.5 | update | 1500x410 | 1500x363 | 8% |
| Light | 2.5 | whats-new | 1750x1850 | 1750x1850 | 85% |

## Native file dialogs

Checked against every `QFileDialog` call in the C++ client.

| Dialog | Title | Filter | Start folder | Rust |
|---|---|---|---|---|
| Save / Open Rundown | Save Rundown / Open Rundown | `Rundown (*.xml)` | the rundown's folder, else home | same |
| Export / Import Preset | Export Preset / Import Preset | `Preset (*.xml)` | preset's name / home | same |
| Export Run Sheet | Export Run Sheet | `PDF (*.pdf)` | `<rundown> run sheet.pdf` beside the rundown, else `~/Run sheet.pdf` | same |
| Export As-Run Log | Export As-Run Log | `CSV files (*.csv)` | the day's file name in home | same |
| Import CasparCG Servers | Import CasparCG Servers | `CasparCG (*.xml)` | none (`""`) | same |
| Open casparcg.config | Open casparcg.config | config files | folder of the current config | same |
| Select CasparCG Server Executable | same | `Executables (*.exe);;All Files (*)` | current value | same |
| Select Template / Media Folder, Choose Folder | same | folders | current value | same |
| Reference Image | same | `Pictures (...)` | last folder this session | same |
| Server download "Install Into" | Install Into | folders | current folder | added in this item |
| Template Push templates folder | same | folders | current value | same |

## Left, and why

| Difference | Owner |
|---|---|
| Buttons with icons are wider in Qt | item 362 (button pictures) |
| Combo boxes and spin boxes in Settings/Key-Value are egui drag values | Qt-style widgets (PR #272, items 384-386) |
| Message boxes 80 px vs 83 px high, input boxes 90 vs 96, Update 144 vs 159 | Qt push button height in egui (item 384) |
| What's New in Light: C++ shows a dark text area | item 374 (What's New) |
| Simple Mode "Select Icon" lists names, C++ shows an icon grid | follow-up |
| Presenter Output, Bug Report and Template Push are not in the Rust harness yet | follow-up |
| Settings, server/OSC/device dialogs, Server Config | pictures in `docs/visual/settings.md` (item 185); this item made them system windows |
| Find/Replace, Readiness, Rundown Versions | `docs/visual/find-replace.md`, `readiness.md`, `rundown-versions.md` |

## About box, every theme (item 404)

Shot with `tests/visual/sweep/sweep.py --only dialog-about` (3 themes x
100/250 %) against the C++ build with the Light stylesheets added (KI 51).
Each picture is C++ | Rust at 100 %.

- Logo: the Widgets `CasparCG.png` (512 px) drawn at 128 px with mipmapped
  linear filtering, so it is as smooth as Qt's scaled pixmap at 1x and 2.5x.
- Info lines sit on Qt's baselines: 16 px rows, Qt's line height for Open
  Sans (`ceil(ascent) + ceil(descent)`), the version line at the theme's
  `#labelApplicationVersion` size (13 px, 14 px in Flat on Linux).
- Licence text is one rich-text label like the C++ QLabel: 17 px lines,
  251 px wide, broken where QTextLayout breaks (only the spaces after a
  line's last word hang past the edge), selectable, read out by screen
  readers; links in #4673c3 open on click or Enter with a hand cursor and a
  focus mark. Every link in the window goes to the desktop's opener
  without waiting (`caspar_ui::open_url`, like `QDesktopServices::openUrl`).
- OK is 75x22 at the `.ui` position; Alt+O and Esc close.
- Result: every info and licence line starts on the same pixel row as the
  C++ in Flat, Curve and Light; the sweep's 4-5 % differ is the dialog
  opening 10,40 px off (item 405), the build/revision text, and the rows
  below.

| Theme | C++ \| Rust |
|---|---|
| Flat | ![](about/Flat-cpp-vs-rust.png) |
| Curve | ![](about/Curve-cpp-vs-rust.png) |
| Light | ![](about/Light-cpp-vs-rust.png) |

Left: the NDI trademark line stays (deliberate, NDI licence); Qt's `&OK`
mnemonic underline is app-wide button work; the button face is a shade
lighter than QPushButton's (item 384).
