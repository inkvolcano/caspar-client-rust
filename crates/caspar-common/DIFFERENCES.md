# caspar-common: deliberate differences from the C++ client

## Batch B (media, audio and templates)

- **Reference images are encoded by the `image` crate, not Qt's codecs**
  (`reference_image`). A picture this client stores has the same size, the same
  format (JPEG quality 85, or PNG when it has an alpha channel) and the same
  data-URI shape as one the C++ client stores, but the JPEG/PNG bytes come from
  a different encoder and the downscale uses a triangle filter rather than Qt's
  smooth transformation. Pictures written by either client read in both, and
  the hover HTML around them is byte-identical (checked by the oracle). <!-- difference: common/reference-images-encoded-image-crate-not -->
- **A lone UTF-16 surrogate in JSON reads as U+FFFD** (`qt_json`). Qt keeps
  `"\ud800"` as that code unit; a Rust `String` cannot hold one.
  `qt_json::parse_as_utf8` reads it as the `?` that `QString::toUtf8` writes,
  for callers that only send the strings on (the OSC WebSocket listener, whose
  oracle checks it). Everything else
  about Qt's JSON reader and compact writer (lenient escapes, sorted keys, last
  duplicate wins, integer/double split, number formatting, error wording) is
  ported and checked against Qt 6.4.2. <!-- difference: common/lone-utf-16-surrogate-json-reads -->
