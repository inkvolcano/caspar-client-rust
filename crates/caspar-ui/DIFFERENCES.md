# caspar-ui: deliberate differences

## Theme and fonts (`src/theme.rs`)

- **Gradients in egui widgets are flat.** Curve and Light paint buttons and
  tabs with two-stop `qlineargradient`s. egui's widget visuals take one fill,
  so they use the gradient's middle colour, the pixel Qt paints at the centre
  of the widget (checked to within one level by `tests/theme_oracle.rs`).
  Panels that paint by hand can draw the real gradient with
  `theme::paint_fill`.
- **Unknown `Theme` values are Flat.** The C++ loads no stylesheet for a name
  without a folder and shows Qt's unstyled look; there is no unstyled look
  here, so Flat, the default of a new database, is used.
- **egui's Ctrl +/- zoom is off.** The original has no zoom; the keys belong
  to the shortcut table.
- **The OS light/dark setting does not change the look.** As with the Qt
  stylesheet, the chosen theme decides; egui's theme preference is pinned to
  the theme's own darkness.
- **Text is blended linearly** (`FontColorTransferFunction::Off`) on every
  theme, as Qt's raster engine does. egui's dark-mode default draws Open Sans
  visibly heavier than the original.

- **Windows high contrast is followed** (`src/theme/high_contrast.rs`). The
  original's stylesheets set every colour, so high contrast changed nothing.
  The Rust client paints with the system colours (`GetSysColor`) while it is
  on, whichever theme is chosen, and re-reads the setting every 2 s.
  `CASPAR_HIGH_CONTRAST=1|white|0` forces it on any OS (used by the
  screenshot sweep).
- **Links read on every theme.** The original painted links in Qt's default
  link blue; here they are the theme's accent, lightened or darkened just
  enough to reach WCAG AA on dialogs (`Palette::link`).
- **The dock tab bar grows with the font size.** 21 px at the 12 px default,
  as the original; taller at larger sizes so the titles are not cut.

## Keyboard (`src/shortcuts.rs`)

- **No keypad flag, one Enter.** egui does not say whether a key came from the
  keypad, and reports Return and the keypad's Enter both as `Enter`. The Rust
  client sees every key as a main-keyboard key and every Enter as Return.
  Effects: the Key / Value dialog cannot be accepted with the keypad's Enter
  (use OK), and a hotkey stored with `Num+` (only possible by editing the
  database) never matches. Nothing else in the original tells the two apart.
- **Text fields are treated as one-line fields.** egui says that a text field
  has the keyboard, not which kind, so the window uses `QLineEdit`'s rules for
  which keys the field keeps (`shortcuts::field`). A multi-line field also
  keeps Return, Tab and Up/Down in Qt; panels that host one can pass
  `Focus::TextEdit` themselves.
- **Standard key bindings are Qt's generic ones**, as the oracle measured them
  on Linux: Windows' Alt+Backspace (undo) and Alt+Shift+Backspace (redo) are
  not among the keys a text field keeps from the shortcuts.

Kept on purpose, though odd (checked against Qt in `map.golden`):

- A key bound twice (two hotkeys, or a hotkey's primary and alt being the same
  key) is ambiguous: nothing fires, and the key is eaten.
- With the panic double-Esc on, Esc does nothing while the rundown search bar
  is open: the panic's Esc and the search box's Esc are both live and Qt calls
  that ambiguous. Changing it would change which of the two an operator gets.
- In split view, holding Left or Right switches panes over and over (the
  double tap does not skip auto-repeat).
- **The hosted rundown runs on `caspar_rundown::BasicCommand`** until the
  real command types (caspar-commands) are joined on. Row colours, which the
  original keeps on each command, are kept beside the rundown by item
  (`rundown_vm.rs`). One rundown tab only for now; tabs, split view, file
  I/O, reference images and drops from the Library say in the status bar
  that they wait for their port instead of doing nothing.
