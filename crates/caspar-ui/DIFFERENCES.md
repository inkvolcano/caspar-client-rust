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
  limit) and Test Connection. Services whose crates have not merged (relay, sheets, template
  push, updater, GPI box, web server, keep-awake) answer from the settings crate's recording
  stand-in until they land.
- **Layout presets are not written from Settings yet.** Their JSON comes with caspar-common
  batch C; the dialog's stand-in rules would put another format into a real database, so
  `DbBackend` refuses those three writes until then (reading works).
- **The window follows the database after OK.** The configuration is reread, the appearance
  reloaded and the layout rebuilt, where the original reloads its style sheet and layout.
- **File and folder pickers are the platform's** (rfd), with the original's titles and Qt
  filters turned into the platform's (`qt_filters`).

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
  active, which is the same while the shell hosts one rundown. The rundown's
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