- **`%N` inside names is not re-substituted** (as everywhere in the port): NDI
  source names, presenter URLs and template data are formatted directly rather
  than through chained `QString::arg`. The same goes for the server name in the
  reference capture messages and the transition, tween and direction words of
  the NDI Input command (caspar-preview's differential test skips those cases). <!-- difference: common/n-inside-names-not-re-substituted -->

## Batch C (app, layout, release and server config rules)

Checked by `oracle/common_batch_c/build.sh`, which runs the original headers
(Qt 6.4.2) over about 21,000 inputs; `tests/oracle_batch_c.rs` replays them all
and every output matches.

- **`%N` inside fields is not re-substituted** (`client_release::record_text`,
  `server_releases::unique_folder`). The original builds the download record
  and the "name (2)" folder with chained `QString::arg`, so a tag, asset or
  folder name holding `%1` would have it replaced by the next field. The port
  writes each field as it is. <!-- difference: common/n-inside-fields-not-re-substituted -->
- **Equal keys keep their input order** where the original uses `std::sort`
  (dump files by date, builds by date, release notes by version, nightly
  branches). `std::sort` leaves ties in an unspecified order; the port's sort
  is stable. `ServerConfigSchema::check` used `std::stable_sort` and is the same. <!-- difference: common/equal-keys-keep-their-input-order -->
- **Half a surrogate pair becomes U+FFFD** (`layout_preset::sanitise_name`).
  Cutting a name at 60 UTF-16 units can split an emoji; Qt keeps the high half,
  which a Rust `String` cannot hold. Qt writes that half as U+FFFD when it saves
  the name as UTF-8, so the stored text is the same. <!-- difference: common/half-surrogate-pair-becomes-u-fffd -->
- **The config reader is a re-implementation of `QXmlStreamReader`, not a
  port of its generated parser** (`xml_stream.rs`, used by
  `server_config_xml::parse`). Well-formed files read the same, and every
  damaged file in the oracle (each cut of the shipped config and a large one,
  plus 600 with a character dropped, and 84 hand-picked edge cases in
  tests/golden/xml_edge) gives Qt's error text and line number. Not matched:
  a document under 4 bytes cut off after a line break (`<a\n`), where Qt
  reports line 1. Element names are checked with Unicode's letters, digits
  and marks where Qt uses XML 1.0's tables (Unicode 2.0): a letter added to
  Unicode since then is a valid name here and not in Qt.
  For damage the oracle does not cover, the message can be worded differently
  from Qt's (Qt lists the tokens its LALR tables expected). Entities declared in
  an internal DTD subset are expanded as plain text, never re-read as markup. <!-- difference: common/config-reader-re-implementation-qxmlstreamreader-not -->
- **Server config whitespace in values survives a save**
  (`server_config_xml::escape_text`, `escape_attribute`). The original writes
  a tab, line feed or carriage return in an attribute, and a carriage return
  in element text, as the raw character; an XML reader reads those back as a
  space (attributes) or a line feed (text), so a value written in the file as
  `&#9;`, `&#10;` or `&#13;` changes the first time the config editor saves
  it. The port writes them as character references, so `write(parse(x))` is
  stable. Found by the `server_config_xml` fuzz target; the oracle record for
  it is listed in `tests/oracle_batch_c.rs` (`DELIBERATE_XML`). C++ note:
  docs/known-issues-in-cpp-client.md #31. <!-- difference: common/server-config-whitespace-values-survives-save -->
- **Server config namespaces survive a save** (`server_config_xml::parse`,
  `Node::prefix`). The original builds each node from `QXmlStreamReader::name()`
  (the local name) and `attributes()` (which leaves out `xmlns` and
  `xmlns:p` declarations), so `<a xmlns:p="v" p:c="1"><p:e/></a>` is written
  back as `<a p:c="1"><e /></a>`, which no longer parses ("Namespace prefix
  'p' not declared"). The port keeps the declarations as attributes (in file
  order) and writes the element prefix back; lookups still go by local name,
  as before. Found by the `server_config_xml` fuzz target; the oracle record is
  listed in `tests/oracle_batch_c.rs` (`DELIBERATE_XML`). C++ note:
  docs/known-issues-in-cpp-client.md #32. <!-- difference: common/server-config-namespaces-survive-save -->
- **An invalid `QDateTime` is `None`** (`startup_guard`, `server_releases`):
  same decisions, different representation. <!-- difference: common/invalid-qdatetime-none -->

## Stamps in the skipped hour (item 146)

`rundown_versions::version_time`, `media_listing::date_from` and
`startup_guard::parse_marker` return the wall time a stamp names as a
`NaiveDateTime`. When that wall time falls in the local spring-forward gap,
`QDateTime::fromString` is invalid, so the original drops the rundown version
from the list, shows no date for the media file, and reads the start marker
as undated. The port keeps the wall time. The client's own clock never writes
such a stamp; only a file from another time zone (or a server whose clock is
in one) can carry it. `crates/caspar-ui/tests/locale_time.rs` checks that
these are the only stamps where the two differ.

## JSON readers moved onto qt_json (item 331)

- **Layout presets and release lists read JSON as Qt does** (item 331). Moved layout
  presets (`layout_preset::deserialise`) and GitHub release lists
  (`server_releases::parse_github_releases`) from serde_json onto `qt_json`,
  with 600 more cases built to tell the two apart (unknown escapes such as
  `C:\CasparCG`, a byte order mark, raw control characters, `1e400`, trailing
  commas and garbage, repeated keys); about 100 of them were read differently
  by serde_json and now match the original. <!-- difference: common/presets-releases-read-qt-json -->

## Found by the random differential check (item 168)

`tests/differential.rs` replays about 23,500 random inputs through the
original (`oracle/common_differential/build.sh`). Fixed on the way: Qt JSON
key order for a key opening with a BOM and a backslash ending the input;
server config XML now refuses control characters, U+FFFE/U+FFFF and
references to them, scans names to the next delimiter as Qt does (so
`<a{b>` is "Invalid XML name."), takes `<!DOCTYPE` inside and after the root
element, checks repeated attributes after the whole tag, and words the `<`,
`<!`, `</`, `<?` and XML declaration errors as Qt does. What is left:

- **Server config error wording** (`server_config_xml::parse`). On a
  malformed file both refuse, and a file both accept is written back the
  same, but for rarer malformations (a `<` inside the XML declaration's
  values, a broken character or entity reference, a name with a stray
  control character) the message or line is not Qt's: Qt's messages come
  from its generated LALR grammar, which the hand-written reader only
  follows for the common cases. 47 of the 2,000 random documents; the test
  fails if that number grows. <!-- difference: common/server-config-error-wording -->
- **The as-run line after a refused command** is not compared: the client
  writes one only after `AsRun::fromCommand` accepted the command
  (AsRunLogWriter.cpp:69); the oracle also calls `csvLine` with the
  half-filled entry a refusal leaves. <!-- difference: common/as-run-line-refused-command-not-compared -->

## Programs the client owns (`child_process.rs`)

- **Letting go of a running program waits 20 ms at most.** `~QProcess` kills
  the program and waits up to 30 s for it on the thread that deletes it,
  which for a Shell Command row or the preview is the GUI thread.
  `TrackedChild` kills it, waits `DROP_WAIT` (20 ms), and leaves the rest of
  the wait to a `child-reaper` thread; the program stays tracked, so the
  quit sequence still waits for it. <!-- difference: common/tracked-child-drop-waits-briefly -->

## Scroll bars, rows and focus (`qt_chrome`, item 385)

- **A rounded scroll bar handle's ends are antialiased by sampling**
  (4 x 4 per pixel) where Qt computes exact coverage: the few pixels of
  Curve's and Light's handle ends differ by a few levels. <!-- difference: common/qt-chrome-handle-end-antialiasing -->
- **Keyboard focus is drawn where Qt draws none.** The Qt-style controls
  (`caspar_widgets` push buttons, combo boxes, check boxes) put a 1 px frame
  round the focused control, in the selection colour (white in Flat and
  Curve, 34 grey in Light; the highlight under high contrast), so keyboard
  users can see where they are; the client's sheets have no `:focus` rule
  and Qt draws nothing. egui's own widgets show their normal look when
  focused and the pressed look only while a mouse button is down
  (ui/egui-active-press-and-focus). <!-- difference: common/qt-chrome-focus-pressed-look (no test: a painted frame only) -->
- **Template Push keeps egui's scroll bars.** The C++ Push tool sets no
  style sheet, so its bars are the platform style's (Fusion on Linux, with
  arrow buttons); the Rust tool installs no Qt chrome and `show_qt` falls
  back to egui's own bars there rather than drawing the client's Flat bar
  outside its lists. <!-- difference: common/qt-chrome-push-egui-bars (no test: a whole-window look, covered by the visual sweep) -->

