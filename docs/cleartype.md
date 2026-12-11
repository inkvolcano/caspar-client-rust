# ClearType text on Windows

The C++ client (Qt 6.5) draws text on Windows with ClearType when the system
uses it, which is the Windows default. egui draws grey anti-aliased text only,
so the Rust client looked softer and differently coloured at the glyph edges.
This closes EL-12b in `docs/egui-limits.md`.

## What Qt does

From the Qt 6.5.3 sources:

- **When**: `QRasterPaintEngine::clearTypeFontsEnabled()` is
  `SPI_GETFONTSMOOTHINGTYPE == FE_FONTSMOOTHINGCLEARTYPE`, read once. Nothing
  else (not `SPI_GETFONTSMOOTHING`) is consulted. Opaque window surfaces get
  the 32-bit (`Format_A32`) glyph cache, so every widget's text is ClearType.
- **Glyphs**: at 100 % GDI draws the glyph with ClearType at contrast 1000
  (`QWindowsFontEngine::alphaRGBMapForGlyph` sets it for the call), which gives
  a per-channel coverage mask without GDI's own contrast. At other scales
  DirectWrite draws it (natural symmetric ClearType). The stripe order is the
  system's.
- **Blend**: `qt_alphargbblit_argb32` blends each channel in the gamma
  `QWindowsFontDatabase::fontSmoothingGamma()`: `SPI_GETFONTSMOOTHINGCONTRAST
  / 1000`, 1.4 when that is outside 1-5, 1 when the call fails. That is
  `dst = (text^g * c + dst^g * (1 - c))^(1/g)` per channel.

## What the Rust client does

- `third_party/epaint` (`text/lcd.rs`): with sub-pixel text on, each outline
  glyph is rendered at three times its width and run through FreeType's
  default LCD filter (`08 4D 56 4D 08`, the usual ClearType-like filter), one
  coverage value per channel. The atlas stores it with alpha 0, which no
  premultiplied colour has, so the painter can tell it apart. Colour glyphs
  (emoji) stay as they are.
- `third_party/egui_glow` (`lcd.rs`, `shader/fragment.glsl`): a second program
  with dual-source blending (OpenGL 3.3). Output 0 is the colour, output 1 the
  opacity per channel, and the blend is `dst = src0 + dst * (1 - src1)`. The
  shader turns each channel's coverage into the opacity that makes this equal to
  Qt's gamma blend, given a background.
- `crates/caspar-ui/src/theme/cleartype.rs` reads the three settings with
  `SystemParametersInfoW` exactly as Qt does, checks the window's OpenGL
  context can blend per channel (`CasparApp::new`), and sets it from
  `theme::apply`.

## The one difference from Qt

A GPU blend unit cannot read the colour it blends onto, so the gamma step
assumes one: under light text the theme's window colour (Flat and Curve),
under dark text white, and on Light the other way round. Text on
exactly that background matches Qt's formula to one grey level
(`caspar-cleartype`'s `on_the_assumed_background_the_blend_is_qts`). On other
backgrounds (selected rows, buttons) the edges differ by a few levels, about
as much as the gamma itself changes them. At contrast 1200 (gamma 1.2) that
is at most a couple of levels.

## When it is off

- Font smoothing type is not ClearType (standard or none): grey text, as Qt.
- macOS and Linux: grey, as Qt (Qt's ClearType path is Windows only).
- No OpenGL 3.3 context: grey, with `Sub-pixel text is off: ...` in the log.
- Drawn with wgpu (OpenGL could not be used at all: Remote Desktop without a
  GPU, the Basic Display Adapter; docs/software-rendering.md): grey. The
  sub-pixel path is in the patched egui_glow painter only, so there is no
  `Sub-pixel text is off` line; the log says `Drawing the window with wgpu`.
- Changing the ClearType setting while the client runs takes effect on the
  next start, as in Qt (which reads it once).

## Tests

- `third_party/epaint/src/text/lcd.rs`: filter weights, stripe order, edges.
- `third_party/egui_glow/src/lcd.rs`: the opacity formula against Qt's.
- `tests/cleartype` (`cargo test -p caspar-cleartype`, under `xvfb-run` on
  Linux): a real OpenGL window (Mesa) draws white, black and coloured text at
  9, 12 and 18 px with ClearType on; every text pixel is compared with a CPU
  model of the shader and blend (within 2 levels, the eight-bit rounding of
  overlapping glyphs), and white/black text must show colour fringes, so a
  fall-back to grey fails. `CLEARTYPE_SHOT=<file.ppm>` saves the window.
- `caspar-ui` `theme::cleartype`: Qt's gamma rule, on/off, stripe order,
  theme backgrounds; on Windows CI, that the settings can be read.

The Windows side by side with the Qt client (item 386's
`text-render-windows.yml` captures) is the visual check.
