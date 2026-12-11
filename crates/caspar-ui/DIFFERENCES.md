# caspar-ui: deliberate differences

## Theme and fonts (`src/theme.rs`)

- **Gradients in egui widgets are flat.** Curve and Light paint buttons and
  tabs with two-stop `qlineargradient`s. egui's widget visuals take one fill,
  so they use the gradient's middle colour, the pixel Qt paints at the centre
  of the widget (checked to within one level by `tests/theme_oracle.rs`).
  Panels that paint by hand can draw the real gradient with
  `theme::paint_fill`. <!-- difference: ui/gradients-egui-widgets-flat -->
- **Unknown `Theme` values are Flat.** The C++ loads no stylesheet for a name
  without a folder and shows Qt's unstyled look; there is no unstyled look
  here, so Flat, the default of a new database, is used. <!-- difference: ui/unknown-theme-values-flat -->
- **egui's Ctrl +/- zoom is off.** The original has no zoom; the keys belong
  to the shortcut table. <!-- difference: ui/egui-s-ctrl-zoom-off -->
- **The OS light/dark setting does not change the look.** As with the Qt
  stylesheet, the chosen theme decides; egui's theme preference is pinned to
  the theme's own darkness. <!-- difference: ui/os-light-dark-setting-does-not -->
- **Text is blended linearly** (`FontColorTransferFunction::Off`) on every
  theme, as Qt's raster engine does. egui's dark-mode default draws Open Sans
  visibly heavier than the original. <!-- difference: ui/text-blended-linearly -->

- **Windows high contrast is followed** (`src/theme/high_contrast.rs`). The
  original's stylesheets set every colour, so high contrast changed nothing.
  The Rust client paints with the system colours (`GetSysColor`) while it is
  on, whichever theme is chosen, and re-reads the setting every 2 s.
  `CASPAR_HIGH_CONTRAST=1|white|0` forces it on any OS (used by the
  screenshot sweep). <!-- difference: ui/windows-high-contrast-followed -->
- **Links read on every theme.** The original painted links in Qt's default
  link blue; here they are the theme's accent, lightened or darkened just
  enough to reach WCAG AA on dialogs (`Palette::link`). <!-- difference: ui/links-read-every-theme -->
- **A ticked check box shows its tick in Light.** The C++ Light style sheet
  draws `QCheckBox::indicator` white and puts `CheckboxChecked.png`, a white
  tick, on it, so a ticked box looks empty (C++ known issue 98). Here the tick
  is drawn in the theme's text colour and reads on the box in every theme.
  nick chose this on 2026-12-10 (item 391). <!-- difference: ui/light-check-box-tick-shows -->
- **egui's own disabled widgets are faded, not restyled.** Qt paints a
  disabled control with its `:disabled` rules: a transparent fill, the same
  border and `QWidget:disabled { color }` text. egui fades a disabled widget
  as a whole, so the port sets the fade (`Palette::disabled_alpha`) so that
  text on the window comes out at exactly the disabled grey (128 on Flat and
  Curve, 160 on Light); its fill and border fade a little too. The Qt-style
  controls (`caspar_widgets`: push buttons, check boxes, combo and spin
  boxes) take the fade off and paint Qt's disabled look exactly (item 410,
  `theme/states.rs`). <!-- difference: ui/egui-disabled-widgets-faded -->
- **egui's own widgets show the pressed look on a focused widget while a
  mouse button is held elsewhere.** egui draws a widget `active` both while
  it is held and while it has keyboard focus; Qt shows `:pressed` for the
  press only and nothing for focus. `active` is therefore the normal look,
  and while a mouse button is down the `:pressed` look (`theme::follow_press`),
  so a held button looks as Qt's; for that moment a focused egui widget
  elsewhere shows it too. Under high contrast a focused egui widget is
  outlined in the highlight, as Windows draws focus. <!-- difference: ui/egui-active-press-and-focus -->
- **The dock tab bar grows with the font size.** 22 px at the 12 px default
  (24 in Curve, 26 for Curve's HTTP log), as the original; at other sizes
  Qt's font height or the tab's `min-height`, whichever is more, plus the
  panel's selected-tab padding and border, so it never drops under 22. <!-- difference: ui/dock-tab-bar-grows-font-size -->

## Colour text (`src/color.rs`)

- **Colour settings are read with the reader the original used for them**
  (item 330), no longer with one parser that took both `#aarrggbb` and
  `rgba()`. Preview border, active indicator and the PVW/STEP buttons go
  through `QColor(QString)` (`qtcompat::color::from_string`), so an
  `rgba(...)` or space-padded value there is invalid and the default is used,
  as in the original. Header, clock and Library section-line colours and the
  theme's style sheets go through Qt's style-sheet colour rules
  (`qtcompat::color::from_style_sheet`): `rgba(1, 2, 3)` without alpha is
  invalid, `rgba(1, 2, 3, 0.5)` is half transparent and `rgb(1.5, ...)`
  rounds, as Qt paints them. <!-- difference: ui/colour-settings-read-original-reader -->

## Keyboard (`src/shortcuts.rs`)

Under other keyboard layouts the shortcuts follow Qt's `possibleKeys`
(`egui_input::possible_keys`), checked against Qt's own xkb code on eight
layouts (`tests/keyboard_layouts.rs`, `oracle/keyboard_layouts`). While an
input method composes, its keys reach no shortcut, as in Qt
(`egui_input::Composition`). Where they differ:

- **A key whose character egui has no key for is the key at that place on a
  US keyboard.** egui-winit does this so Ctrl+C works on Cyrillic and Greek
  layouts (Qt does the same there). On Latin layouts Qt does not: Ctrl with
  AZERTY's `$` key does nothing in the original, here it is Ctrl+] (next
  rundown tab); Ctrl+AltGr with a letter is Ctrl with that letter here.
  The window cannot tell, because eframe passes on only egui's key. <!-- difference: ui/layout-keys-without-egui-key -->
- **On AZERTY the banks are Ctrl+& ... Ctrl+ç (the digit keys without
  Shift).** Qt makes them Ctrl+Shift with the digit key, where the digits
  are. egui reports AZERTY's Shift+& the same way as a US keyboard's Shift+2
  (`@`, which egui has no key for), so taking Shift off would also fire the
  banks from Ctrl+Shift+2 on US keyboards, where Qt fires nothing. <!-- difference: ui/azerty-banks-without-shift -->
- **No keypad flag, one Enter.** egui does not say whether a key came from the
  keypad, and reports Return and the keypad's Enter both as `Enter`. The Rust
  client sees every key as a main-keyboard key and every Enter as Return.
  Effects: the Key / Value dialog cannot be accepted with the keypad's Enter
  (use OK), and a hotkey stored with `Num+` (only possible by editing the
  database) never matches. Nothing else in the original tells the two apart. <!-- difference: ui/no-keypad-flag-one-enter -->