## Where lists scroll to (item 424, `scroll_to.rs`)

Checked by `oracle/scroll_to/build.sh` (Qt 6.4.2 item views and plain text
views as the C++ client sets them up); `tests/scroll_to.rs` replays it.

- **The delay before a pressed row is scrolled into view uses Qt's default
  double-click interval, not the system setting** (`delayed_auto_scroll_ms`).
  Qt waits `QApplication::doubleClickInterval() + 100` ms, and on Windows and
  macOS reads that interval from the system (`GetDoubleClickTime`,
  `NSEvent.doubleClickInterval`). The port uses each system's default, 500 ms,
  and the generic Unix theme's 400 ms elsewhere, so the scroll comes the same
  time after the press unless the operator changed the system's double-click
  speed. <!-- difference: common/delayed-scroll-default-double-click -->

## Wayland window frame (`src/wayland_frame.rs`; item 390)

- **A right click on the drawn title bar opens no window menu.** Qt's
  bradient frame asks the compositor for its window menu
  (`xdg_toplevel.show_window_menu`); egui has no viewport command for it,
  so the click does nothing. Moving, resizing and the three buttons behave
  as Qt's. <!-- difference: common/right-click-drawn-title-bar-opens -->

## Mnemonics (`mnemonic`, item 422)

Checked by `oracle/mnemonics/build.sh` (Qt 6.4.2, mnemonics on and off);
`tests/mnemonics_oracle.rs` replays every case and they all match.