- **The Inspector edits what `BasicCommand` carries** while the hosted
  rundown runs on it: channel, layer, duration, GPI, disabled, bank, auto
  play, loop, dropdown, note and the gateway fields. Other properties read
  as unset and are not kept. The same host runs every property once the rows
  hold caspar-commands' `Command` (`host/inspector.rs` implements `Inspected`
  for both). The Inspector's Invoke and Update requests wait for the play
  wiring (`InspectorHosting::take_playout_requests`) and say so in the status
  bar meanwhile. A new target changes the row's name and media property but
  not yet its duration or thumbnail (the Library lookup the row widgets do).
  Without a running client there is no event bus, so a Library selection
  does not reach the Inspector in that mode.
- **Inspector network answers.** The Media line, NDI LIST and the
  expected-row box answer on worker threads and the panel polls them each
  frame; the original's callbacks arrive on the GUI thread instead, with the
  same texts. `NdiSourceQuery`'s "Could not reach the server: ..." uses Qt's
  wording for refused, closed and unreachable connections and "Unknown
  error" for anything else, where Qt has more cases. Without a running client the
  expected-row box answers "Sheets are not running in this window".
- **Symbols and emoji come from bundled fonts.** egui 0.38 no longer ships an
  emoji font, and the panels draw type icons and menu marks as text, so the
  shell bundles a FreeSerif symbol subset and Noto Emoji (see
  `assets/fonts/README`); `tests/glyphs.rs` fails if a panel draws a
  character no font has.
- **Server Status's process control, sheet cache, relay and release checks
  are empty** in the shell host until those services are wired in, and its
  per-server listing refresh says so in the status bar. Connect, Disconnect
  and the channel locks belong to the device manager when a database is open
  (the lock border is redrawn from it each frame); without one the window
  keeps them.
## Settings and the running client (`src/services.rs`, `src/settings_host.rs`)

- **Settings is caspar-panel-settings' dialog on the real database.** `DbBackend` is its
  `SettingsBackend` over `caspar_db::Database`; `CoreServices` its `SettingsServices`, real
  for the event bus (status bar, library refresh, auto refresh, OSC output, layout, units, undo
  limit) and Test Connection. Services whose crates have not merged (relay, template push,
  updater, GPI box, keep-awake) answer from the settings crate's recording stand-in until they
  land.
- **Sheets, the web server and the live run sheet are `caspar-sheets`** (`src/settings_services/sheets.rs`).
  One `SheetsServices` (registry, resolver, cache server, live run sheet) is made by `Services`
  and shared with the Sheets panel, as the original's singletons are, so a key or `local` flag
  written in Settings is what the panel and resolver read next. `restart_web_server` is stop
  then start; the start retries the port for up to a second while the old listener is dropped.
- **The live run sheet reads a copy of the open rundowns** (`host/live_run_sheet.rs` `LiveViews`), taken
  at most every 250 ms while the setting is on, where the original walked the widgets on each
  request. Every pane's tabs are listed; the focused pane's current tab is the one on screen.
  Countdowns start from every `Execute`/`ExecutePlay` the on-air player acts on
  (`caspar_onair::Playout::take_executed` -> `note_executed`); the item is looked up by id in the
  open tabs, the first tab holding it wins.
- **Layout presets are not written from Settings yet.** Their JSON comes with caspar-common
  batch C; the dialog's stand-in rules would put another format into a real database, so
  `DbBackend` refuses those three writes until then (reading works).
- **The window follows the database after OK.** The configuration is reread, the appearance
  reloaded and the layout rebuilt, where the original reloads its style sheet and layout.
- **File and folder pickers are the platform's** (rfd), with the original's titles and Qt
  filters turned into the platform's (`qt_filters`).

## Repository rundowns (`src/host/repository.rs`)

- **A repository rundown opens into the rundown tab.** The original adds a
  new tab for it. The hosted rundown has one tab until rundown tabs are
  ported, so the tab is emptied and takes the URL as its path; the host keeps
  one `RepositorySource` for it. With tabs, keep one source per tab.
- **Rows carry the shared command fields only.** Until the rundown runs on
  `caspar_commands::Command`, the rundown and the stories are read with
  `caspar_commands::rundown_xml::read_items` into `BasicCommand` (channel,
  layer, duration, GPI, disabled, clone group, trigger bank, story id, note).
  Swap `StoryItems` for the real command type when the rundown takes it.