- **Ctrl+K and Ctrl+U never edit a text field.** Qt binds them to delete to
  the end and clear the line only on its plain X11 keyboard scheme (Linux
  with no desktop theme); on Windows and GNOME, and in the Rust client
  everywhere, they do nothing in a field. egui's own Emacs keys (Ctrl+H,
  Ctrl+K, Ctrl+U, Ctrl+W) are switched off to match; on macOS Control+H stays
  Backspace, as it is in Qt there (`shortcuts::egui_input::is_emacs_edit_key`). <!-- difference: ui/ctrl-k-u-never-edit -->
- **Text fields are treated as one-line fields.** egui says that a text field
  has the keyboard, not which kind, so the window uses `QLineEdit`'s rules for
  which keys the field keeps (`shortcuts::field`). A multi-line field also
  keeps Return, Tab and Up/Down in Qt; panels that host one can pass
  `Focus::TextEdit` themselves. <!-- difference: ui/text-fields-treated-one-line-fields -->

Kept on purpose, though odd (checked against Qt in `map.golden`):

- A key bound twice (two hotkeys, or a hotkey's primary and alt being the same
  key) is ambiguous: nothing fires, and the key is eaten. <!-- difference: ui/key-bound-twice-two-hotkeys-or -->
- With the panic double-Esc on, Esc does nothing while the rundown search bar
  is open: the panic's Esc and the search box's Esc are both live and Qt calls
  that ambiguous. Changing it would change which of the two an operator gets. <!-- difference: ui/panic-double-esc-esc-does-nothing -->
- In split view, holding Left or Right switches panes over and over (the
  double tap does not skip auto-repeat). <!-- difference: ui/split-view-holding-left-or-right -->

## Inspector, fonts and Server Status in the window (`src/host/inspector.rs`, `src/theme.rs`)

