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
| Hinting (`TextOptions::font_hinting`) | on, except on macOS, and on Linux off once any screen is scaled (`theme::font_hinting`, see [At 250 %](#at-250-) and [On Windows](#on-windows)) | Closest to Qt where Qt hints: Linux desktops (fontconfig's default `hintslight`) and Windows (Qt 6.5's GDI font engine). Core Text on macOS never hints, and unhinted egui is closest to unhinted Qt. On Linux Qt stops hinting when high DPI scaling is active, and so does the client; on Windows DirectWrite keeps grid-fitting. |
| Hinting target (`FontTweak::hinting_target`) | egui's default (smooth, normal, symmetric, linear metrics) | Every other target measured worse or the same. |
| Sub-pixel binning | on (egui's default) | Qt positions unhinted and `hintslight` glyphs at fractional x too; off is worse in every case. |
| Glyph colour transfer | `Off` (linear coverage) | Already so since the theme port; gamma 0.8, 1.25 and egui's dark default (2c - c²) all measure worse. |
| Font sizes | whole pixels, as the style sheets give them | Every `font-size` in the original's style sheets is whole `px` (8 to 14) and Qt asks FreeType for that size: there is nothing to round. |
| Advances and kerning (`epaint::text::whole_pixel`, a patch) | on Windows while no screen is scaled: every advance rounded to whole pixels, no kerning (`theme::whole_pixel_advances`); elsewhere fractional and kerned | Qt 6.5 draws with GDI there, which lays text out so; with DirectWrite (scaled screens), on Linux and on macOS Qt keeps fractions and kerns. See [On Windows](#on-windows). |

On Linux this is egui's default, so pictures made on Linux do not change;
the changes are unhinted text on macOS and on scaled Linux screens, and GDI
layout on Windows at 100 %.

## Glyph by glyph

`tests/visual/text/run.sh` draws the 16 lines of
[samples.txt](../../tests/visual/text/samples.txt) (status, log, Inspector and
Settings texts, every case, 10 to 16 px, Regular, Semibold and Bold) with Qt
(`oracle/text_render`, the client's own font files, left/top aligned as a
label draws them) and with egui (`tests/visual/text`, the theme's fonts and
options), and compares them band by band. egui's side is drawn without a
window: `tests/visual/text/src/cpu.rs` paints egui's meshes on the CPU the way
`egui_glow` does (gamma-space premultiplied blending, linear atlas sampling),
which equals a screenshot of a real window on Xvfb to within one grey level on
6 pixels (eframe's dithering), and works at any scale and on any OS. egui
rasterizes text itself from the bundled fonts, so its pictures are the same on
every OS; only Qt's side needs the OS it is measuring. Qt takes its hinting from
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

## At 250 %

Qt 6 scales every window by its screen's device pixel ratio, and as soon as
any screen's ratio is not 1 (`QHighDpiScaling::isActive()`, 125 % included,
for every window, also one on a 100 % screen) it changes how it draws text:

- Linux: fontconfig's hint style is replaced by none
  (`defaultHintStyleFromMatch` in `qfontconfigdatabase.cpp`), so
  `hintslight` and unhinted desktops draw the same.
- Windows: it leaves GDI for DirectWrite (`useDirectWrite` in
  `qwindowsfontdatabase.cpp`), in `CLEARTYPE_NATURAL` up to 16 device pixels
  and `CLEARTYPE_NATURAL_SYMMETRIC` above
  (`hintingPreferenceToRenderingMode`). Both still grid-fit Open Sans
  vertically (its `gasp` table asks for grid fitting at every size), so the
  glyphs stay hinted; only the advances become fractional.

`run.sh` draws Qt at 250 % as a window on such a screen paints
(`QT_SCALE_FACTOR=2.5`, a picture with device pixel ratio 2.5, painted in
logical pixels) and egui at `pixels_per_point` 2.5:

| Qt | Scale | Theme | egui hinting | Differing pixels | Mean grey difference | Luminance difference | Ink top / bottom / right (px) | Mean width error (px) | Same elision |
|---|---|---|---|---|---|---|---|---|---|
| hintslight | 250 % | Flat | hinted | 63471 | 2.758 | 2.758 | +0.06 / -0.81 / +0.50 | 0.39 | 15/16 |
| hintslight | 250 % | Flat | unhinted | 54893 | 2.302 | 2.302 | -0.06 / -0.50 / +0.44 | 0.39 | 15/16 |
| hintslight | 250 % | Light | hinted | 63417 | 2.704 | 2.704 | +0.06 / -0.38 / +0.50 | 0.39 | 15/16 |
| hintslight | 250 % | Light | unhinted | 54767 | 2.257 | 2.257 | -0.06 / -0.06 / +0.50 | 0.39 | 15/16 |
| unhinted | 250 % | Flat | hinted | 63471 | 2.758 | 2.758 | +0.06 / -0.81 / +0.50 | 0.39 | 15/16 |
| unhinted | 250 % | Flat | unhinted | 54893 | 2.302 | 2.302 | -0.06 / -0.50 / +0.44 | 0.39 | 15/16 |
| unhinted | 250 % | Light | hinted | 63417 | 2.704 | 2.704 | +0.06 / -0.38 / +0.50 | 0.39 | 15/16 |
| unhinted | 250 % | Light | unhinted | 54767 | 2.257 | 2.257 | -0.06 / -0.06 / +0.50 | 0.39 | 15/16 |

Qt at 250 % (Linux), egui unhinted, the difference ×3:

![](text/linux-2.5-light-unhinted.png)

Unhinted egui is closest to Linux Qt at 250 %, so the client follows Qt's
rule there (`caspar_ui::theme::font_hinting`, applied every frame from the
screens `ScreenClamp` reads): on Linux, hinting off once any screen is scaled.
On Windows hinting stays on at every scale, which measured closer (see
below). Where the OS does not list screens (Wayland), the window's own scale
decides.

At 250 % egui's ink starts on the same device row as Qt's (top +0.0) and ends
half a device pixel higher on average (a fifth of a logical pixel); widths
agree to 0.4 px per line as at 100 %. Line heights: Qt keeps its logical
`ascent + descent` in whole logical pixels (17 at 12 px, at any scale); egui's
row is `ascent + descent` rounded to device pixels (41 / 2.5 = 16.4 points),
so the same per-panel rule as at 100 % applies: take box heights from the Qt
numbers, not from the galley.

## On Windows

Qt 6.5.3 (the version the released client ships) drawn on a Windows 11 PC by
`oracle/text_render/windows.ps1` (Qt's MinGW build, same font code as the
MSVC one; ClearType on, contrast 1200, RGB), at 100 % (high DPI scaling off:
GDI) and with `QT_SCALE_FACTOR` 1.5 and 2.5 (DirectWrite). The captures are
committed in [text/windows-capture](text/windows-capture/), so the tables
can be made again on Linux; `.github/workflows/text-render-windows.yml` makes
the same files on a GitHub Windows runner. egui is drawn with the client's
options (its pictures do not depend on the OS).

| Qt | Scale | Theme | egui hinting | Differing pixels | Mean grey difference | Luminance difference | Ink top / bottom / right (px) | Mean width error (px) | Same elision |
|---|---|---|---|---|---|---|---|---|---|
| windows | 100 % | Flat | hinted | 23973 | 5.790 | 5.151 | -0.69 / -0.69 / -0.44 | 0.12 | 16/16 |
| windows | 100 % | Flat | unhinted | 24997 | 5.921 | 5.287 | -0.75 / -0.62 / -0.50 | 0.12 | 16/16 |
| windows | 100 % | Light | hinted | 22450 | 5.602 | 4.979 | -0.69 / -0.69 / -0.38 | 0.12 | 16/16 |
| windows | 100 % | Light | unhinted | 23504 | 5.727 | 5.116 | -0.75 / -0.62 / -0.44 | 0.12 | 16/16 |
| windows | 150 % | Flat | hinted | 41508 | 5.233 | 4.722 | +0.69 / +0.69 / +0.31 | 0.42 | 15/16 |
| windows | 150 % | Flat | unhinted | 42657 | 5.496 | 5.003 | +0.69 / +1.25 / +0.25 | 0.42 | 15/16 |
| windows | 150 % | Light | hinted | 39727 | 5.112 | 4.601 | +0.69 / +0.69 / +0.38 | 0.42 | 15/16 |
| windows | 150 % | Light | unhinted | 40818 | 5.358 | 4.865 | +0.75 / +1.25 / +0.31 | 0.42 | 15/16 |
| windows | 250 % | Flat | hinted | 65056 | 2.465 | 2.121 | -0.06 / -0.06 / +0.31 | 0.42 | 15/16 |
| windows | 250 % | Flat | unhinted | 66959 | 2.539 | 2.195 | -0.19 / +0.25 / +0.25 | 0.42 | 15/16 |
| windows | 250 % | Light | hinted | 62015 | 2.416 | 2.075 | -0.06 / -0.06 / +0.38 | 0.42 | 15/16 |
| windows | 250 % | Light | unhinted | 63919 | 2.489 | 2.150 | -0.19 / +0.25 / +0.38 | 0.42 | 15/16 |

| Qt at 100 % (GDI, ClearType) · egui hinted · difference ×3 | Qt at 250 % (DirectWrite) · egui hinted · difference ×3 |
|---|---|
| ![](text/windows-1-light-hinted.png) | ![](text/windows-2.5-light-hinted.png) |

What this shows:

- **Hinting stays on on Windows at every scale.** Hinted egui is closer at
  100 %, 150 % and 250 % (DirectWrite grid-fits vertically, as egui's hinting
  does). `theme::font_hinting` keeps it on there.
- **At 150 % and 250 %, Windows is as close as Linux**: grey difference 2.4
  at 250 %, widths within 0.42 px per line, 15 of 16 elisions the same.
- **At 100 % the client lays text out as GDI does.** GDI gives every glyph
  a whole-pixel advance (`round(advance × px / 2048)`) and applies no
  kerning: Qt's widths are exactly the sum of the rounded advances for every
  sample (checked with the font's `hmtx`). Before EL-12a, egui kept
  fractional advances and kerned, so lines differed by up to 10 px (14 px
  text: Qt 300, egui 290; 10 px: 237 against 231), 3 of 16 elisions cut
  elsewhere and the grey difference was 8.3 to 8.6. The patched epaint
  (`epaint::text::whole_pixel`, on through `theme::whole_pixel_advances` on
  Windows while no screen is scaled) now gives 15 of 16 widths to the pixel
  and 16/16 elisions, and the grey difference drops to 5.6 to 5.9 (table
  above). The one width left is the line with "→", 2 px narrower: Open Sans
  has no arrow, and Qt on Windows draws it from a system fallback font the
  client does not ship. `crates/caspar-ui/tests/gdi_text_widths.rs` pins
  this against the capture.
- **Qt's elision tie rule.** `QFontMetrics::elidedText` keeps a start of the
  text only while it is *narrower* than the width less "…"; a start that ends
  exactly there is cut too. With whole-pixel widths that tie is common (all
  three elisions above were ties), so epaint's `…` truncation (what
  `Label::truncate` and the ops dialogs use) takes the same rule, and drops
  the half pixel of slack it allows for rounded fractional widths while
  whole-pixel advances are on.
- **ClearType's colour is a small part of what is left**: before the advances
  were fixed the luminance-only difference (8.16) was almost the whole
  difference (8.31).
- **Baseline at 100 %:** egui's 12 px text sits one device pixel higher than
  GDI's (ink top -1); 10, 11, 13, 14 and 16 px are level. Same as on Linux:
  fix per panel with Qt's line metrics.
- **Gamma:** egui's `Gamma` transfer from 0.7 to 1.4 moves the 100 % grey
  difference by under 0.3 and only because lighter glyphs cover fewer of the
  misplaced pixels; at 250 % 1.0 is best. The transfer stays `Off`. Qt's
  ClearType blending gamma (contrast / 1000) is EL-12b's (PR #363).

What is left is in [egui-limits.md](../egui-limits.md) section 7 (EL-12a:
line height; EL-12b: ClearType).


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
sudo apt install qt6-base-dev cmake ninja-build python3-pil
tests/visual/text/run.sh            # the Linux tables above (100 % and 250 %)
VERBOSE=1 tests/visual/text/run.sh  # and every sample
# Windows: download the `text-render-windows` artifact of the
# "Text rendering (Windows)" workflow (Actions, or a PR touching
# oracle/text_render), unzip it, then
WINDOWS=path/to/artifact SCALES="1 1.5 2.5" LINUX= tests/visual/text/run.sh
```

The columns: differing pixels and mean grey difference as in the other
visual pages; luminance difference is the same on grey levels only (it leaves
out ClearType's colour fringes, so it measures shape); ink top / bottom /
right is where the drawn text starts and ends (Rust minus Qt, device pixels:
the baseline and the drawn width); same elision is whether a Qt-style
right elision at 60 % of Qt's width cuts at the same character.

To try another egui option, change it in `caspar_ui::theme` (or in
`tests/visual/text/src/main.rs` after `theme::apply`) and run it again. For
the panel numbers, render the panel's pictures as its own page says and run
`tests/visual/text/textdiff.py <cpp.png> <rust.png> <texts.txt>` on each.
