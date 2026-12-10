# Rundown file compatibility oracle

`build.sh <casparcg-client>` compiles `rundown_oracle.cpp` against the
original's `Core/Commands` (and what they include) and writes the corpus in
`crates/caspar-commands/tests/compat/`. Every file there was written by the
original's own code; `crates/caspar-commands/tests/compat.rs` proves the port
opens and saves each to the same bytes. Needs `qt6-base-dev`,
`qt6-5compat-dev` and `libboost-dev`; about a minute (the command objects are
cached in `build/obj`).

What it writes (`MANIFEST` lists every file and how the test treats it):

| Directory | What | How it is made |
|---|---|---|
| `rundowns/types/<TYPE>.xml` | one file per item type (45 commands and `GROUP`), each with variant A (every property off its default) and B (other values: precision, whitespace), and for a group a dropdown variant (a group is a dropdown only when it is not a shotbox) | File > Open of the generated items, then File > Save |
| `rundowns/defaults.xml` | every type at its defaults | the same |
| `rundowns/everything.xml` | every A at the top, a group of every B, inside it a group of every default (as deep as groups go), remote triggering on, a hard out | the same |
| `presets/<name>.xml`, `<name>.dropped.xml` | Save as Preset of four selections, as File > Export Preset writes them; the rows again after dropping the preset on an empty rundown (clone links dropped) | `copySelectedItems`, `exportPreset`, checked against `importPreset` |
| `autosave/copy-N.xml` | recovery copies for three rundown paths (MANIFEST has the stem the original names each file) | `autoSaveTo`, checked against `openAutoSaveCopy` |
| `edited/<name>.xml`, `<name>.saved.xml` | hand-edited and older files from `seeds.txt` (BOM + CRLF, `&#13;`, the single-`<invoke>` template, the `transtitionDuration` typo, duplicate trigger banks, three levels of groups, comments/attributes/CDATA, unreadable files) and what open + save makes of them | File > Open, File > Save; an unreadable file's `.saved.xml` starts with `<!-- error: ... -->` and holds what the tab kept |
| `coverage.txt` | every property of every type: default, A, B | |

How "every property" is reached: `seeds.txt` gives the base properties every
command has and the elements only written when set (transforms, template and
HTTP data, watch folders, simple mode...). Then every leaf the seeded item
writes that still has its default value is changed, one at a time, to the
first candidate value the original keeps. `audit.py` reads each command's
`readProperties` in the original and fails unless every element name it reads
appears in that type's file (names only read from older files must appear in
an `edited/` input).

The oracle also checks the original against itself: every generated rundown
opens and saves to the same bytes, an exported preset imports as the same
text, and a restored recovery copy saves to the rundown inside it.

Found while building it (in `docs/known-issues-in-cpp-client.md`, #30): a
carriage return inside a value is written raw and dropped by text mode on the
next open. Trigger banks: opening settles them the way `pasteXml` does, top
level rows and their children only, so a row inside an inner group keeps a
duplicate bank (`edited/duplicate-trigger-banks`).
