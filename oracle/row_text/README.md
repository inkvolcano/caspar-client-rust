# Row text oracle

What each rundown row shows, as text, in the original and in the port (work
item 411): every label and button text of every C++ `Rundown*Widget` (delay,
duration, channel badge, layer, device, remote trigger id, OSC time, group
type list, notes, bank and clone badges...), for every item type in every
state, compared row by row with what `caspar-panel-rundown` paints.

- `build.sh <casparcg-client>` builds `autoplay_oracle` (the autoplay
  timeline oracle, `oracle/autoplay`, `BUILD=` to reuse a build directory),
  writes the cases (`make_cases.py`) and runs each case in its own process
  (C++ KI 39: closing a rundown with linked clones crashes). It writes
  `crates/caspar-ui/tests/golden/row_text.{cases,transcript,ORIGINAL_COMMIT}`.
  About 25 s once the C++ is built.
- `cargo test -p caspar-ui --lib row_text_oracle` plays the same cases in the
  port's window (`crates/caspar-ui/src/row_text_oracle.rs`) and compares.
  `ROW_TEXT_CASE=<part of a name>` runs only matching cases.

## The cases

`make_cases.py` takes each type's two rows from
`crates/caspar-commands/tests/compat/rundowns/types/<TYPE>.xml` (every
property set, one with odd values) and adds a third, playable row on Studio A,
channel 1, layer 10 (clip `CLIPS/M_250`, ten seconds at 25 fps). Each case
reads the rows idle, then after Load, Play, Pause, Pause (resume), Stop, Play,
Next and Clear on the playable row, 300 ms after each step, while the fake
server sends its OSC every 200 ms.

- `type-<TYPE>`: all 46 types with Settings as a new database has them
  (Duration format human readable, video progress counting up, no drop-frame
  notation, in and out points shown).
- `ms-`, `timecode-`, `reverse-`, `dropframe-`, `noinout-`: Movie, Audio,
  Still, Template, Group and File Recorder with Delay/Duration in
  milliseconds, Duration format Timecode, Settings > Count video progress
  down, drop-frame notation, and in and out points hidden.
- `inout-MOVIE`, `inout-reverse-MOVIE` (Seek 50, Length 100) and
  `loop-MOVIE`.

## What is compared

`dumpTexts` in `oracle/autoplay/autoplay_oracle.cpp` prints each row of the
tree (in order, children of open groups after their group) and every
`QLabel` or button text in it that is on screen: visible, and not laid out at
zero size (the group's `labelDuration` is 0 by 0). Tooltips are printed as
`tip` lines but not compared yet. A group's type list is rich text; the test
reads it as the lines it shows ("1 Image").

The port's side draws `RundownPanel` headlessly and takes every text shape
inside each row's rectangle (from the AccessKit tree). Per row, the texts are
compared as a multiset: where the two clients put them is the visual sweep's
business (`tests/visual/rundown`).

## Known differences

`crates/caspar-ui/tests/golden/row_text.known` lists the rows that differ on
purpose, as the exact texts only one side shows; a rule that excuses nothing
fails the test. All are C++ display bugs the port does not copy
(`docs/known-issues-in-cpp-client.md` 75-77): the movie time display laid
out at zero width, badges that read "1-10" until a row is deselected, and
linked clones that keep showing their pre-sync notes and bank.