- **Stored data dropped on a template row is one undo step** ("Edit
  <item>"); the C++ `InspectorUndo` only sees gestures in the Inspector, so
  there the drop is not undoable. The Inspector's Invoke and Update play on
  the rundown's current row (`HostedPanels::ops_playout`). <!-- difference: ui/stored-data-drop-template-row-one-undo -->
- **Without a running client there is no event bus**, so a Library
  selection does not reach the Inspector in that mode (the examples). <!-- difference: ui/inspector-edits-what-basiccommand-carries (no test: only the examples run without a client) -->
- **Stored data added from the Library is one undo step of its own**
  ("Edit <item>"), recorded at once: a double click, a drop on a template row,
  or a drop on the Inspector's template data table. The C++ `InspectorUndo`
  only sees presses and keys in the Inspector, so there the change joined the
  field edit in progress, or was not undoable at all. <!-- difference: ui/stored-data-from-library-one-undo-step -->
- **Inspector network answers.** The Media line, NDI LIST and the
  expected-row box answer on worker threads and the panel polls them each
  frame; the original's callbacks arrive on the GUI thread instead, with the
  same texts. `NdiSourceQuery`'s "Could not reach the server: ..." uses Qt's
  wording for refused, closed and unreachable connections and "Unknown
  error" for anything else, where Qt has more cases. Without a running client the
  expected-row box answers "Sheets are not running in this window". <!-- difference: ui/inspector-network-answers -->
- **Symbols and emoji come from bundled fonts.** egui 0.38 no longer ships an
  emoji font, and the panels draw type icons and menu marks as text, so the
  shell bundles a FreeSerif symbol subset and Noto Emoji (see
  `assets/fonts/README`); `tests/glyphs.rs` fails if a panel draws a
  character no font has. <!-- difference: ui/symbols-emoji-come-from-bundled-fonts -->
- **An emoji sequence is drawn whole.** Qt 6.4 takes each character from the
  first font that has it, so on Linux `🏳️‍🌈`, `❤️‍🔥` and keycaps such as
  `1️⃣`, whose first character DejaVu Sans or Open Sans has, are drawn as their
  parts (a white flag and a rainbow). The window draws them as the one colour
  picture the emoji font has, as browsers and Qt 6.9 do. Which single emoji
  are colour or black and white is Qt's (`docs/emoji.md`). <!-- difference: ui/emoji-sequence-drawn-whole -->
- **Server Status without a database.** With one, its process control,
  sheet cache, relay, release checks and per-server listing refresh are the
  running client's (`hosted.rs`), and Connect, Disconnect and the channel
  locks belong to the device manager (the lock border is redrawn from it
  each frame). Without one (the examples) the window keeps the locks, no
  server is started or stopped, and the listing refresh does nothing. <!-- difference: ui/server-status-s-process-control-sheet -->
## Settings and the running client (`src/services.rs`, `src/settings_host.rs`)

- **Settings is caspar-panel-settings' dialog on the real database.** `DbBackend` is its
  `SettingsBackend` over `caspar_db::Database`; `CoreServices` its `SettingsServices`, real
  for the event bus (status bar, library refresh, auto refresh, OSC output, layout, units, undo
  limit), Test Connection, the relay, template push, the updater, the GPI box and keep-awake. <!-- difference: ui/settings-caspar-panel-settings-dialog-real -->
- **Sheets, the web server and the live run sheet are `caspar-sheets`** (`src/settings_services/sheets.rs`).
  One `SheetsServices` (registry, resolver, cache server, live run sheet) is made by `Services`
  and shared with the Sheets panel, as the original's singletons are, so a key or `local` flag
  written in Settings is what the panel and resolver read next. `restart_web_server` is stop
  then start; the start retries the port for up to a second while the old listener is dropped. <!-- difference: ui/sheets-web-server-live-run-sheet -->
- **The live run sheet reads a copy of the open rundowns** (`host/live_run_sheet.rs` `LiveViews`), taken
  at most every 250 ms while the setting is on, where the original walked the widgets on each
  request. Every pane's tabs are listed; the focused pane's current tab is the one on screen.
  Countdowns start from every `Execute`/`ExecutePlay` the on-air player acts on
  (`caspar_onair::Playout::take_executed` -> `note_executed`); the item is looked up by id in the
  open tabs, the first tab holding it wins. <!-- difference: ui/live-run-sheet-reads-copy-open -->
- **An audio row's clip time on the live run sheet lasts between OSC sets.** `RundownAudioWidget::clipTime`
  reads `oscTime`/`oscTotalTime`, which `fireProgressEvent` zeroes after every complete set, so the
  original shows an audio clip's countdown only when a request lands between a `file/time` and the
  message that completes the set. Here the last set heard while the row plays is kept for half a
  second (`CoreRundownVm::audio_progress`, the same check as a movie row's time display), so the
  countdown shows for the whole clip, as a movie's does. <!-- difference: ui/audio-clip-time-lasts-between-sets -->
- **The window follows the database after OK.** The configuration is reread, the appearance
  reloaded and the layout rebuilt, where the original reloads its style sheet and layout. <!-- difference: ui/window-follows-database-after-ok -->
  The theme, as in the original, shows only after a restart (OK offers one).
- **Changed channel colours recolour every row at once.** The original's
  rows set their badge's style sheet when they are made
  (`setupChannelBadge`) and again only when the row's channel or layer is
  restyled, so rows already in a rundown kept the old colours until it was
  reopened, while new rows, the Activity badges and Simple Mode took the new
  ones. Every badge here is painted from the current setting
  (`tests/appearance_live.rs` compares the window after the change with one
  started with it). <!-- difference: ui/channel-colours-recolour-every-row -->
- **File and folder pickers are the platform's** (rfd), with the original's titles and Qt
  filters turned into the platform's (`qt_filters`). <!-- difference: ui/file-folder-pickers-platform-s -->

## Repository rundowns (`src/host/repository.rs`)

- **A rundown that is not rundown data says so in the status bar.** The
  original's `pasteXml` returns false and the URL open ignores it, leaving an
  empty tab without a word. <!-- difference: ui/rundown-not-rundown-data-says-so -->

## Rundown and Library menu commands (`src/host/commands.rs`)

- Rundown > Lock Rundown shows the focused rundown's lock every frame. The
  original's check only changes when that action itself is toggled, so it
  goes stale when the rundown's own dropdown locks the tab or another tab
  takes focus, and the next click then does nothing visible. <!-- difference: ui/rundown-lock-rundown-shows-focused-rundown -->
- Mark, Go to Top/Bottom and Lock Rundown run straight on the hosted
  rundown instead of through `EventManager` events. The rundown
  ends up the same; with no rundown open they do nothing where the original
  dereferences a null tab. <!-- difference: ui/refresh-library-mark-go-top-bottom -->
- Edit > Undo/Redo, Rundown > Copy/Paste Item Properties and View > Compact
  View (work item 94) also run on the hosted rundown directly. Undo and Redo
  act on the stack of the rundown in front, as the original's `QUndoGroup`
  follows whichever tab is active. The two entries
  are enabled and labelled ("Undo Move Up") from that stack each frame
  (`host/undo.rs`), and an Inspector edit in progress is recorded before
  Undo, Redo or the Edit menu opening, as `InspectorUndo` does. The rundown's
  own Compact View sets the menu's check, as `compactView(CompactViewEvent)`
  does. <!-- difference: ui/edit-undo-redo-rundown-copy-paste -->

## Text in other scripts (egui's text layout)

Labels, names and notes in any script are stored, copied, pasted and saved
exactly (`caspar-commands/tests/text_round_trip.rs`, and the rundown XML and
database differentials against the C++ client). Names too long for their
place are cut as Qt cuts them: Library rows and Simple Mode labels end in
"…" between whole characters (`caspar_widgets::elide_right`), rundown labels
are cut at the row's edge with no "…" (the original's label is a 5000 px
`QLabel`). How they are drawn differs, because egui lays text out glyph by
glyph with no shaping engine, where Qt uses HarfBuzz and the Unicode
bidirectional algorithm:

- **Right-to-left text is drawn left to right.** Hebrew and Arabic letters
  appear in the order they are stored, mixed lines are not reordered, and
  bidi controls (U+202E, U+2067) do nothing. Arabic letters are not joined
  (each shows its isolated form), and Indic conjuncts and Thai marks are not
  formed. Typing and the cursor follow the stored order too. <!-- difference: ui/no-bidi-or-shaping (no test: egui has no bidi or shaping engine; seen by eye) -->
- **Emoji are one-colour, and sequences are drawn as their parts.** A ZWJ
  family shows as its people side by side, a flag as two letter boxes, a
  skin tone as a separate swatch; Qt (with a colour emoji font installed)
  draws each as one picture. Combining accents are drawn over the letter
  without the font's mark positioning, so stacked accents can overlap. <!-- difference: ui/emoji-sequences-drawn-as-parts (no test: egui draws one glyph per character; seen by eye) -->
- **The text cursor steps over characters, not graphemes.** In a text
  field the arrow keys and Backspace can land between a letter and its
  combining accent or inside an emoji sequence, where Qt moves over the
  whole cluster. <!-- difference: ui/cursor-steps-characters (no test: egui's TextEdit cursor; seen by hand) -->

## Number fields (`src/number_locale.rs`)

Every spin box shows and reads numbers in the system locale, as the
original's `QSpinBox`es do (`0,500` under `nl_NL`); files, the database and
AMCP keep C-locale numbers (`a_comma_locale_shows_commas_and_saves_points`).

- **On Windows and macOS only the separators come from the OS.** Qt asks the
  OS's region format for every number symbol; here the decimal and group
  separators are the OS's (`GetLocaleInfoEx`, `NSLocale.currentLocale`, so a
  user's own choice is followed), while the minus sign and digits come from
  Qt's locale table for the region format's name. Linux reads
  `LC_ALL`/`LC_NUMERIC`/`LANG` exactly as Qt does. <!-- difference: ui/number-locale-other-symbols-from-table (no test: needs a changed region setting on Windows or macOS) -->

## Window (`src/app.rs`, `src/window.rs`, `src/dock.rs`)

- **The window title says RUST.** "CasparCG Client v2.3.1 build 322 - RUST"
  (then " - SAFE START" and the rundown path as in the C++), so the two
  clients, which look the same, can be told apart (nick, 2026-12-10).
  <!-- difference: ui/title-says-rust -->

Found by the method-level parity audit (`tools/method-parity-shell.py`,
`docs/method-parity/shell.md`).

- **No `nativeEvent` resize zone.** On Windows the original answers
  `WM_NCHITTEST` itself so the top 6 px of the client area resize the window
  (Windows 11's border is 1 px). winit draws the system frame and its own
  hit-testing, so the extra zone is not there. <!-- difference: ui/no-nativeevent-resize-zone (no test: Windows window-manager hit testing; nothing to call in a test) -->
- **Settings > Start in fullscreen** is honoured as `loadConfiguration` does,
  besides `-f`. **File > Open Recent Rundown** reads the database's list each
  time it opens and **Clear Menu** deletes it there (`openRecentMenuHovered`,
  `clearOpenRecent`); opening an entry opens the rundown (`host/rundown_file.rs`). <!-- difference: ui/settings-start-fullscreen -->

## Menu bar chrome (`src/theme/menu_chrome.rs`)

Measured from the C++ window (`tests/visual/window-chrome`, item 188); see
`docs/visual/window-chrome.md`.

- **Light's open menu title and lit menu entry are a darker blue.** Qt draws
  Fusion's highlight (#308cc6) under white text there, 3.6:1 (the lit entry of
  every menu too, item 382). It is darkened, keeping its hue,
  until the text meets WCAG AA, as item 121 does for other text on colour. <!-- difference: ui/light-open-menu-title-darker-blue -->
- **Light's menus are wide enough for their shortcuts.** The C++ menus cut
  them off ("Shift" for `Shift+C`); egui sizes the menu to its entries. <!-- difference: ui/light-menus-wide-enough-shortcuts (no test: egui sizes a popup to its entries; the window-chrome screenshots, which need the C++ app, show it) -->
- **A panel listed in two layout columns** shows once, in the last column, as
  the original's reparenting leaves it; the layout model still lists it in
  both (`layout::build` matches the C++ data), and `dock::PanelDock::new`
  drops the earlier one. <!-- difference: ui/panel-listed-two-layout-columns -->

## Startup guard and OSC remote triggering (`src/startup.rs`, `src/remote.rs`)

- **The safe start question is the platform's message box** (rfd). Where the native box cannot
  name its buttons (Windows without common controls v6) it shows OK and Cancel, and OK is the
  safe start. <!-- difference: ui/safe-start-question-platform-s-message (no test: a native message box needs a desktop and a person to answer it) -->
- **Another running client is recognised on Windows only**, as in the original: its process
  list comes from `ServerProcessControl::runningNamed`, which only Windows implements. <!-- difference: ui/another-running-client-recognised-windows-only -->
- **One subscription per address, not per row.** Each C++ row widget subscribed its own
  `/control/<id>/<verb>` handlers; the shell keeps one subscription per address that any open
  row listens on and hands each message to every row that answers it, in row order, then to
  the rows holding the bank it names. Handlers for the same address therefore run rows first,
  banks second, rather than in the order the widgets happened to be built. <!-- difference: ui/one-subscription-per-address-not-per -->

## Help menu and server tools (`src/host/help.rs`)

- **The Safe Start box sounds on its own.** The box asking for a safe start
  after a failed start is the system's message box (it shows before the
  window exists), so on Windows it plays "Exclamation" even when no
  accessibility client has asked for the window yet, which Qt waits for
  before playing a message box's sound (docs/parity/attention.md). <!-- difference: ui/safe-start-native-sound (no test: Windows' own message box) -->
