# Visual parity: splash screen and What's New

The C++ client's splash screen and What's New dialog beside the Rust ones.
Each image in [`whats-new/`](whats-new/) has C++ on the left, Rust on the
right and, below, the pixels that differ by more than 24 per channel.
`*-before-after.png` show the C++ dialog, the Rust one before this work and
the Rust one now.

## How the images are made

```
tests/visual/whats-new/build.sh /path/to/casparcg-client     # prints the C++ binary
tests/visual/whats-new/capture.sh <that binary> [out-dir]    # default target/visual/whats-new
```

- **C++**: `tests/visual/whats-new/capture.cpp`, built inside a checkout of
  the original against its own libraries (`src/VisualWhatsNew`), includes
  `Shell/Main.cpp` with `main` renamed. It shows `Main.cpp`'s
  `QSplashScreen` and grabs it, then (database, stylesheets and fonts set up
  by the original's own code) grabs `WhatsNewDialog` at the top, scrolled to
  `#hotkeys`, `#dialog-positioning`, `#ograf`, `#reference-from-preview` and
  the end. It prints each grab's geometry; the splash is 512 x 512, centred
  on the screen and `WA_TranslucentBackground`.
- `VISUAL_DUMP=1` makes it print the dialog's widget geometry (checkbox at
  11,13; OK 77 x 23 at 612,11; browser 678 x 689 at 11,40) and every
  `QTextDocument` block: place, margins, line heights, font size and weight.
  `crates/caspar-panel-settings/src/change_list.rs` follows those numbers.
- **Rust**: `crates/caspar-ui/examples/visual_whats_new.rs` shows the real
  splash window (`caspar_ui::splash`) and grabs it off the screen with
  ImageMagick's `import`, then opens What's New through `Help` over the same
  database and saves the dialog's inside at the same scroll places.

## What is left different

- **The splash is grayscale on purpose** (DIFFERENCES `ui/splash-in-grayscale`),
  hence its 24 %. Under Xvfb (no compositor) the see-through corners grab as
  black; on a desktop the picture's surroundings show through, as with Qt.
- **Fonts.** The change list asks for "Segoe UI", Arial. The container has
  neither, so Qt falls back to another sans with 17 px lines at 14 px; Rust
  draws Open Sans (19 px lines). Lines are 150 % of that in both, so Rust
  pages are taller here; on Windows Segoe UI's lines are close to Open
  Sans's.
- **Scroll bars** are egui's (thin, floating) rather than the style sheet's
  16 px ones; the page keeps out from under the vertical one as Qt's does.
- **Title bar**: egui draws the dialog's title bar inside the main window;
  the C++ grab has none (the window manager draws it). The inside is
  700 x 740 in both.
- **Content**: the Rust change list (`docs/user/CHANGES.html`) has "The Rust
  Client" section and its contents line on top of the C++ text.
