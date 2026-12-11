# Emoji on Linux (item 421)

What the C++ client draws in colour on a Linux desktop, and how the Rust
window does the same. Builds on the colour emoji font of EL-13
(`docs/bidi-text.md`, `caspar_ui::emoji_font`).

## How Qt picks the font (measured, Qt 6.4.2)

The C++ client's text is Open Sans (an application font). Qt takes every
character Open Sans lacks from the **first font in fontconfig's fallback order
that has it** (`QFontconfigDatabase::fallbacksForFamily`: Open Sans is not a
system family, so fontconfig substitutes `sans-serif`). Qt 6.4 has no emoji
presentation rules: `U+FE0F` does not ask for the colour font. So on a desktop
with DejaVu Sans (every distro's default sans-serif) and Noto Color Emoji:

| Drawn | Characters | Why |
|---|---|---|
| black and white | `❤` `❤️` `⚡` `⚠` `⚠️` `☀️` `☕` `😀` and the other smileys, `©` `™` `‼` `↔` | DejaVu Sans has them and comes first |
| colour | `⏳` `⏱` `⏭` `⏸` `⏺` `✅` `❌` `➕` `⭐` `⛅` `🎬` `🔴` `📷` `🔊` `🔁` `🫠` | only the emoji font has them |
| colour, one picture | `👨‍👩‍👧` `🇳🇱` `👍🏽` `✋🏿` `🏴󠁧󠁢󠁳󠁣󠁴󠁿` | every character of the sequence is in the emoji font, whose ligature joins them |
| as parts | `🏳️‍🌈` `❤️‍🔥` `1️⃣` `#️⃣` | the first character comes from DejaVu Sans or Open Sans, the rest from the emoji font |

`⏳` is in every rundown row's delay column, so the difference was on screen
all the time: before this item the window drew it from the bundled
`CasparSymbols` (black and white).

Window titles are no difference: Qt (xcb) and winit both set `_NET_WM_NAME`
(`UTF8_STRING`) and `WM_NAME` (`STRING`, the same UTF-8 bytes) on X11, and
`xdg_toplevel.set_title` on Wayland, and the window manager draws the title
with its own fonts. Checked with `xprop` on a Qt 6.4.2 window and winit's
`set_title_inner`.

## What the window does

- `emoji_font::find` (Linux and the BSDs, `FOLLOWS_FONTCONFIG`) walks
  fontique's `sans-serif` list, which is fontconfig's sort, up to the colour
  font, and records every character of the colour font that a text font before
  it has (`emoji_font::text_first`, over U+00A0–U+33FF and the emoji planes).
  It goes into the font's `FontTweak::skip_in_fallback`.
- `theme::fonts_with_colour_emoji` puts the colour font in front of the bundled
  symbols on Linux. A character it skips falls through to `CasparSymbols` and
  `NotoEmoji-Regular`, black and white as in Qt (the glyph shapes are the
  bundled fonts', `ui/symbols-emoji-come-from-bundled-fonts`).
- Windows and macOS keep EL-13's order (colour font just before the monochrome
  emoji): their Qt fallback is not fontconfig's and is not measured here.
- `Options::no_system_emoji` keeps the system font out (the e2e snapshots).

### epaint patch

`third_party/epaint` (hunks marked `colour emoji where Qt draws them (item
421)`):

- `FontTweak::skip_in_fallback`: sorted char ranges a face is passed over for
  when a family's chain is searched (`text/family.rs`).
- Emoji sequences (a cluster with ZWJ, `U+FE0F`, a keycap, a skin tone, tags or
  regional indicators) go to the first face that has every character when the
  face of their first character lacks one. Before, the rest was dropped:
  `❤️‍🔥` drew only the heart.

### Every symbol from Qt's font (item 377 leftovers)

Qt's fallback is not only for emoji: every character Open Sans lacks (`⚠`,
`🔒`, `🔌`, `🚫`, `⧉`, `⏳`, ...) comes from the first font in fontconfig's
order that has it. `emoji_font::fontconfig_fallbacks` runs `fc-match -s
"Open Sans"` (the `FcFontSort` Qt's `fallbacksForFamily` asks for), takes
one font per family in that order and `theme::fonts_with_fallbacks` puts
them all between the client's faces and the bundled symbols. The colour
font is in that list where fontconfig puts it, so `skip_in_fallback` is not
needed on this path. fontique's own `sans-serif` list is not fontconfig's
sort (it put Unifont before FreeSerif), so it is not used for the order.

`oracle/emoji_fonts/build.sh` also writes `qt_families.txt`: the family Qt
draws each of `symbols.txt` from with Inter, DejaVu Sans, FreeFont, Unifont
and Noto Color Emoji (`symbols.conf`); `crates/caspar-ui/tests/fallback_fonts.rs`
checks the window's chain picks the same family for all 48. Without
`fc-match` the window keeps the colour-font-only order above.

## Difference

`ui/emoji-sequence-drawn-whole`: `🏳️‍🌈` `❤️‍🔥` `1️⃣` `#️⃣` and other sequences
whose first character Qt 6.4.2 takes from a text font are drawn as the one
colour picture the emoji font has (as browsers, GTK and Qt 6.9's emoji
segmenter draw them), where the C++ client draws their parts. Matching Qt
would draw a heart and a flame side by side.

## Test

`oracle/emoji_fonts/build.sh` (Qt only) lays out every label of
`oracle/emoji_fonts/labels.txt` grapheme by grapheme with `fonts.conf` (DejaVu
Sans and Noto Color Emoji under the system's fontconfig rules) and writes
`crates/caspar-ui/tests/golden/emoji_fonts/qt.txt`: colour or not, and the glyph
count. `crates/caspar-ui/tests/emoji_fonts.rs` runs itself again with the same
`FONTCONFIG_FILE`, finds the colour font as the window does and compares
every grapheme. It skips on machines without `fonts-dejavu-core` and
`fonts-noto-color-emoji`; the Linux CI job installs both.

## Left to do

- The monochrome fallback `NotoEmoji-Regular.ttf` was subset without layout
  features, so on a machine with no colour emoji font ZWJ sequences and flags
  draw as parts. Re-subsetting with `--layout-features='*'` needs the
  upstream `NotoEmoji[wght].ttf` (google/fonts), which the container could not
  download.
- Grapheme-safe eliding of long tab titles comes with #305 (items 275-279).