- **The splash screen is the original's picture in grayscale.** It is
  `SplashScreen.png` from the C++ client, shown at the same moment (after the
  startup guard, while the database and the window are made), the same size
  (512 x 512), centred on the screen, frameless and see-through round the
  picture, and gone once the window is up, but drawn in grayscale so a Rust
  build is told apart from a C++ one at a glance. <!-- difference: ui/splash-in-grayscale -->
- **What's New reads the change list built into the binary**
  (`docs/user/CHANGES.html`), as the original reads its Qt resource. The window
  calls `Help::whats_new_on_startup` ten seconds after it is up, as
  `MainWindow` does. <!-- difference: ui/what-s-new-reads-change-list -->
- **The bug report's about.txt reads the client's facts from Settings**
  (preview, OGraf, relay, template push and master flags). The relay's last
  poll is the shell's relay client's (empty before its first poll, as in the
  original), and the toolkit line names egui instead of Qt. <!-- difference: ui/bug-report-s-about-txt-reads -->
- **Server start and stop are offered only for the real client's servers.**
  Without a database (the examples), the Server Status panel gets no process
  control, so pretend servers never start anything on this machine. <!-- difference: ui/server-start-stop-offered-only-real -->

## Dialog windows (`src/native_dialogs.rs`, `caspar-screens::modal`)

- **On Wayland a dialog has no parent window.** Qt sets `xdg_toplevel.set_parent`
  for a dialog; winit 0.30 has no way to, so the compositor treats the
  dialog as a window of its own (it may open it anywhere and list it
  separately). While a modal dialog is open the client itself still ignores
  clicks and keys in the main window, and a click there raises the dialog,
  as on the other systems. On X11, Windows and macOS the dialog is owned by
  its window as Qt's is. <!-- difference: ui/wayland-dialogs-have-no-parent -->
- **A dialog that panics while drawing lets go of the main window.** The
  client catches the panic and keeps playout running (Qt would have
  crashed); the dialog stays on screen but no longer blocks the main window
  or its shortcuts, so the operator can still reach the panic Esc and the
  F-keys. <!-- difference: ui/panicking-dialog-releases-main-window -->

## Rescan after a Library refresh (`src/host/rescan.rs`)

- **An option the C++ client lacks, off by default.** With
  `RescanAfterLibraryRefresh` on (Settings > General > Library), a Library
  refresh also rediscovers the Sheets projects at once, and asks for a
  missing-media sweep of every open rundown once the refreshed lists have
  settled (`CoreRundownVm::check_missing_media_everywhere`, which
  `host/missing_media.rs` sweeps on the next frame). Off, or with no row in the database, a refresh does what the C++ does:
  re-reads the lists only. Template lists need nothing: they follow
  `TemplateChangedEvent` as in the C++. <!-- difference: ui/rescan-after-library-refresh-option -->
## Log lines (`src/host/inspector.rs`, `src/panel_guard.rs`)

- **"Selecting a rundown item took N ms in its listeners" times the Inspector
  and Simple Mode.** The original times every listener of
  `fireRundownItemSelectedEvent` at once; the window has no single send, each
  panel reads the selection in its own host, so the Inspector's (the one that
  does the most) is timed. Same 40 ms threshold. <!-- difference: ui/selection-timing-inspector-only (no test: only written when a selection is slow) -->
- **"Exception thrown: ..." follows a caught panic's report.** The original
  writes it when an event handler throws; the port writes it, at the same
  level, when a panel or the frame panics and is caught, after the `[C]`
  report with the place and backtrace. <!-- difference: ui/exception-thrown-after-panic-report -->

## Drag and drop (`src/host/drag_drop.rs`)

- **Several Library rows dropped on the upper half of a row keep their
  order.** `insertRundownItem` placed each one at the anchor's row with paste
  offset 0 after making the previous one current, so they landed reversed.
  Every other place already kept the order. <!-- difference: ui/several-library-rows-dropped-upper-half -->
- **Several rundown rows dragged before a row, or into a group above its
  first row, keep their order.** `pasteXml` read the current row again for
  each pasted row with paste offset 0, and the current row moved down as each
  one landed above it, so rows A and B dropped before D landed as A,D,B: on
  both sides of the drop spot. The port keeps them together and in pick
  order. `oracle/selection` skips these drops. <!-- difference: ui/several-rows-dropped-upper-half -->
