# Release notes: Qt's Markdown next to the port's

Check for Updates and Download CasparCG Server show release notes with
`QTextEdit::setMarkdown` in the C++ client (`UpdateDialog::showChosen`,
`ServerDownloadDialog::showBuild`). The port reads them with
`caspar_common::markdown` and draws them with `caspar_common::markdown::show`
(item 328).

- **What Qt builds**: `oracle/markdown/build.sh` runs Qt's own `setMarkdown`
  over `crates/caspar-common/tests/markdown/` (the distinct release bodies
  published on casparcg-builds, the build 322 notes, the head of CHANGES.md, a
  server download text and one file with every construct) and prints every
  block and fragment: heading level, list style, depth and number, task marks,
  code lines, quotes, rules, table cells and alignment, bold, italic,
  underline, strike, inline code, font size steps and link targets.
  `crates/caspar-common/tests/markdown.rs` holds the port to it line for line;
  every file matches.
- **How it looks**: `tests/visual/release-notes/run.sh` draws five of those files
  with Qt (Open Sans 12 px, Qt's default palette, 540 px wide, as the dialog's
  `QTextEdit` lays them out) and with the port, and finds the text lines in each
  picture.

| File | Qt height | Rust height | Qt lines | Rust lines | Mean line offset (px) | Largest (px) |
|---|---|---|---|---|---|---|
| features.md | 746 | 754 | 38 | 39 | 4.2 | 33 |
| release-285.md | 162 | 161 | 9 | 9 | 0.0 | 0 |
| release-289.md | 368 | 367 | 20 | 20 | 0.0 | 0 |
| release-320.md | 1210 | 1192 | 69 | 68 | 0.1 | 7 |
| server-download.md | 211 | 210 | 10 | 9 | 12.7 | 24 |

Where lines differ, a long paragraph wraps one word earlier or later (egui and
Qt measure Open Sans a fraction of a pixel apart, see [text.md](text.md)), or
the table in `features.md` has a pixel or two more padding per row. The
server download text's two-line count is a rule Qt draws in grey light enough
to count as no ink.

Qt facts the port follows, found by measuring:

- The importer gives paragraphs and list items 6 px margins, but a `QTextEdit`
  stacks the blocks with no space between them.
- A line is `ceil(ascent + descent)` of the font at its whole pixel size: 17 px
  for Open Sans at 12 px, 33 px for a level 1 heading (24 px).
- Headings step the size by Qt's HTML scale (2, 1.5, 1.2, 1, 0.8, 0.7 for
  levels 1 to 6) and are bold; `_text_` is underlined, not italic.
- The dialogs' `QTextEdit` is read-only, which leaves only
  `Qt::TextSelectableByMouse`: links are blue but do not open on a click. The
  port opens them in the browser, on purpose (`common/markdown-links-open`).

![features](release-notes/side-features.png)
![release 320](release-notes/side-release-320.png)
![server download](release-notes/side-server-download.png)