- **Letters in an open menu read only the menus drawn with
  `mnemonic::menu_letters`**: the Activity ≡ menu, File > Open Recent Rundown
  and the window's own menus (where the C++ client has `&` texts: Big & Bold
  Mode, an Open Recent path, "Undo Drag & Drop"). Other context menus have no
  `&` text, so on Windows and Linux a letter does nothing there in both
  clients; on macOS Qt's type-ahead search (`SH_Menu_KeyboardSearch`) is
  missing in those menus until every menu entry is drawn by one helper
  (caspar_common::menu, PR #366). <!-- difference: common/menu-letters-only-in-mnemonic-menus -->
- **A disabled menu entry takes no part in menu letters.** Qt highlights a
  disabled entry whose mnemonic is typed (it cannot trigger it); no C++ menu
  has a disabled entry with an `&`. <!-- difference: common/menu-letters-skip-disabled-entries -->
- **A window hotkey on a mnemonic's key always takes the first turn.** Qt
  orders identical shortcuts by when they were registered. The C++ client
  loads its hotkeys at start, before a rundown tab gets its file name, so the
  hotkey's turn comes first there too (oracle cases `hotkey-first`); but after
  Settings changes a hotkey, the C++ registers it again, after the open tabs,
  and the tab then gets the first turn until the tab is renamed or reopened.
  The port always gives the hotkey the first turn. <!-- difference: common/mnemonic-hotkey-turn-order -->

## Release notes Markdown (`markdown`, item 328)

Checked by `oracle/markdown/build.sh`, which runs Qt's own
`QTextEdit::setMarkdown` (as `UpdateDialog` and `ServerDownloadDialog` call it)
over the real release bodies from casparcg-builds and the build 322 notes;
`tests/markdown.rs` holds every block and fragment to it, and
`tests/visual/release-notes/run.sh` puts the pictures side by side
([docs/visual/release-notes.md](../../docs/visual/release-notes.md)). The
oracle runs Qt 6.4.2; the Windows client ships Qt 6.5.3.

- **Raw HTML in the notes is dropped.** Qt 6.4's importer loses the rest of the
  paragraph, and every block after it, once an inline tag such as `<br>`
  appears; the port keeps the text and drops only the tags. Release notes hold
  no HTML. <!-- difference: common/markdown-raw-html-dropped -->
- **Two Qt 6.4 importer slips are not copied.** A task list item's tick mark
  stays on every block after it (it shows nowhere, as only list items draw
  one), and a table straight after a horizontal rule gets an empty first cell
  with its header text in a block of its own. The port marks only task items
  and reads that table like any other. <!-- difference: common/markdown-qt-6-4-slips-not-copied -->
- **Links in release notes open in the browser.** The original's notes box is
  a read-only `QTextEdit`, whose only interaction is selecting text, so a link
  there is blue but does nothing on a click (checked by the oracle). The port
  opens it in a new browser tab and shows a hand pointer over it. nick's
  decision (2026-12-10). <!-- difference: common/markdown-links-open -->

## Context menus from the keyboard (item 423, `context_key.rs`, `text_menu.rs`)

See `docs/parity/context-menu-keys.md` for the Qt rules followed.

- **A right click on a spin box that is not being typed in opens no menu.**
  Qt opens the spin box menu on any right click. An Inspector number field
  is an egui `DragValue`, which becomes a text field only once it has the
  focus (Tab or a click), and only then does it have the menu, from the
  Menu key or a right click. <!-- difference: common/spin-box-right-click-needs-focus (no test: an egui limit, DragValue draws no text field to open the menu on until it has the focus) -->
- **A spin box menu's entries run as the keys egui fields take.** Qt calls
  `QLineEdit::undo()` and friends; the Rust spin box menu replays Ctrl+Z,
  Cut, Copy, Paste, Delete or Ctrl+A to the `DragValue`'s field, so what
  each entry does is what that key does there (egui's undo groups typing
  differently from Qt's). Text fields are `TextField`s, whose menu calls
  Qt's ported engine directly. <!-- difference: common/text-menu-entries-are-keys -->
- **In a spin box Redo is lost once the cursor moves.** egui's field undo records the
  cursor with the text, so moving the cursor after an Undo drops what Redo
  could bring back; Qt keeps it until the next edit. The menu's Undo and Redo
  are enabled only when they would change the text, as in Qt, and one Undo
  skips the cursor-only steps egui keeps in between. <!-- difference: common/text-menu-redo-lost-on-cursor-move (no test: an egui limit in TextEdit's undoer; the enable rule is tested by undo_and_redo_count_only_text_changes) -->

## Left for later (item 423)

- Menus opened from the keyboard and the text field menus use egui's menu
  look until PR #366 (`caspar_common::menu` drawn like QMenu) merges; then
  `context_key::popup` and `text_menu` draw their entries with it. <!-- difference: common/menus-opened-from-keyboard-text-field -->
## Tooltips (item 402)

- **A tooltip stays inside its own window** (`tool_tip`). Qt's `QTipLabel` is
  a top-level window of its own: `placeTip` flips it left or up at the edge of
  the screen under the pointer, and plain text wraps only when it is wider
  than that screen. egui draws a tooltip inside the window it belongs to, so
  here it flips at the edge of the main window or of the dialog's own OS
  window, a plain tip wider than that window wraps at its width, and a tip in
  a small dialog cannot run past the dialog's edge. Where the window has room
  the tip sits exactly where Qt puts it (pointer + 2 px, one cursor height
  down). <!-- difference: common/tooltips-stay-inside-their-window -->