- **A drag inside the rundowns leaves the clipboard alone.** The original
  started every drag with `copySelectedItems`, so the dragged rows replaced
  what had been copied or cut, and a Paste after a drag pasted them again.
  The port's drag carries the rows itself. <!-- difference: ui/drag-leaves-clipboard-alone -->
- **A linked clone moved by dragging stays linked.** `dropMimeData` pasted
  the moved rows without `preserveCloneLinks`, which cleared their clone
  group ids; a move is not a copy, so the port keeps them. <!-- difference: ui/linked-clone-moved-dragging-stays-linked -->
- **A drop and the rows it takes from the same rundown are one undo step**
  ("Drag & Drop"), as in the original. A drop from another rundown is one step
  in each of the two rundowns, since each has its own history. <!-- difference: ui/drop-rows-takes-from-same-rundown -->
- **Rows from another program land as a copy** (`drop_from_other_program`,
  `src/os_dnd.rs`). Rows dragged in from the C++ client or a second window
  are pasted where they were aimed, as one undo step, and the program they
  came from keeps them, as in the original. The original also deleted the
  rows selected in the rundown dropped on, and a Ctrl drop cloned that
  rundown's own selection (C++ KI 100, 101); here nothing of the target's is
  removed and a Ctrl drop is a copy, since rows cannot stay linked to rows
  in another program. <!-- difference: ui/rows-from-another-program-land-copy -->
