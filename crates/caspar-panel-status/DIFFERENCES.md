# caspar-panel-status: deliberate differences

Each was found by `oracle/status_panels` against the compiled original, or by
reading the source; the golden test checks the first three as differences.

- **Duration countdown without drop-frame notation.** The original builds the
  countdown from `QTime::fromString("00:00:00:00")`, which Qt rejects (only
  `HH:mm:ss[.zzz]` parses), so with UseDropFrameNotation off it showed `:00`
  for every duration. The port counts down as it does in drop-frame notation. <!-- difference: panel-status/duration-countdown-without-drop-frame-notation -->
- **HTTP log lines keep `%N` from URLs and labels.** `onResponse` and
  `onPlayoutAction` build their line with chained `QString::arg`, so a URL
  with `%3A` in it had the status code put into it (`a%3Ab` became `a200Ab`,
  and the line ended `→ %4`), and a label like `50%2 off` swallowed the
  channel. The port writes the URL and label as they are. <!-- difference: panel-status/http-log-lines-keep-n-from -->
- **Performance figures on every system.** The original read CPU and memory
  through the Win32 API and showed N/A on macOS and Linux. The port reads them
  with the `sysinfo` crate everywhere, as the same percentages of the whole
  machine (all cores). <!-- difference: panel-status/performance-figures-every-system -->
- **The clocks turn over on the second.** `ClockWidget` updates from a
  1000 ms `QTimer` (a coarse timer, 5 % slack) started whenever the panel was
  made, so the C++ digits change anywhere within the second, up to a second
  after the real time, and now and then skip or repeat a second (known issue
  99). The port redraws at each whole second (`clock::until_next_second`).
  Everything else on the Clock and Duration panels is drawn as the C++
  widgets draw it: `docs/visual/clocks.md`. <!-- difference: panel-status/clocks-turn-over-on-the-second -->
- **Unknown stored time zones.** A `ClockTimezone1/2` value Qt does not know
  gave an invalid `QTimeZone`; the port shows UTC for it. Every value the menu
  writes reads back as in Qt (checked by the oracle). <!-- difference: panel-status/unknown-stored-time-zones -->
- **Symbols drawn, not typed.** ≡, 🔒, 🔓, ⏱, ⟳, ⏸, ▲, ▼, 🖼 and ✎ are painted
  (`icons.rs`) because egui's bundled fonts have none of them. The model keeps
  the original glyph text. <!-- difference: panel-status/symbols-drawn-not-typed -->
- **Status bar messages are read as rich text, as the original's label does,**
  but only as far as a message can go: tags are dropped (an unclosed `<`
  swallows the rest), `<br>` breaks the line, comments go, entities use Qt's
  table (including its `&and;`/`&or;` code points) and white space collapses.
  `oracle/status_bar` checks 343 messages against Qt 6.4's `QTextDocument`.
  Block tags (`<p>`, `<div>`, lists, tables, `<pre>`) and `<img>` are not laid
  out as Qt does, and colours or fonts given in the HTML are ignored; no
  message the client sends has them. <!-- difference: panel-status/status-bar-messages-read-rich-text -->
- **The reference-picture hover** shows the decoded picture the host hands in
  (a texture), the note and the hint, instead of Qt's tooltip HTML. <!-- difference: panel-status/reference-picture-hover -->
- **Process menu actions** run after the confirmation is answered in an egui
  modal; the original's per-action `QMessageBox` texts are kept word for word. <!-- difference: panel-status/process-menu-actions -->
- **No stand-ins left.** Log lines, the channel badge colour, the
  reference-picture marks, the server process rules and the core events are
  `caspar_common`, `caspar_updater::process_control` and `caspar_core::events`.
  The panel keeps a `ProcessControl` trait so it can be tested with pretend
  processes; `caspar_updater::process_control::System` implements it. The
  badge colour now goes through `ChannelBadge`'s single-precision `fromHslF`
  path and reads the client-wide channel colour settings; over channels
  0-999 at the default settings it gives the same colours as before. <!-- difference: panel-status/no-stand-ins-left -->
- **Help > Show Log keeps a character the client was still writing.** The
  viewer reads today's log every two seconds while the client writes it. The
  original decodes each read on its own (`QString::fromUtf8`), so a character
  cut by the read (an accented clip name, a non-Latin label) became U+FFFD
  marks for as long as the viewer was open. The port holds the cut bytes for
  the next read (`qtcompat::utf8::Utf8Decoder`). <!-- difference: panel-status/log-viewer-reads-split-characters-whole -->