- **The rundown limit is not checked.** `RundownWidget` turns New/Open/Open
  from repository off at `Rundown::MAX_NUMBER_OF_RUNDONWS` tabs; that belongs
  with the tabs.
- **A rundown that is not rundown data says so in the status bar.** The
  original's `pasteXml` returns false and the URL open ignores it, leaving an
  empty tab without a word.

## Rundown and Library menu commands (`src/host/commands.rs`)

- Rundown > Lock Rundown shows the focused rundown's lock every frame. The
  original's check only changes when that action itself is toggled, so it
  goes stale when the rundown's own dropdown locks the tab or another tab
  takes focus, and the next click then does nothing visible.
- Refresh Library, Mark, Go to Top/Bottom and Lock Rundown run straight on
  the hosted rundown instead of through `EventManager` events. The rundown
  ends up the same; with no rundown open they do nothing where the original
  dereferences a null tab.
- Edit > Undo/Redo, Rundown > Copy/Paste Item Properties and View > Compact
  View (work item 94) also run on the hosted rundown directly. Undo and Redo
  act on its own stack; the original's `QUndoGroup` follows whichever tab is
  active, which is the same while the shell hosts one rundown. The two entries
  are enabled and labelled ("Undo Move Up") from that stack each frame
  (`host/undo.rs`), and an Inspector edit in progress is recorded before
  Undo, Redo or the Edit menu opening, as `InspectorUndo` does. The rundown's
  own Compact View sets the menu's check, as `compactView(CompactViewEvent)`
  does.

## Window (`src/app.rs`, `src/window.rs`, `src/dock.rs`)

Found by the method-level parity audit (`tools/method-parity-shell.py`,
`docs/method-parity/shell.md`).