- **Answering another program's drag.** The source is told "copy" wherever
  the pointer is over the window, from the formats alone; the original asked
  the widget under the pointer, so a locked rundown showed the "no" cursor
  before the drop. The drop itself is refused there with the same status
  message. <!-- difference: ui/other-program-drag-answered-by-formats (no test: needs a second program's drag cursor) -->
- **On macOS nothing is dragged between programs yet** (EL-14b in
  `docs/egui-limits.md`): drags stay inside the window. Under Wayland rows
  and Library entries go both ways through `wl_data_device`, and files can be
  dropped on the window (item 419, `tools/wayland/dnd.py`); nothing drags
  files out, in either client. <!-- difference: ui/no-drag-between-programs-macos (no test: no backend to test) -->

## Rundown files (`src/host/rundown_file.rs`, `src/host/workspace_files.rs`)

- **Prompts do not block.** `QMessageBox::exec()` runs its own event loop;
  an egui frame cannot. The Close Rundown, Quit Application, Recover
  Rundowns and warning boxes are drawn over the window until answered, and
  the window's shortcuts wait while one is up. What the original did after
  `exec()` returned happens when the answer comes, in the same order. The
  native file dialogs do not block either (see "File dialogs" below). <!-- difference: ui/prompts-do-not-block -->
- **The close box during the quit prompts** asks about the same rundown
  again rather than opening a second box; the original's modal box made a
  second close request impossible. <!-- difference: ui/close-box-during-quit-prompts -->
- **Auto-save and the recovery offer need the database.** The mock shell
  (`--example shell` without a database) never writes to, offers from or
  clears `~/.CasparCG/Client/AutoSave` (not even on quit), so a demo cannot
  disturb a real session's recovery copies. <!-- difference: ui/auto-save-recovery-offer-need-database -->
- **A crashed run's recovery copies stay until Open or Delete.** The
  original's clean quit removes every copy, so Not Now ("keeps the copies
  and asks again at the next start"), a safe start ("the auto-saves stay
  where they are, for the next normal one") and copies that would not open
  or had no tab lost their work at the first normal quit. The copies found
  at startup are kept through a clean quit, through Auto-save being off,
  and while the Recover Rundowns box is up when the window is closed (the
  original's modal box made that impossible; here the offer comes back if
  the quit is cancelled). This run's auto-saves take the next free name
  rather than write over one of them. Only Open (for the copies it opened)
  and Delete remove them. <!-- difference: ui/crash-copies-kept-until-dealt-with -->
- **Yes to save before closing or quitting closes only once saved.** The
  original closes the rundown, or goes on quitting, whatever came of the
  save, so a cancelled Save dialog or a file that could not be written lost
  the changes. Here the rundown stays open (and a New/Open waiting on it is
  dropped), or the quit stops as if Cancel was pressed; the warning about
  the failed save stays up, and the recovery copies are untouched. <!-- difference: ui/unsaved-yes-not-saved-stays-open -->
- **Auto-save writes on another thread.** `autoSaveTick` serialised every
  tab on the GUI thread each tick, to compare it with the last copy (430 ms
  with nine 2,000-row tabs even when nothing changed, 500 ms writing them
  all, in the C++ client). The window copies two tabs' rows a frame and
  serialises, compares and writes them on an "auto-save" thread, never over
  a crashed run's kept copies; the copies, the
  status message and the rules for which tabs are written are the
  original's. A tab closed while its copy is written leaves no copy behind.
  <!-- difference: ui/auto-save-on-another-thread -->
- **Recovery fills the empty start tab once the window is full.** The
  original opened a new tab for every copy; with ten copies and the empty
  tab every start opens, the tenth found no room, was read into the ninth
  recovered tab instead, and then every copy was deleted, so one rundown
  was lost. The window reads it into the empty, never-saved tab, and a copy
  that still finds no tab is kept for the next start.
  <!-- difference: ui/recovery-fills-the-empty-tab -->

## Menu enabling, Export As-Run Log, sheet cache and relay (`src/host/main_menu.rs`, `src/host/as_run_export.rs`, `src/host/sheets.rs`)

- **Save as Preset also follows the rundown in front's state.** The tabs workspace fires
  `SaveAsPresetMenuEvent` and `EmptyRundownEvent` as `RundownTreeWidget` does; beside that,
  `SelectionFollower` turns the entry on while there is a current item and a selection and off
  otherwise, which is the state at every point the original fires, so the entry is also right
  after a change of tab. It changes the menu only and puts nothing on the bus. <!-- difference: ui/save-preset-also-follows-rundown-front -->
- **Sheet Cache Bypass is greyed from the setting every frame**, not only as the Other menu
  opens (`aboutToShow`): egui draws an open menu every frame, so the two cannot be told apart. <!-- difference: ui/sheet-cache-bypass-greyed-from-setting -->
- **The cache row's port is the configured one** (`SheetCacheServer::configuredPort`), as the
  original shows it, also while another program holds that port. <!-- difference: ui/cache-row-s-port-configured-one -->
## Screens (`src/window.rs`, `caspar-screens`)

- **The window is constrained again when it changes screen or scale.**
  `constrainToScreen` runs at start-up and after a layout rebuild only, so in
  the C++ the maximum size stays the first screen's after the window is
  dragged to a larger or smaller one. The port works the maximum out again
  for the screen the window is now on, at its scale. <!-- difference: ui/window-constrained-again-when-changes-screen -->
- **A window stranded on an unplugged monitor comes back** to the primary
  screen (see `crates/caspar-screens/DIFFERENCES.md`). The screens are read
  again every 3 seconds, and once a second while the window is hidden,
  because eframe stops drawing a window nothing shows. <!-- difference: ui/window-stranded-unplugged-monitor-comes-back -->
- **On Wayland** nothing says where screens are, so the cap is the size of
  the monitor egui reports (task bars included) and the window is not
  moved; the compositor keeps it on screen. Neither client stores the
  window's position; the C++ `constrainToScreen` move does nothing there
  either, as Wayland lets no client place its window. <!-- difference: ui/wayland -->

Display changes while the client runs (item 248): the C++ client has no handler for them; Qt and
the OS move and rescale its windows, and `constrainToScreen` runs only on a layout rebuild. The
port goes further, so nothing an operator set up is lost after a scale or resolution change, a
Remote Desktop session or a monitor coming and going:

- **A window shrunk for a smaller screen grows back** to the size it had once its screen has room
  again (back to 100%, the Remote Desktop session ended), unless someone resized it in between.
  In the C++ the window keeps whatever size the OS gave it. <!-- difference: ui/window-grows-back-after-display-change -->
- **A window brought back from an unplugged monitor returns to it** when a screen of the same name
  shows its old place again, unless someone moved it in between. Windows 11 does this itself for
  windows it moved; Qt does not. <!-- difference: ui/window-returns-to-replugged-monitor -->
- **Nothing is moved or resized while the OS reports no screens** (a locked or disconnected
  session) or while the window is minimized (Windows reports it at -32000,-32000). <!-- difference: ui/window-untouched-without-screens -->
- **The Live window comes back from an unplugged monitor** too, to the middle of the primary
  screen, as the main window does. <!-- difference: ui/other-windows-brought-back -->
- **Columns squeezed by a narrow window come back.** A side column keeps its own width
  (`dock::PanelDock::column_widths`): a window narrower than the columns squeezes them only for as
  long as it is narrow, and they are as wide as before when it widens, as a QSplitter column with no
  stretch keeps its width. A column dragged meanwhile keeps where it was
  dropped (within its minimum). <!-- difference: ui/columns-come-back-after-narrow-window -->
- **The window stays inside a screen smaller than the layout's minimum** (chosen by nick, item 409).
  The C++ window's minimum size wins over `constrainToScreen`'s maximum, so on a 1280x720 screen the
  default layout is 762 px tall and its bottom (Status Bar, Inspector) is off the screen; all panels in
  one column make it over 2,300 px tall. The Rust window keeps to the work area and its columns are
  squeezed the way Qt squeezes a layout below its minimum (`dock::box_layout`: the biggest minimums
  are cut first). <!-- difference: ui/window-fits-screen-below-layout-minimum -->
- **A new window opens where Qt puts the C++ one, with its frame inside the work area.** eframe
  lets Windows pick the spot (488,488 at 250%, past the right and bottom edges). The port then
  does what `QPlatformWindow::initialGeometry` does for the C++ `MainWindow` on Windows and macOS
  (`caspar_screens::opening`, checked against Qt by oracle/opening_geometry): on the screen under the
  mouse pointer when there are several, a window under 8/9 of the work area both ways is centred on
  it, a larger one keeps Qt's 0,0 (docs/parity/what-reopens.md). On X11 both leave it to the window
  manager.
  Unlike the C++, the window also shrinks so that its frame (title bar and borders) fits, not
  only its inside: `constrainToScreen` caps `QWidget::size`, so the C++ frame can run over the
  task bar. The frame counts only when the window opens and after a display change (a screen came
  or went, a resolution or scale changed; not a drag to another monitor or an unlock with the same
  screens), when a frame past the right or bottom edge is also moved in. Otherwise only the
  inside is capped and only the top and left edges are enforced, as `constrainToScreen` does, so
  a window snapped to half the screen is left as Windows sized it. <!-- difference: ui/new-window-frame-fitted-work-area -->
- **Not tested on real hardware here:** a GPU driver reset or an OpenGL context lost across a
  Remote Desktop switch. eframe's glow renderer does not recreate a lost context; Windows 10 and
  later keep the session's GPU context across RDP, which is what the port relies on. Where OpenGL
  cannot be used at start (Remote Desktop without a GPU, the Basic Display Adapter) the window
  draws with wgpu instead (caspar-renderer, docs/software-rendering.md), which recreates its
  surface; a window that started on glow is not moved to wgpu mid-show. <!-- difference: ui/gl-context-across-rdp (no test: needs a Windows RDP session and a GPU) -->
- **Panel heights are fitted to the work area of the window's screen**, as
  `availableScreenHeight` does. Before the first frame that is the primary
  screen's; if the window opens on another screen, the layout is fitted
  again once in its first two seconds. <!-- difference: ui/panel-heights-fitted-work-area-window -->

## Wayland (`tools/wayland`, `docs/parity/wayland.md`)

Both clients run as native Wayland clients (no XWayland), with the same
`app_id`, typing, key repeat and clipboard; `tools/wayland/run.sh` checks
them side by side.

- **Fractional scaling is drawn at its scale.** At 150 % the window draws a
  buffer 1.5 times its size (`wp_fractional_scale_v1`); Qt 6.4 draws at 2
  and the compositor scales it down, which blurs the text. <!-- difference: ui/wayland-fractional-scale (no test: checked by tools/wayland/check.py in the linux-desktop workflow) -->
- **The input method is the compositor's** (`zwp_text_input_v3`, which
  GNOME, KDE, sway and Hyprland offer). `QT_IM_MODULE` (fcitx, ibus over
  D-Bus) is not read: on a compositor without text-input v3 there is no
  input method, and Qt 6.4 has one there only through `QT_IM_MODULE`.
  Without `QT_IM_MODULE` Qt 6.4 has none on sway, where the port has one. <!-- difference: ui/wayland-input-method (no test: checked by tools/wayland/check.py with fcitx5 Pinyin) -->
- **Key repeat waits for the frame.** winit times the next repeated key from
  the moment the last one was handled, so a slow frame (software rendering)
  gives fewer repeats per second than the desktop's rate: 23 instead of 31
  in 1.5 s with a debug build on a software renderer. <!-- difference: ui/wayland-key-repeat-follows-frames (no test: timing of the debug build, recorded by tools/wayland/check.py) -->


## Playout from the window (`onair_host.rs`)

