# Right-to-left text, joined scripts and colour emoji

Hebrew and Arabic clip names, mixed-direction names, joined Arabic letters,
marks and emoji sequences lay out, move the cursor and delete as Qt does in
the C++ client (EL-13 in `docs/egui-limits.md`). egui 0.38 already shapes
with HarfRust (joined Arabic, Indic marks, ZWJ and flag emoji); the rest is a
patch on `epaint` and `egui` in `third_party/` (see `third_party/README.md`;
every hunk is marked `Patch (CasparCG client): bidi text (EL-13)`).

## What the patch does

- **Bidi (UAX #9).** `epaint` takes the levels of each paragraph from
  `unicode-bidi`, splits runs at level changes and shapes right-to-left runs
  right to left. Rows are broken in logical order, then each row is put in
  visual order (rules L1 and L2) after wrapping and elision. Text with no
  right-to-left letter takes the old path unchanged.
- **Direction.** `LayoutJob::text_direction` (`Auto` by default: the first
  strong letter, like `QLabel`, `QLineEdit` and `QPainter::drawText`), or
  forced `LeftToRight` / `RightToLeft`. LRE/RLE/LRO/RLO/PDF get the levels Qt
  gives them.
- **Alignment.** `LayoutJob::mirror_halign_in_rtl` mirrors left/right for
  right-to-left paragraphs. `TextEdit` sets it and puts a field whose text
  starts right to left on the right, as `QLineEdit` does
  (`QStyle::visualAlignment`).
- **Cursor.** `Row::x_offset` follows Qt's `QTextLine::cursorToX`: the
  position belongs to the run holding it, a boundary between runs of other
  levels takes the neighbour's edge, a ligature's carets split it evenly.
  `Row::char_at` is the inverse (nearest glyph, leading half before it).
- **Editing.** Left/Right step by grapheme and swap in a right-to-left field
  (Qt's logical move style); Delete removes a whole grapheme, Backspace one
  code point, as in `QLineEdit`.
- **Selection.** Mixed rows paint one rectangle per visual span of selected
  glyphs.

## Colour emoji

`caspar_ui::emoji_font` finds the system colour emoji font (fontique's
`emoji` generic family: Segoe UI Emoji, Apple Color Emoji, Noto Color Emoji)
on a background thread and installs `theme::fonts_with_colour_emoji`, which
puts it just before the bundled monochrome `NotoEmoji-Regular` (on Linux
before the bundled symbols, skipping what fontconfig has a text font for
first: `docs/emoji.md`). A machine without one keeps the monochrome emoji. A bitmap (`CBDT`) font is scaled to
Qt FreeType's size (`BITMAP_EMOJI_SCALE`).

## Oracle and test

`oracle/bidi_text/build.sh` (Qt only, no client checkout) runs Qt's text
engine on `oracle/bidi_text/cases.txt` with the subset fonts in
`crates/caspar-ui/tests/fonts/` and writes
`crates/caspar-ui/tests/golden/bidi_text/qt.txt`: `cursorToX` at every
grapheme boundary (auto and left-to-right paragraphs), and a `QLineEdit`
walked with the arrows, Delete and Backspace. `crates/caspar-ui/tests/bidi_text.rs`
checks the patched layout against it (2 px; glyph origins are whole pixels)
plus wrapping, selection and field alignment.

## Qt facts (6.4.2, measured)

- `QLabel`, `QLineEdit`, buttons and `QPainter::drawText`: auto direction;
  labels and fields mirror their alignment for right-to-left text.
- Item views (`QTreeWidget` rows): left-to-right base, left aligned.
- Qt 6.4.2 draws family, flag and skin-tone emoji sequences as the one
  picture the colour font has for them, as epaint does; the test checks their
  positions too (item 421 found the earlier note here wrong). Sequences whose
  first character comes from a text font are another matter: `docs/emoji.md`.

## Left to do

- Rows painted for item views (Rundown, Library and other tree/list rows)
  should lay out with `TextDirection::LeftToRight`, as `QTreeWidget`'s
  delegate does; they use `Auto` now, so a name that starts with Hebrew reads
  from the right inside its row.
- The status panels still paint 🔒 ⏱ ⏸ ⟳ as line icons
  (`panel-status/symbols-drawn-not-typed`); with colour emoji they could be
  typed as the C++ does (`docs/visual/status.md`).