- **No `nativeEvent` resize zone.** On Windows the original answers
  `WM_NCHITTEST` itself so the top 6 px of the client area resize the window
  (Windows 11's border is 1 px). winit draws the system frame and its own
  hit-testing, so the extra zone is not there.
- **No `PanelResizeHandle`.** The original puts a drag handle under each
  fixed-height side panel. The dock's own splitters resize here, with
  `dock::enforce_min_widths` and the layout's panel heights.
- **No `WheelGuard`.** It stops a wheel over an unfocused spin box, combo box
  or slider from changing it and passes the wheel to the scroll area. egui's
  combo boxes, drag values and sliders take no wheel input, so the page
  scrolls already.
- **Settings > Start in fullscreen** is honoured as `loadConfiguration` does,
  besides `-f`. **File > Open Recent Rundown** reads the database's list each
  time it opens and **Clear Menu** deletes it there (`openRecentMenuHovered`,
  `clearOpenRecent`); opening an entry still waits for the rundown file port.

## Menu bar chrome (`src/theme/menu_chrome.rs`)

Measured from the C++ window (`tests/visual/window-chrome`, item 188); see
`docs/visual/window-chrome.md`.

- **Light's open menu title is a darker blue.** Qt draws Fusion's highlight
  (#308cc6) under white text there, 3.6:1. It is darkened, keeping its hue,
  until the text meets WCAG AA, as item 121 does for other text on colour.
- **Light's menus are wide enough for their shortcuts.** The C++ menus cut
  them off ("Shift" for `Shift+C`); egui sizes the menu to its entries.
- **A panel listed in two layout columns** shows once, in the last column, as
  the original's reparenting leaves it; the layout model still lists it in
  both (`layout::build` matches the C++ data), and `dock::plan` drops the
  earlier one.

## Startup guard and OSC remote triggering (`src/startup.rs`, `src/remote.rs`)

- **Holding Shift asks for a safe start on Windows only.** Qt asks the window system for the
  keyboard modifiers before any window exists; the port reads `GetAsyncKeyState(VK_SHIFT)` on
  Windows. On macOS and Linux there is no window yet to ask, so only the "did not finish
  starting" question offers a safe start there.
- **The safe start question is the platform's message box** (rfd). Where the native box cannot
  name its buttons (Windows without common controls v6) it shows OK and Cancel, and OK is the
  safe start.
- **Another running client is recognised on Windows only**, as in the original: its process
  list comes from `ServerProcessControl::runningNamed`, which only Windows implements.
- **One subscription per address, not per row.** Each C++ row widget subscribed its own
  `/control/<id>/<verb>` handlers; the shell keeps one subscription per address that any open
  row listens on and hands each message to every row that answers it, in row order, then to
  the rows holding the bank it names. Handlers for the same address therefore run rows first,
  banks second, rather than in the order the widgets happened to be built.
- **Item OSC triggers execute through the rundown's effects.** A row's own control makes an
  `Effect::Execute` and a "Play (OSC)" log line; the device calls behind `Effect::Execute` wait
  for the commands port, as the rundown's own playout does.

## Help menu and server tools (`src/host/help.rs`)

- **The Help windows are not modal.** Check for Updates, Download CasparCG
  Server, the bug report and What's New are egui windows over the main window
  rather than modal `QDialog`s. The main window's shortcuts stand aside while
  one is open, as they do for a modal dialog, but the panels stay clickable.
  One Download window per server can be open at a time.
- **What's New reads the change list built into the binary**
  (`docs/user/CHANGES.html`), as the original reads its Qt resource. It is not
  shown on startup from here: `Help::whats_new_on_startup` is for the startup
  sequence to call.
- **The bug report's about.txt reads the client's facts from Settings**
  (preview, OGraf, relay, template push and master flags). The relay's last
  poll says "never" until the relay runs in the shell, and the toolkit line
  names egui instead of Qt.
- **Server start and stop are offered only for the real client's servers.**
  Without a database (the examples), the Server Status panel gets no process
  control, so pretend servers never start anything on this machine.

## Drag and drop (`src/host/drag_drop.rs`)

- **Several Library rows dropped on the upper half of a row keep their
  order.** `insertRundownItem` placed each one at the anchor's row with paste
  offset 0 after making the previous one current, so they landed reversed.
  Every other place already kept the order.
- **A linked clone moved by dragging stays linked.** `dropMimeData` pasted
  the moved rows without `preserveCloneLinks`, which cleared their clone
  group ids; a move is not a copy, so the port keeps them.
- **A drop and the rows it takes from the same rundown are one undo step**
  ("Drag & Drop"), as in the original. A drop from another rundown is one step
  in each of the two rundowns, since each has its own history.
## Rundown files (`src/host/rundown_file.rs`, `src/host/one_rundown.rs`)

- **Prompts do not block.** `QMessageBox::exec()` runs its own event loop;
  an egui frame cannot. The Close Rundown, Quit Application, Recover
  Rundowns and warning boxes are drawn over the window until answered, and
  the window's shortcuts wait while one is up. What the original did after
  `exec()` returned happens when the answer comes, in the same order. The
  native file dialogs still block, as `QFileDialog` does.
- **The close box during the quit prompts** asks about the same rundown
  again rather than opening a second box; the original's modal box made a
  second close request impossible.
- **Auto-save and the recovery offer need the database.** The mock shell
  (`--example shell` without a database) never writes to or offers from
  `~/.CasparCG/Client/AutoSave`, so a demo cannot disturb a real session's
  recovery copies.
- **One rundown tab, until the tab port lands.** File > New Rundown and
  Open Rundown... reuse the one tab: an empty, never saved tab is reused at
  once; anything else is closed first with the Close Rundown prompt, as a
  closing tab is. Recover Rundowns opens the first copy and keeps the others
  on disk (said on the status bar) for the next start. Close Rundown does
  nothing with one tab, as in the original.
- **Rows keep what they were read as.** Until the rows hold the real
  commands, each row read from a file is written back from what was read,
  with the shell's edits (label, colour, channel, layer and the other common
  properties) laid over it, so a file the original saved reads back as saved
  (checked against every clean rundown in caspar-commands' golden file). A
  row added or duplicated in the shell is written with its type's defaults.

## Menu enabling, Export As-Run Log, sheet cache and relay (`src/host/main_menu.rs`, `src/host/as_run_export.rs`, `src/host/sheets.rs`)

- **Save as Preset follows the hosted rundown's state, not its signals**, until the shell hosts
  `caspar_rundown_tabs::Workspace` (which fires `SaveAsPresetMenuEvent` itself).
  `SelectionFollower` turns it on while there is a current item and a selection and off
  otherwise, which is the state at every point `RundownTreeWidget` fires; it changes the menu
  only and puts nothing on the bus.
- **Sheet Cache Bypass is greyed from the setting every frame**, not only as the Other menu
  opens (`aboutToShow`): egui draws an open menu every frame, so the two cannot be told apart.
- **The Export As-Run Log boxes are egui windows**, not modal `QInputDialog`/`QMessageBox`. The
  window's shortcuts stand aside while one is up, as for a modal dialog. The save box is the
  system's (`rfd`), as `QFileDialog::getSaveFileName` is.
- **The cache row's port is the configured one** (`SheetCacheServer::configuredPort`), as the
  original shows it, also while another program holds that port.
## Screens (`src/window.rs`, `caspar-screens`)

- **The window is constrained again when it changes screen or scale.**
  `constrainToScreen` runs at start-up and after a layout rebuild only, so in
  the C++ the maximum size stays the first screen's after the window is
  dragged to a larger or smaller one. The port works the maximum out again
  for the screen the window is now on, at its scale.
- **A window stranded on an unplugged monitor comes back** to the primary
  screen (see `crates/caspar-screens/DIFFERENCES.md`). The screens are read
  again every 3 seconds, and once a second while the window is hidden,
  because eframe stops drawing a window nothing shows.
- **On Wayland** nothing says where screens are, so the cap is the size of
  the monitor egui reports (task bars included) and the window is not
  moved; the compositor keeps it on screen.
- **Panel heights are fitted to the work area of the window's screen**, as
  `availableScreenHeight` does. Before the first frame that is the primary
  screen's; if the window opens on another screen, the layout is fitted
  again once in its first two seconds.


## Playout from the window (`onair_host.rs`)

- **Item timers run on the window's thread**, as the original's `QTimer`s
  ran on the GUI thread: `App::logic` runs them before each frame and, while
  the window is minimized or hidden, whenever a repaint is due, so a Delay,
  Duration or Auto-Loop does not stop when the window is minimized. A delay
  of 0 runs on the next frame, as a 0 ms `QTimer` runs on the next pass of
  the event loop.
- **A Shell Command item set to wait blocks the window** until its program
  ends or times out, as the original blocks its GUI thread on purpose. Item
  timers, GPI and OSC wait with it, as they did.
- **An HTTP item's reply is logged with the URL as Qt's `QUrl::toString`
  writes it** (`caspar_web`), as the original logs it; a client without a
  database (the examples) has no network runtime and sends nothing.
- **The Shotbox plays movies and stills only**: it keeps a copy of the row's
  basic fields (`caspar_ops::deps::ItemData`), not the whole command, so other
  types report that they wait. Transitions of a Shotbox copy are the defaults.
- **Until the shell's rundown holds `caspar_commands::Command`**, its rows are
  `BasicCommand`s, which play nothing (`PlayoutSource` returns `None`):
  Play/Stop/... run the rundown's own rules (current playing row, autoplay
  queue, activity) and no command is sent. Simple Mode's invoke override is
  dropped for the same reason.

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
  as in the original.
- **The GPI box closes when its worker's last handle is let go**, rather than
  by a call: same moment in the order, same result.
- **The time it took is logged** (`Closing the client took N ms`, debug).

## Smoke-test hook (`src/smoke.rs`)

- **`CASPAR_SMOKE_QUIT_FILE` closes the window.** Added for the packaged-build
  smoke test (`tests/smoke`, item 118): when the variable is set, the window
  looks for the file it names and, once it appears, logs which rundown is
  open and which servers are connected, then closes as through the window's
  close box. The C++ client has nothing like it; unset (always, outside the
  test) nothing changes.