- **Item timers run on the window's thread**, as the original's `QTimer`s
  ran on the GUI thread: `App::logic` runs them before each frame and, while
  the window is minimized or hidden, whenever a repaint is due, so a Delay,
  Duration or Auto-Loop does not stop when the window is minimized. A delay
  of 0 runs on the next frame, as a 0 ms `QTimer` runs on the next pass of
  the event loop. <!-- difference: ui/item-timers-run-window-s-thread -->
- **Everything else the frame passes on runs while the window is hidden
  too.** eframe draws nothing for a minimized window and runs only
  `App::logic`; the original's GUI thread went on serving every signal. So
  `CasparApp::hidden_pass` runs then what the frame does once it is shown:
  remote OSC triggers, the bus and cross-tab gateways, the effects and
  replies the panels pass on, what time triggers and watch folders fired,
  the auto-save timer, a file dialog answered meanwhile and the close box.
  A close from the taskbar that needs an unsaved-changes answer brings the
  window back up to ask it, where Qt showed the box over the minimized
  window. <!-- difference: ui/hidden-window-keeps-playing -->
- **File dialogs do not stop playout.** `QFileDialog` blocked its caller
  but ran a nested event loop, so timers, GPI, OSC and the servers were
  served behind it. A blocking `rfd` dialog would stop the window's thread
  and everything on it; so every file and folder dialog of the window
  (`crate::picker`) opens without blocking, the step that asked waits and
  asks again each frame until it is answered, and the window plays on
  meanwhile. One dialog is up at a time; the window takes no pointer
  input and its shortcuts stand aside while one is up, as behind an
  application-modal dialog. <!-- difference: ui/file-dialogs-do-not-stop-playout -->
- **A Shell Command item set to wait blocks the window** until its program
  ends or times out, as the original blocks its GUI thread on purpose. Item
  timers, GPI and OSC wait with it, as they did. <!-- difference: ui/shell-command-item-set-wait-blocks -->
- **A Shell Command's output is what it wrote by the time it exits.** When
  the end is seen, what is waiting in the pipe is read at once and the pipe
  is closed, as Qt's `_q_processDied` reads what is available before
  `finished`. A program it started that keeps the output pipe open
  (`cmd /c start ...`, `sh -c "... &"`) holds neither the window nor the
  report, and gets a broken pipe at its next write. The reader thread lets
  its end go within 50 ms (Qt closes it at once). <!-- difference: ui/shell-command-s-output-what-wrote -->
- **The time triggers, watch folders and as-run log run on the clock while
  the window is hidden** (`OpsHost::background` from `App::logic`), and
  HTTP log lines are stamped when the reply arrives. <!-- difference: ui/time-triggers-watch-folders-run-log -->
- **An HTTP item's reply is logged with the URL as Qt's `QUrl::toString`
  writes it** (`caspar_web`), as the original logs it; a client without a
  database (the examples) has no network runtime and sends nothing. <!-- difference: ui/http-item-s-reply-logged-url -->
- **A Shotbox copy keeps the row, not a hidden rundown widget.** The
  original keeps each copy as a hidden `RundownTreeWidget` and calls its
  `executeCommand`; here the copy keeps the row's command and the on-air
  engine plays it (`OnAirHost::execute_shot`), writing to the server what
  the same row writes from a rundown, command for command. <!-- difference: ui/shotbox-copy-keeps-row -->
- **One player per rundown tab**, as each `RundownTreeWidget` runs its own
  items' timers; a closed tab's timers stop with it. The Shotbox has a player
  of its own. <!-- difference: ui/one-player-per-rundown-tab -->
- **A gateway into another tab plays there after the call that reached it.**
  The original's cross-tab signals are direct
  connections, so the other tab played inside the call that reached the
  gateway. Here the tab's player hands the gateway to the tabs, which
  execute it in the other tab, and that tab's own player plays what came of
  it before anything else runs (`HostedPanels::follow_gateways`), round
  after round as `caspar_onair::TabsPlayout` does, also while the window is
  hidden. The rundown emits a cross-tab gateway as the last thing it does
  for that action, so the commands go out in the same order. The window
  keeps one player per tab (`OnAirHost`) rather than a `TabsPlayout`,
  because that player also carries the movie OSC subscriptions, the panic
  guard and the live run sheet's feed; `src/gateway_parity.rs` plays every
  cross-tab case through both and checks they send the same commands at the
  same moment. <!-- difference: ui/gateway-into-another-tab-after-call -->
- **Linked clones are synced in the frame after a change** (`CoreRundownVm::sync_clones`),
  as the original queues the sync for the next pass of the event loop. <!-- difference: ui/linked-clones-synced-next-frame -->

## Accessibility (`src/a11y.rs`)

