# Visual parity: text rendering

Work item 211. Most of what is left in every C++ vs Rust picture
([status](status.md), [settings](settings.md), [inspector](inspector.md)) is
how Open Sans is drawn. This page measures egui's text options against Qt's
own rendering, glyph by glyph and panel by panel, and records what the client
keeps (`caspar_ui::theme::FONT_HINTING` and the comment above it in
`Palette::visuals`).

## What the client uses

| Option | Value | Why |
|---|---|---|
| Hinting (`TextOptions::font_hinting`) | on, except on macOS | Closest to Qt where Qt hints: Linux desktops (fontconfig's default `hintslight`) and Windows (Qt 6.5's GDI font engine). Core Text on macOS never hints, and unhinted egui is closest to unhinted Qt. |
| Hinting target (`FontTweak::hinting_target`) | egui's default (smooth, normal, symmetric, linear metrics) | Every other target measured worse or the same. |
| Sub-pixel binning | on (egui's default) | Qt positions unhinted and `hintslight` glyphs at fractional x too; off is worse in every case. |
| Glyph colour transfer | `Off` (linear coverage) | Already so since the theme port; gamma 0.8, 1.25 and egui's dark default (2c - c²) all measure worse. |
| Font sizes | whole pixels, as the style sheets give them | Every `font-size` in the original's style sheets is whole `px` (8 to 14) and Qt asks FreeType for that size: there is nothing to round. |

On Linux and Windows this is egui's default, so pictures made on Linux do not
change; the one change is unhinted text on macOS.

## Glyph by glyph

`tests/visual/text/run.sh` draws the 16 lines of
[samples.txt](../../tests/visual/text/samples.txt) (status, log, Inspector and
Settings texts, every case, 10 to 16 px, Regular, Semibold and Bold) with Qt
(`oracle/text_render`, the client's own font files, left/top aligned as a
label draws them) and with egui (`tests/visual/text`, the theme's fonts and
options), and compares them band by band. Qt takes its hinting from
fontconfig, so the oracle pins it with `oracle/text_render/hintslight.conf`
(a Linux desktop) or `unhinted.conf` (what the visual parity containers have,
and the committed C++ pictures were drawn with).

| Qt hinting | Theme | egui hinting | Differing pixels | Mean grey difference | Mean width error (px) |
|---|---|---|---|---|---|
| hintslight | Flat | **hinted** | **17420** | **4.611** | 0.39 |
| hintslight | Flat | unhinted | 18665 | 4.734 | 0.39 |
| hintslight | Light | **hinted** | **17357** | **4.523** | 0.39 |
| hintslight | Light | unhinted | 18605 | 4.643 | 0.39 |
| unhinted | Flat | hinted | 18845 | 5.024 | 0.39 |
| unhinted | Flat | **unhinted** | 19013 | **4.941** | 0.39 |
| unhinted | Light | hinted | 18811 | 4.925 | 0.39 |
| unhinted | Light | **unhinted** | 18937 | **4.843** | 0.39 |

The mean grey difference is the finer measure (the differing-pixel count is
dominated by the one-pixel baseline difference below). Against Flat and Qt
`hintslight`, every other option, with hinting on:

| Option tried | Differing pixels | Mean grey difference |
|---|---|---|
| egui's default (kept) | 17420 | 4.611 |
| hinting target light | 17420 | 4.611 (no effect: Open Sans is hinted by its own TrueType instructions) |
| `preserve_linear_metrics: false` | 17420 | 4.611 (no effect) |
| `symmetric_rendering: false` | 18019 | 4.776 |
| hinting target mono | 19781 (against unhinted Qt) | 5.354 |
| sub-pixel binning off | 19264 (against unhinted Qt) | 5.464 |
| gamma 0.8 / 1.25 | 18016 / 17869 | 4.726 / 4.639 |
| 2c - c² (egui's dark default) | 18100 | 5.275 |

Widths: egui's advances are on average 0.39 px wider per line than Qt's
fractional ones (`QFontMetricsF::horizontalAdvance`), the same with every
option; a 35-character line comes out at most 0.5 px wider, so elision and
column widths agree.

| Qt `hintslight` · egui hinted · difference ×3 | Qt unhinted · egui unhinted · difference ×3 |
|---|---|
| ![](text/hintslight-flat.png) | ![](text/unhinted-flat.png) |

## Panel by panel

Whole-panel differences are dominated by layout (tab bar height, row heights,
item spacing), so for the status panels each C++ text (the rectangles in
`tests/visual/status/golden/*.txt`) is also looked for in the Rust picture and
compared where it fits best (`tests/visual/text/textdiff.py`): what is left is
the glyphs. Against the committed C++ pictures, which are unhinted:

| Panel | Whole picture, differing (hinted → unhinted) | Text only, mean grey difference (hinted → unhinted) | Text only, differing (hinted → unhinted) |
|---|---|---|---|
| Activity | 39.52% → 39.73% | 11.22 → 10.86 | 7.74% → 6.76% |
| Clock | 20.70% → 20.66% | 10.30 → 10.24 | 16.61% → 16.42% |
| Duration | 14.05% → 14.03% | 8.75 → 8.75 | 6.65% → 6.65% |
| Http Log | 26.41% → 26.82% | 25.72 → 25.43 | 37.23% → 37.43% |
| OSC time | 5.03% → 4.99% | 13.28 → 12.61 | 20.68% → 19.57% |
| Performance | 8.77% → 8.84% | 3.80 → 3.55 | 6.63% → 6.15% |
| Server Status | 13.40% → 13.43% | 7.36 → 7.26 | 6.75% → 6.27% |

All 46 Inspector items (`oracle/visual_inspector`, Flat, 400 px), the C++
drawn both ways (`FONTCONFIG_FILE=oracle/text_render/hintslight.conf` for the
desktop one), mean over the items:

| C++ | Rust hinted | Rust unhinted |
|---|---|---|
| unhinted | 20.66% differing, grey 13.80 | 20.97%, grey 13.95 |
| `hintslight` | 20.59%, grey 13.99 | 20.90%, grey 14.14 |

The Inspector's whole pictures favour hinted egui a little even against
unhinted Qt: where a label sits a pixel or more away from the C++ one (most
of them), crisper glyphs simply cover fewer pixels. The text-only status
numbers, where the glyphs are lined up, are the ones that measure rendering.

Text rendering is now within about 5 grey levels of Qt on average; what the
panel pictures still show is layout, which is the visual items' and item
188's.

## Line height and baseline: not a theme setting

Qt and egui place Open Sans' baseline and size its line differently (ascent
2189, descent 600 per 2048 units):

- Qt: `ascent = round(px × 1.0688)`, `descent = round(px × 0.2930)`,
  `QFontMetrics::height() = ascent + descent`; a top-aligned label's baseline
  is at `ascent`. 12 px: ascent 13, height 17.
- egui: row height `round(ascent + descent)` (12 px: 16; one less than Qt at
  9, 12 and 23 px, one more at 18 and 21 px). The baseline is
  `round(ascent + f × (row height - exact height))`, with f = 1 for text a
  panel paints itself (`Painter::text`, `TextFormat`'s default bottom valign)
  and f = 0.5 for widgets (egui's `override_text_valign` default, centre).

So painted text at the top of its box is one pixel higher than Qt's at 9, 12
(the default size) and 18 px, and widget text at 9, 21 and 23 px. Text centred
in a box (`Align2::*_CENTER`, the usual case in the panels) mostly comes out
level with Qt's after all: the shorter egui box is centred half a pixel lower.
egui has no per-face ascent or line height setting (`FontTweak` only shifts
by a fixed amount or a fixed share of the size, which cannot follow the
rounding), and `override_text_valign = TOP` would put the baseline right for
single-size text but raise smaller text mixed into a line by two pixels, so
neither is set. Where a panel's picture shows a one-pixel text offset, fix it
in that panel's layout (use the Qt height above for the box).

Not measured: Windows. Qt 6.5 on Windows draws through GDI with the system's
ClearType or grayscale setting; egui has no sub-pixel (ClearType) rendering,
and the picture there needs a Windows run of `tests/visual/text/run.sh`'s two
programs.

## Japanese, Chinese and Korean (item 274)

The bundled fonts (Open Sans, the symbol subsets, egui's own) have no CJK
glyphs. Qt falls back through the system's fonts (Yu Gothic or Microsoft
YaHei on Windows, Hiragino or PingFang on macOS, Noto CJK or whatever
fontconfig has on Linux), picking by script and the system locale. The
window does the same through eframe's `system_fonts` provider: only a
character no bundled font has is looked up, the font file is memory-mapped
and appended to the chain, so Latin text lays out exactly as above
(`crates/caspar-ui/tests/cjk_fonts.rs` checks the width). No CJK font is
bundled: a machine without one shows boxes, as the C++ client does.

Cost, measured on Linux (119 system fonts, WenQuanYi Zen Hei), release
build: the system fonts are listed on a background thread at start (under
1 ms here; hundreds of ms on machines with thousands of fonts, which the
first CJK label waits for if it comes sooner); the first frame with CJK
text takes about 1.2 ms more; resident memory grows by about 2 MB (the
font list, and the mapped pages of the glyphs drawn).

## Running it

```sh
sudo apt install qt6-base-dev cmake ninja-build xvfb python3-pil
tests/visual/text/run.sh            # the totals table above
VERBOSE=1 tests/visual/text/run.sh  # and every sample
```

To try another egui option, change it in `caspar_ui::theme` (or in
`tests/visual/text/src/main.rs` after `theme::apply`) and run it again. For
the panel numbers, render the panel's pictures as its own page says and run
`tests/visual/text/textdiff.py <cpp.png> <rust.png> <texts.txt>` on each.