- **Item 120.** The window is built with AccessKit, so screen
  readers see the egui widgets as Qt's accessibility bridge showed the Qt ones.
  Where Qt would have read a glyph or nothing, the Rust client names the
  control: the ≡ corner menus ("Menu"), Find previous/next, Close Tab, the
  lock buttons ("Studio A channel 1: unlocked"), the hotkey buttons ("Play
  Primary Hotkey: F2"), the rundown rows and the Simple Mode keys. Fields are
  named after the label left of them (`name_from_neighbours`), as QFormLayout
  does. Ctrl+F6 / Ctrl+Shift+F6 between panels is new; the C++ client had no
  panel key. See docs/accessibility.md. <!-- difference: ui/item-120 -->
## Quitting (`src/shutdown.rs`)

The order is `Main.cpp`'s (`CloseApplicationEvent`, the markers, then the
managers, then the window's children), and nothing is stopped or cleared on
the servers. What differs:

- **The preview's decoders are programs, and they are killed on quit.** The
  C++ client linked libVLC in, so it had no decoder processes; the Rust
  client runs `ffmpeg`, and a decoder held by a reader thread would outlive
  the client (a Rust `Child` is not killed when dropped, and threads are not
  unwound when `main` returns). Every program the client starts and owns goes
  through `caspar_common::child_process::TrackedChild`, and the last step of
  the quit kills what still runs, as `~QProcess` does for Shell Command
  items (with Qt's "Destroyed while process" warning for those only).
  Detached programs (servers, the scanner, update scripts) are left running,
  as in the original. <!-- difference: ui/preview-s-decoders-programs-they-killed -->
- **The GPI box closes when its worker's last handle is let go**, rather than
  by a call: same moment in the order, same result. <!-- difference: ui/gpi-box-closes-when-worker-s -->

## Smoke-test hook (`src/smoke.rs`)

- **`CASPAR_SMOKE_QUIT_FILE` closes the window.** Added for the packaged-build
  smoke test (`tests/smoke`, item 118): when the variable is set, the window
  looks for the file it names and, once it appears, logs which rundown is
  open and which servers are connected, then closes as through the window's
  close box; menu commands the file names (`Save`) run first.
  `CASPAR_SMOKE_COMMANDS` (comma-separated menu command names,
  such as `ArmTimeTriggers`) runs those commands once the window is up, for
  the window soak (`caspar-soak window`), where nobody is at the menu. The
  C++ client has nothing like either; unset (always, outside the tests)
  nothing changes. <!-- difference: ui/caspar-smoke-quit-file-closes-window -->

## Visual sweep hook (`src/visual_areas.rs`)

- **`CASPAR_VISUAL_AREAS` writes where the window's dialogs and menus are.**
  Added for the visual sweep (`tests/visual/sweep`, item 372): Qt dialogs and
  menus are windows of their own that the harness finds with xdotool; egui
  draws them inside the one window. When the variable is set, the window
  writes the rectangles of its visible egui areas to the file it names
  whenever they change. The C++ client has nothing like it; unset (always,
  outside the harness) nothing changes. <!-- difference: ui/caspar-visual-areas-writes-dialog-rects -->

## Watch folders (`src/host/triggers.rs`)

- The poll timer and the one-turn delay before a listing is applied run on
  the window's frames, like the rest of the Ops host: the timer starts with
  the first frame and a listing is applied on the frame after the one that
  heard it. The original's `QTimer::singleShot(0)` is there so the Library
  takes the listing in first. Here the Library manager hears the same
  listing on its own subscription, so it has almost always taken it in by
  then, but nothing orders the two. <!-- difference: ui/poll-timer-one-turn-delay-before -->
- Every open tab is watched, and each group's settings and what it has had
  are read from and written to its own command, as in the original. <!-- difference: ui/every-open-tab-watched-each-group -->

## Performance-gates hook (`src/perf.rs`)

- **`CASPAR_PERF_FIRST_FRAME_FILE`** makes the first frame write the
  startup line's two numbers to the file it names, for the CI performance
  gates (`crates/caspar-perf-gates`, item 189). The C++ client has nothing
  like it; unset, nothing is written. <!-- difference: ui/caspar-perf-first-frame-file -->
- **`CASPAR_PERF_MILESTONES_FILE`** (with `CASPAR_PERF_LIBRARY_CLIPS`)
  makes the window add `servers_connected <ms>` and `library_listed <ms>`
  to the file it names, for the cold-start gate (items 287). Unset, nothing
  is written. <!-- difference: ui/caspar-perf-milestones-file -->

## Nothing blocks the window's thread (item 268, `docs/ui-thread.md`)

- **The missing-media scan looks at the folders off the window's thread**
  (`src/host/missing_media.rs`, `MissingMediaScans`). The original scanned
  on the GUI thread, stat'ing every row's file in its server's media folder
  (often a share), so a large rundown on a slow share held the window. Here
  the marks and the status line come in the frame after a `missing-media`
  thread ends, usually the next one; a newer request for the same tab
  replaces one still running. Check Before Going Live still scans before it
  opens, as the dialog needs the answer. <!-- difference: ui/missing-media-scan-off-window-thread -->
- **The as-run log is written off the window's thread** (`caspar_ops::as_run_writer::AsRunThread`).
  The original wrote and flushed each line on the GUI thread, and opened the
  day's file and pruned old ones there; the folder may be a NAS. The lines,
  their times (when the command was sent) and the files are the same; they
  reach the disk a moment later, in order. <!-- difference: ui/as-run-log-written-off-window-thread -->
- **`CASPARCG_FRAME_WATCHDOG`** (on in debug builds; `_FILE`, `_MS`): any
  frame over 50 ms is logged with the part of the frame and the panel that
  ran long, and a frame still running after a second is logged while it
  runs (`caspar_log::watchdog`). The C++ client has nothing like it; in a
  release build without the variables nothing changes. <!-- difference: ui/frame-watchdog -->

## Linux desktops (`src/file_dialog.rs`, `src/qt_file_dialog/`; item 390)

- **The Plasma 5 file dialog has no right-click menu.** Where Qt 6 has no
  native dialog (Plasma 5, plain X11 window managers) both clients show
  Qt's own widget `QFileDialog`; the Rust port (`qt_file_dialog`) has its
  layout, keys, warnings and settings, but no context menu (Rename, Delete,
  Show hidden files, New Folder), no completer popup under the file name, no
  size grip, and does not write `treeViewHeader` (column widths), which it
  leaves as the C++ wrote it. <!-- difference: ui/plasma-5-file-dialog-no-context-menu (no test: missing parts, nothing to drive) -->

## Platform habits (`src/native_menu.rs`, `src/os_clipboard.rs`, `src/pointer.rs`, `src/focus_return.rs`)

- **macOS: the playout entries show no hotkey in the global menu bar.** Qt
  turns the text after a tab ("Play\tF2") into the native entry's key
  equivalent; here the window's own keyboard handling keeps those keys
  (release hotkeys, the focus rules), so the entry shows only its name. The
  menu shortcuts (Cmd+S, Cmd+, ...) are key equivalents as in Qt, taken away
  while a field keeps that key. <!-- difference: ui/mac-menu-playout-hotkeys-unbound -->
- **macOS: Open Recent Rundown is read every 2 s, not as it opens.** A native
  submenu cannot ask before it shows (`openRecentMenuHovered`). <!-- difference: ui/mac-open-recent-read-every-2s (no test: a timer around a database read; the list itself is the in-window menu's) -->
- **Rows do not drag between the two clients.** Qt drags Library and rundown
  rows as `application/library-item` / `application/rundown-item` through the
  window system, so two C++ clients can drag between them. winit can neither
  offer nor accept a drag with other programs (only files dropped in), so
  between the C++ and the Rust client rows go by Copy and Paste, which both
  clients read and write as the same text. <!-- difference: ui/no-drag-between-clients (no test: winit has no cross-program drag) -->
- **Shift+wheel and Ctrl+wheel page by the window's height.** Qt pages by the
  list's own viewport (`pageStep`); egui's page is the window, and the list
  stops at its end. <!-- difference: ui/shift-wheel-pages-window-height -->
- **One click distance for clicks and drags.** egui has one threshold, given
  Qt's `startDragDistance` (10); Qt's double click has no distance of its own
  on X11 and macOS either. <!-- difference: ui/one-click-and-drag-distance (no test: egui setting) -->

## Visible timing (`src/qt_timing.rs`, item 388, `docs/parity/visible-timing.md`)

- **A menu bar title opens its menu when the button is released.** `QMenuBar`
  opens on the press, so the C++ shows the menu one click-length earlier and
  lets a press-drag-release pick an entry; egui's menu button opens on the
  click. Left for item 382 (every menu), which owns the menu bar. <!-- difference: ui/menu-opens-on-release (no test: egui MenuButton behaviour; item 382 replaces it) -->
