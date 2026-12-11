# Developer guide

How the Rust client is put together, where each part of the C++ client went,
and how to port the next piece so that it behaves exactly as the original.

[PORTING.md](../PORTING.md) holds the rules and the module map; this guide is
the working manual around them. [coverage.md](coverage.md) says, file by file,
what is ported and what is not, and is the place to look before starting
anything.

- [Architecture](#architecture)
- [Crate map](#crate-map)
- [How a panel is hosted](#how-a-panel-is-hosted)
- [How an item plays](#how-an-item-plays)
- [How to port the next thing](#how-to-port-the-next-thing)
- [Oracles: proving "the same as the original"](#oracles)
- [Differences and known issues](#differences-and-known-issues)
- [Documentation](#documentation)
- [Dependencies](#dependencies)
- [Releases](#releases)
- [Before you push](#before-you-push)

## Architecture

The C++ client is a Qt application in which widgets, signals and business
rules are woven together: a rundown item widget decides what AMCP to send, a
`QTimer` on the same widget drives autoplay, and a `QSqlQuery` deep inside a
dialog reads a setting. The port separates those threads so that almost
everything can be tested without a window, a socket or a clock, and then
joins them again in one place: the shell (`caspar-ui`).

```mermaid
flowchart TD
    bin["caspar-client (bin)"] --> ui
    push["caspar-push (bin)"] --> settings
    ui["caspar-ui: shell, HostedPanels, host/*, settings_services"]
    ui --> panels["caspar-panel-* (action, inspector, library,<br/>ndi, rundown, settings, status)"]
    ui --> features["caspar-preview, caspar-sheets, caspar-ops,<br/>caspar-updater, caspar-rundown-tabs"]
    ui --> onair["caspar-onair (items on air: timers, auto-loop, shadows)"]
    onair --> rundown["caspar-rundown (tree, autoplay, undo)"]
    onair --> playout["caspar-playout (what an item sends)"]
    onair --> core
    ui --> core["caspar-core (event bus, device/library/OSC/GPI managers)"]
    rundown --> commands["caspar-commands (45 command types, rundown XML)"]
    playout --> commands
    playout --> amcp
    core --> amcp["caspar-amcp"]
    core --> db["caspar-db"]
    core --> osc["caspar-osc"]
    core --> gpi["caspar-gpi"]
    core --> repo["caspar-repository"]
    amcp --> common["caspar-common (src/Common rules)"]
    db --> common
    commands --> common
    common --> qt["qtcompat (Qt quirks that reach the wire)"]
```

The same picture in plain text, for a terminal:

```
                 caspar-client (bin)                    caspar-push (bin)
                         |                                     |
   caspar-ui: the shell. HostedPanels, host/<area>.rs,   caspar-settings
   settings_services, onair_host, rundown_host
     |               |                       |
 caspar-panel-*   caspar-preview, -sheets,  caspar-onair -------------+
 (draw + host     -ops, -updater,           (Player/Playout: items,   |
  traits)         -rundown-tabs, -rundown-io timers, auto-loops)      |
                                             /          \             |
                              caspar-rundown    caspar-playout        |
                              (tree, autoplay,  (Effects: AMCP text,  |
                               undo, clones)     timers requested)    |
                                     \              /                 |
                                     caspar-commands                  |
                                                                      |
                 caspar-core (event bus, managers) <------------------+
                 /        |        |        \         \
        caspar-amcp  caspar-db  caspar-osc  caspar-gpi  caspar-repository
        caspar-ndi   caspar-web   caspar-log   caspar-screens   caspar-settings
        caspar-dnd
                 (protocols, storage: sans-IO core + thin tokio/thread driver)
                                     |
                       caspar-common (src/Common rules)
                                     |
                       qtcompat (Qt's formatting quirks)
```

Arrows point down: a crate depends only on crates below it (the exact edges
are in each `Cargo.toml`; `cargo tree -p <crate> -e normal --depth 1` prints
them). Only `caspar-ui` and the test crates (`caspar-e2e`, `caspar-soak`)
see all of it.

### Principles that shape every crate

- **Sans-IO first.** Protocol crates split the decision from the I/O. In
  `caspar-amcp` the `parser` turns bytes into replies and `commands` builds
  command text, both pure; `connection` is the only part with a socket.
  `caspar-gpi` has `engine` (state machine, no I/O) under `serial`.
  `caspar-playout` returns a list of `Effect`s instead of calling a device.
  This is what lets the oracle feed the same input to the C++ and the Rust and
  compare.
- **Qt signals become events.** Where the original emits a signal, the port
  sends a value on a channel (a `tokio::sync` channel or `std::sync::mpsc`),
  for example `caspar_amcp::DeviceEvent` or `caspar_ndi::ReceiverEvent`.
  `caspar-core`'s event bus replaces `EventManager`.
- **The UI only draws.** Everything that decides something in the window
  (layout spans, header colours, menus, the panic double-Esc) lives in plain
  modules of `caspar-ui` with tests; `app.rs` and the panels draw what those
  decide. A panel asks for the rest of the client through its own `*Host`
  trait, which the shell implements (see
  [How a panel is hosted](#how-a-panel-is-hosted)).
- **Same bytes, same files.** Wire text and on-disk formats are the
  original's, character for character. Anything Qt does differently from Rust
  (`QString::arg(double)` is `%g` with six digits; `qChecksum` is
  CRC-16/X-25; `QString::compare` orders by UTF-16 code unit) goes through
  `qtcompat`, never through `format!`.
- **A panel's panic is not a crash.** The window draws each panel under
  `caspar_ui::panel_guard`; a panic there is logged and shown in the panel
  while playout and the server connections, which run on tokio, carry on.
  Every profile keeps `panic = "unwind"` for this. See
  [panics.md](panics.md).
- **Nothing on the window's thread waits.** File and network I/O, joins,
  process waits and device opens run on a thread of their own and come back
  through a channel the next frame reads; GPI and OSC triggers reach the
  rundowns in the frame loop, so a stalled frame stalls them too. The frame
  watchdog (`caspar_log::watchdog`, on in debug builds) logs any frame over
  50 ms with the part that ran long. See [ui-thread.md](ui-thread.md).
- **Unsafe code only where Rust cannot check.** Most crates
  `#![forbid(unsafe_code)]`; the eight that call NDI, Win32, CoreFoundation
  or libc allow it in one module each, with a `SAFETY:` comment on every
  block and a test for it. See [unsafe.md](unsafe.md) for the list and the
  rules; `tools/unsafe-audit.py` checks them in CI.
- **Runtime choices.** tokio for network I/O, rusqlite for the database
  (same schema and the 55 change scripts as text), egui for the
  window (panels laid out by `caspar_ui::dock`, a port of the C++ splitter
  and box layouts, not a docking library), `libloading` for the NDI runtime (loaded at run time as the original
  does), cpal for audio out.

### Names

A Rust module keeps the name of the C++ file it ports, in snake case
(`RundownTimingRules.h` -> `caspar_common::rundown_timing`), and its doc
comment names the source file. A reader should be able to hold the two side by
side. Functions keep their C++ names in snake case unless that would mislead.

## Crate map

36 crates under `crates/`, plus `xtask` (`cargo xtask check`, the port of
`tools/check-all.py`, and the check that every `.rs` file is reached by a
`mod`). Every crate is on `main`. What each one still
lacks is in [coverage.md](coverage.md) and [method-parity.md](method-parity.md),
which are regenerated and win where this table disagrees.

**Foundations** (no UI, no I/O of their own unless said)

| Crate | Ports (C++ `src/`) | Notes |
|---|---|---|
| `qtcompat` | Qt formatting that reaches the wire | `fmt_g`, CRC-16, UTF-16 compare, `toLongLong`. Shared: changes go through its owner. |
| `caspar-common` | `Common/` rules headers | One module per header. Number formatting through `qtcompat`. |
| `caspar-perf` | the workloads of `PERFORMANCE.md` | Generated inputs for benches; see [performance.md](performance.md). |
| `caspar-log` | `messageHandler` in `Shell/Main.cpp`, the log files | Also `crash::catch`, used by the window and the panel guard. |
| `caspar-settings` | `QSettings` INI, `LayoutPreset`, Push settings | Reads and writes the C++ client's settings files unchanged. |
| `caspar-screens` | screen geometry rules | Which screen a window may open on. |
| `caspar-dnd` | `QDrag`/`QMimeData` between programs (`QXcbDrag`, `QWindowsOleDropTarget`) | Rows and Library entries to and from other programs in Qt's MIME formats: XDND on X11, OLE on Windows; `caspar-ui::os_dnd` joins it to egui's drags. |
| `caspar-renderer` | none (Qt Widgets need no GPU) | Opens eframe windows: OpenGL first, wgpu down to a software adapter when OpenGL fails. See [software-rendering.md](software-rendering.md). |

**Protocols and storage** (sans-IO core plus a thin driver)

| Crate | Ports | Notes |
|---|---|---|
| `caspar-amcp` | `Caspar/` (AmcpDevice, CasparDevice, Models) | Parser and command builders are pure; `connection` is tokio with the five-second reconnect. |
| `caspar-osc` | `Osc/`, `lib/oscpack` | OSC 1.0 codec, UDP and WebSocket listeners, subscription registry, sender. |
| `caspar-gpi` | `Gpi/` | Serial GPI/GPO boxes; `engine` has no I/O. |
| `caspar-ndi` | `Ndi/`, `lib/ndi` | SDK loaded at run time; audio behind the `playback` feature. |
| `caspar-db` | `Core/Sql`, `DatabaseManager`, `Core/Models` | Owns the model types; opens and upgrades a C++ database unchanged. |
| `caspar-web` | `Web/` | HTTP GET/POST rundown actions. |
| `caspar-repository` | `Repository/` | Rundown repository and the RRUP device. |

**The client without a window**

| Crate | Ports | Notes |
|---|---|---|
| `caspar-commands` | `Core/Commands` | The 45 command types and their XML. |
| `caspar-core` | `Core/` managers, `EventManager` | `ClientCore`: event bus, device, library, OSC and GPI managers on the real crates. See its `lib.rs` and `DIFFERENCES.md` for the wiring. |
| `caspar-rundown` | the rules in `Widgets/Rundown` | `Rundown<C>`: tree, selection, undo, autoplay, gateways, linked clones, transforms. Returns `Effect`s. `file` reads and writes rundown XML. |
| `caspar-playout` | what `Rundown*Widget.cpp` send | `media` and `control`: an item's data in, AMCP text and timer requests out. Pure. |
| `caspar-onair` | `ItemScheduler`, `AutoLoopController`, the widgets' device calls | `Player` (no clock, no socket) and `OnAir` (tokio, real servers); see [How an item plays](#how-an-item-plays). |
| `caspar-rundown-io` | file handling in `Widgets/Rundown`, `offerAutoSaveRecovery` | Open, save, recent files, auto-save and recovery, without widgets. |
| `caspar-rundown-tabs` | `RundownWidget` | Every open rundown: tabs, split view, clipboard, presets, gateways across tabs. |
| `caspar-ops` | Shotbox, Trigger Banks, Simple Mode, show-operation dialogs | |
| `caspar-sheets` | Google Sheets data | Resolver, sheet cache, key usage. |
| `caspar-updater` | updates, server management, bug reports | Also process control for the Server Status panel. |

**Panels and the window**

| Crate | Ports | Notes |
|---|---|---|
| `caspar-panel-action` | `Widgets/Action` | |
| `caspar-panel-inspector` | `Widgets/Inspector` | Every section; `InspectorHost` is the shell's side. |
| `caspar-panel-library` | `Widgets/Library` | `LibraryPanel<VM>`: `DbViewModel` on the real database, `MockViewModel` without one. |
| `caspar-panel-ndi` | NDI viewer grid | |
| `caspar-panel-rundown` | the rundown tree view, tabs, menus, keys | Draws a `RundownView`; edits come back as `RundownAction`s. |
| `caspar-panel-settings` | Settings and configuration dialogs | Talks to the client through `SettingsBackend` and `SettingsServices`. |
| `caspar-panel-status` | status bar, Activity, Clock, Duration, HTTP Log, Performance, Server Status, Log Viewer | Each panel has its own `*Host` trait. |
| `caspar-preview` | Live, Preview, Audio Levels | FFmpeg built from source; see its README. |
| `caspar-widgets` | the style sheets' `QSpinBox`, `QComboBox`, `QCheckBox`, `QPushButton`, `setCornerWidget` | Controls every panel shares, styled by the shell from the theme's sheet; a panel's ≡ menu in its dock tab bar (`tab_menu`). |
| `caspar-ui` | `Shell/`, `MainWindow`, stylesheets, `AppearanceSettings` | The shell: docking, theme, menus, shortcuts, and every panel hosted on the running core. |

**Binaries and test crates**

| Crate | What |
|---|---|
| `caspar-client` | The client binary (`Shell/Main.cpp`): command line, startup, window. |
| `caspar-push` | The Template Push tool, a second binary (`src/Push`). |
| `caspar-docs` | Changelog check and the `release-notes` binary (`tools/check-changelog.py`, `tools/release-notes.py`). |
| `caspar-e2e` | End-to-end tests across the crates, against fake servers and the on-air smoke show. |
| `caspar-soak` | Hours of a looping rundown; run nightly (`.github/workflows/soak.yml`). |
| `caspar-perf-gates` | CI performance gates: startup, a 2,000-item rundown, a 10,000-clip Library, OSC at 50 Hz and an idle window, against main and budgets (`.github/workflows/perf.yml`, [performance-gates.md](performance-gates.md)). |
| `caspar-resilience` (`tests/resilience`) | A fake server that drops, stalls and refuses, and the client's connections against it. |
| `caspar-leaks` (`tests/leaks`) | Opens and closes rundowns, tabs, dialogs, the Live stream and server connections 1,000 times each; memory, threads, descriptors, child processes and egui textures must come back (CI job `leaks`). |

`oracle/` is not a crate: it is C++ that compiles the original. See
[Oracles](#oracles).

## How a panel is hosted

A panel crate does not know the shell. It draws, and it asks for everything
outside itself through a trait it declares, for example
`caspar_panel_status::clock::ClockHost` (`now_utc`, `save_setting`,
`save_collapsed`). The shell implements those traits and owns the panels.

```mermaid
flowchart LR
    dock["dock::PanelDock box<br/>(registry id, e.g. Clock)"] --> kind["panels::PanelKind::from_id<br/>(MainWindow::widgetById)"]
    kind --> draw["panels::draw<br/>one match arm per kind"]
    draw --> guard["panel_guard<br/>(a panic stays in the panel)"]
    guard --> panel["hosted.clock.ui(ui, host)"]
    panel -- "ClockHost calls" --> host["hosted::ShellHost<br/>config, Services, ClientCore"]
```

The pieces, all in `crates/caspar-ui/src`:

- **`hosted.rs`**: `HostedPanels` holds one instance of every panel and of
  the feature hosts (Library, rundown, status panels, NDI, preview media,
  on-air, ops, sheets, Action, Inspector). `ShellHost` is the shell's side of
  the panels' `*Host` traits: settings go to the window's `Config`, servers
  and channel locks to the core, preview and autostep mode are the shell's
  own. `HostedPanels::pump` hands each panel what the event bus said since
  the last frame.
- **`panels.rs`**: `PanelKind` (17 kinds, each with its registry id) and
  `draw`, which calls the panel's `ui`. The match is exhaustive, so a new
  kind does not compile until it has an id and an arm.
- **The panel's header** belongs to the dock: the shell draws every tab body
  inside `caspar_widgets::in_tab`, and a panel draws its ≡ menu with
  `caspar_widgets::panel_header` (or `corner_menu`), which puts it in the tab
  bar's corner, never a title row of its own. Spin boxes, combo boxes, check
  boxes and buttons come from `caspar_widgets` too, so they take the theme
  `theme::apply` installs.
- **`host/<area>.rs`**: what the window does for one area of menu commands
  or one panel whose hosting is more than a call: `inspector.rs` (selection,
  undo steps, `Bridge` as `InspectorHost`), `preview.rs`, `ops.rs`,
  `sheets.rs`, `server_config.rs`, `repository.rs`, `drag_drop.rs`,
  `undo.rs`, `main_menu.rs`, `as_run_export.rs`, `help.rs`, `action.rs`,
  `commands.rs`. Each takes its commands off `Shell::queued`.
- **`services.rs`**: `Services`, the running client behind the window
  (`ClientCore`: database, event bus, servers, library) and the Settings
  dialog over it. Without a database (examples, screenshots) the window runs
  on `mock.rs` data and panels get their mock view models.
- **`settings_host.rs` and `settings_services/`**: the Settings dialog on
  the real database (`DbBackend`) and its `SettingsServices` (`CoreServices`).
  `CoreServices` forwards each group of calls to a module of
  `settings_services/` once its crate is wired (`templates.rs` for template
  push and repository publishing, `updates.rs` for the update rows); a group
  not moved yet is answered by `caspar_panel_settings::mock::RecordingServices`.
- **`rundown_vm.rs`, `rundown_host.rs`, `onair_host.rs`**: the rundown panel's
  model over `caspar-rundown`, what a rundown asks the running client
  (`caspar_rundown::Host`), and items on air (next section).

To host a new panel:

1. Give the panel crate a `*Host` trait for what it needs from outside, and
   a `ui(&mut self, ui, &mut impl Host)` (or the shape its siblings use).
   Test the panel against a recording host in its own crate.
2. Add a field to `HostedPanels` and build it in `HostedPanels::new`, which
   runs both with `Services` (the real client) and without (mock data).
3. Implement the trait on `ShellHost` in `hosted.rs`, or in
   `host/<panel>.rs` when it needs more than a few lines.
4. Add the `PanelKind`, its id (the C++ registry id, unchanged, so saved
   layouts still open) and the arm in `panels::draw`.
5. If it listens to the bus, take a `Subscription` when it is built and
   drain it in `HostedPanels::pump`.
6. If the Settings dialog changes it, move the matching `SettingsServices`
   group into `settings_services/<group>.rs` and forward it from
   `CoreServices`.

## How an item plays

From a key press to bytes on a server's socket, for an item in the shell's
rundown:

```mermaid
sequenceDiagram
    participant W as Window (F2, Playout menu, GPI, Simple Mode)
    participant H as HostedPanels
    participant R as caspar-rundown
    participant O as caspar-onair Playout
    participant P as caspar-playout
    participant C as caspar-core / caspar-amcp
    W->>H: execute_playout(playout, source, item)
    H->>O: OnAirHost::execute(rundown, Outside, ...)
    O->>R: which rows the action reaches, autoplay, locks
    R-->>O: Effect::Execute { item, playout } ...
    O->>P: item data + Context (devices, shadows)
    P-->>O: Effect list: AMCP text, timers asked for
    O->>C: write(command) per server, shadows included
    C-->>O: OSC from the server (movie position)
    Note over H,O: every frame: HostedPanels::play -> OnAirHost::frame<br/>(rundown effects, due timers, movie OSC)
    O-->>H: caspar_onair::Event (status, activity, durations) for the panels
```

Step by step:

1. **The trigger.** A hotkey, the Playout menu, a GPI pulse, an OSC or HTTP
   trigger or Simple Mode reaches `HostedPanels::execute_playout`, the port
   of `RundownTreeWidget::executeCommand`. Rundown edits in the panel that
   play something (Preview from the Inspector, autoplay after an edit) leave
   `caspar_rundown::Effect`s on the rundown instead, which
   `HostedPanels::play` collects once a frame (`CoreRundownVm::take_effects`).
2. **The rundown decides which rows act** (`caspar-rundown`): selection,
   groups, locked channels, preview redirect, autoplay chains. Its answer is
   data: `Effect::Execute { item, playout }`, `ExecutePlay`,
   `ClearVideolayer`, status lines. It asks the outside world through
   `caspar_rundown::Host` (`rundown_host::CoreRundownHost`).
3. **On-air plays them** (`caspar-onair`). `OnAirHost` (in
   `caspar-ui/src/onair_host.rs`) keeps a `Playout` beside the rundown.
   For each item it asks `caspar-playout` what that item type sends
   (`caspar_onair::from_commands` turns a `caspar_commands::Command` row into
   a `PlayItem`), queues the Delay, Duration and Auto-Loop timers in Qt's
   firing order, and returns `Output`s.
4. **The servers get the text.** `caspar_onair::CoreEnv` writes each AMCP
   command to the server by name (`CasparDevice::writeMessage`) through
   `caspar-core`'s device manager and `caspar-amcp`'s connection, shadows
   included. GPO pulses go to the GPI box, OSC Output messages to
   `caspar-osc`'s sender.
5. **Time and feedback.** `HostedPanels::play` calls `OnAirHost::frame` once
   a frame (and from `App::logic` while minimized): due timers fire, and each
   movie row hears its channel and layer's OSC, which is how a movie with
   AutoPlay starts the next row. The window asks egui for a repaint at
   `OnAirHost::next_due`.
6. **Back to the panels.** `caspar_onair::Event`s (status bar text, activity
   rows, durations, the row's play state) wait in `HostedPanels` until the
   panels take them.

Without a window, `caspar_onair::OnAir` does the same on tokio's clock, and
`caspar_onair::Player` with no clock at all: the e2e tests
(`crates/caspar-e2e`, on `Rundown<caspar_commands::Command>`, the client's
real rows) and the soak test drive those.

The window's rundown panel holds a `caspar_rundown_tabs::Workspace` of
`Rundown<caspar_commands::Command>` tabs (`rundown_vm.rs`), with files through
`caspar-rundown-io` (`host/rundown_file.rs`). Each tab has its own
`OnAirHost`, which plays the real rows through `caspar-onair`'s
`PlayoutSource` impl for `Command`; a gateway into another tab goes to the
workspace, which executes it there (`HostedPanels::played`).

## How to port the next thing

1. **Pick it from the list.** Work items are numbered in the project's work
   item lists; [coverage.md](coverage.md) maps every C++ file to one. Take one
   crate, or one clearly bounded area of a crate, per branch.
2. **Read the original first, all of it.** Every public method of the class,
   every caller, and the tests: `tools/test-*.cpp` and `src/Tests/*Test.cpp`.
   `oracle/suites` builds and runs those suites on Linux, so you can see what
   the original reports today before writing the Rust test that says the same.
3. **Create the crate.** `crates/<name>/` with `Cargo.toml` using
   `edition.workspace = true` and `license.workspace = true`. The workspace
   picks crates up by glob: do not edit the root `Cargo.toml`. Start
   `src/lib.rs` with a doc comment that names the C++ files it ports and what
   is not in the crate yet.
4. **Split decisions from I/O.** Write the logic as plain functions or a state
   machine first (see [Architecture](#architecture)); add the tokio or thread
   driver last and keep it thin.
5. **Port the tests with the code.** Every check in the matching C++ suite
   becomes a Rust test with the same wording, so the two can be compared line
   by line. Name the source file at the top of each test module. Then run
   `python3 tools/test-port-audit.py <casparcg-client> > docs/test-coverage.md`:
   it lists every check of every suite against the Rust literal or `fn` that
   ports it, and exits 1 while any check is unmatched. A check that is
   deliberately not ported goes in its `WAIVED` table with the reason.
6. **Prove fidelity with an oracle** wherever the output is text on a wire or
   on disk, or a rule whose answer matters on air. See [Oracles](#oracles).
7. **Need something shared?** Do not edit `qtcompat` or `caspar-common` from a
   port branch. Put a private copy in your crate (`src/qt.rs`, or a module
   named `pending_<crate>.rs`) and say so in the PR; it is moved when merged.
   Do the same for a type another in-flight crate will own, and leave a note
   at the top of the stand-in saying who will replace it. CI's `stand-ins`
   job (`tools/ci/stand-ins.py`) fails on a stand-in, or a crate-local
   `qt.rs` / `qjson.rs` / `deps.rs` / `pending_*.rs`, that is not listed with its reason and
   item in `tools/ci/stand-ins-allow.json`; add the entry in the same PR and
   take it out when the stand-in goes.
8. **Record what you changed on purpose** in `crates/<name>/DIFFERENCES.md`,
   and add a reproduction for each bug the original has to
   [known-issues-in-cpp-client.md](known-issues-in-cpp-client.md). See
   [Differences and known issues](#differences-and-known-issues).
9. **Document the public API.** Every crate root carries
   `#![deny(missing_docs)]`, so an undocumented public item does not build.
   See [Documentation](#documentation).
10. **Open the PR against `main`.** Merge `origin/main` into your branch first;
    if `Cargo.lock` conflicts, take `main`'s and run `cargo build`.

When the C++ client changes after the port, follow
[porting-changes.md](porting-changes.md) instead: `tools/cpp-diff-to-rust.py`
maps a C++ commit range to the Rust crates, files and oracles to update.

### Patterns that recur

- **Qt `arg()` chains.** `QString("%1 %2").arg(a).arg(b)` re-substitutes
  `%N` found inside `a`. The port does not (a deliberate difference that
  applies everywhere); format all arguments in one pass.
- **Numbers on the wire.** Floats go through `qtcompat::fmt_g` (or
  `caspar-common`'s Qt-rounding `fmt_f`/`fmt_g` until they move), never `{}`.
- **Text from a server.** Decode as Qt's `QTextDecoder` does: one U+FFFD per
  byte of a truncated sequence, a leading BOM stripped (`caspar-amcp`'s
  `LineDecoder`).
- **Null pointers and out-of-range indexes.** Where the original would crash,
  the port does nothing (or skips the line) and the DIFFERENCES file says so.
- **Odd but relied on.** If a show could depend on it (for example a still
  item never sends `AUTO`), keep it, comment it where it is implemented, and
  test it.
- **Keys in the window.** eframe does not send Ctrl+X/C/V as key presses
  but as `Event::Cut`/`Copy`/`Paste` (and Paste only with text on the
  clipboard); the window hands them back as keys when no text field has the
  focus (`shortcuts::egui_input::clipboard_keys`), and egui's Emacs-style
  Ctrl+H/K/U/W edits are dropped in text fields, as Qt's fields have none
  (`is_emacs_edit_key`). A panel's keys act while
  it has the keyboard focus, not while the mouse is over it. A new shortcut
  or a panel's own key goes in `SHORTCUTS.md` (generated) and then in
  `crates/caspar-ui/tests/keys.rs`, which presses every row of it in the
  real window as eframe would (modifier keys, `ModifiersChanged`, the
  clipboard events) with the focus in each panel, and fails on a row it
  does not press. `CasparApp::record_keys` lets a test see what the keys ran.

- **Events, tab ids and the UI thread.** In the window, a match on an
  event or effect enum names every variant (no `_ =>`), a row id kept past
  one tab's call is a `TabItem`, and nothing waits on the UI thread. CI
  checks all three: see [review checks](review-checks.md).

## Oracles

An oracle is a small C++ program that compiles the original client's own
source, unmodified, against Qt 6 on Linux, feeds it a list of cases and prints
what it does. The output is committed as a golden file; a Rust test feeds the
port the same cases and compares. "The same as the original" is then checked
on every `cargo test`, not remembered.

### Layout

```
oracle/<name>/build.sh       builds the oracle and regenerates its golden file(s)
oracle/<name>/<name>_oracle.cpp
oracle/<name>/cases.txt      inputs (or under crates/<crate>/tests/golden/)
crates/<crate>/tests/golden/ golden output + ORIGINAL_COMMIT
crates/<crate>/tests/<name>.rs  replays the golden file against the port
```

`oracle/build.sh <client checkout>` runs every `oracle/*/build.sh`, so a new
oracle never needs that file edited. `cargo xtask check --oracle <checkout>`
does the same and fails if any golden file moved. (`amcp_oracle.cpp`, `db_oracle.cpp` and
`ndi_layout_oracle.cpp` sit at the top level from before that rule.)

### Where they live

Each oracle is a directory under `oracle/`; its golden files sit in the crate
it checks, under `tests/golden/`, with the test that replays them in that
crate's `tests/`.

| Crate | Oracles (`oracle/...`) |
|---|---|
| `qtcompat` | `qtcompat/` |
| `caspar-common` | `common_rules/`, `common_media/`, `common_batch_c/`, `rundown_helper/` |
| `caspar-amcp` | `amcp_oracle.cpp` |
| `caspar-db` | `db_oracle.cpp` + `db_oracle.sh`, `db/`, `perf/` |
| `caspar-osc` | `osc/` |
| `caspar-gpi` | `gpi/` |
| `caspar-ndi` | `ndi_layout_oracle.cpp` |
| `caspar-web`, `caspar-repository` | `web/`, `repository/` |
| `caspar-settings` | `settings/` |
| `caspar-log` | `log/` |
| `caspar-commands` | `commands/`, `item_factory/`, `rundown/` |
| `caspar-rundown` | `clone_sync/`, `rundown_transforms/` |
| `caspar-playout` | `playout/`, `playout-control/` |
| `caspar-onair` | `caspar-onair/`, `autoplay/` (timelines vs the C++ rundown widgets) |
| `caspar-rundown-io` | `rundown_io/` |
| `caspar-ops`, `caspar-sheets`, `caspar-updater`, `caspar-preview`, `caspar-push` | `ops/`, `sheets/`, `caspar-updater/`, `preview/`, `push/` |
| `caspar-panel-*` | `library/`, `panel_action/`, `panel_rundown/`, `open_from_url/`, `status_panels/` |
| `caspar-ui` | `shortcuts/`, `theme/` |
| `caspar-docs` | `release_notes/` (runs the original Python) |
| `caspar-e2e` | `e2e/`, `smoke/` (the C++ app itself, headless) |
| (none) | `suites/`: the original's own test suites, run by `.github/workflows/oracle.yml` |

[oracle/README.md](../oracle/README.md) has a row per program with exactly
what it drives; add yours there.

### Writing one

1. Copy the closest existing oracle: `oracle/playout/build.sh` for code that
   needs `moc` and several C++ sources, `oracle/common_rules/run.sh` for
   header-only rules, `oracle/gpi/run.sh` for Boost-only code with a scripted
   device on a pty.
2. `build.sh` takes the path of a casparcg-client checkout, compiles with
   `-std=c++17` and the include paths and `-D*_LIBRARY` defines the other
   oracles use, runs `moc` on every header with `Q_OBJECT`, and writes the
   golden file plus `ORIGINAL_COMMIT` (`git -C "$CLIENT" rev-parse HEAD`).
3. The only liberty allowed with the original is `#define private public`
   around its headers, so private state can be driven without a socket or a
   widget. Do not patch the C++; if something cannot be reached, stub what it
   calls (`oracle/suites/stubs` has examples).
4. Make the output line based and escape it so a diff is readable: one case
   per line, inputs, `=>`, outputs, tab-separated, with `\\ \t \n \r \u{HEX}`
   escapes. Print doubles with `%.17g` and compare them as numbers.
5. Cover the edges: empty, `%` signs, non-ASCII and emoji, negative zero,
   values past the end of a list, malformed server replies. The bugs the port
   has found so far were all at the edges.
6. Where the port deliberately differs, keep the original's answer in the
   golden file and list the case in a `*.divergent` file beside it, with the
   port's answer and a pointer to the DIFFERENCES entry. The Rust test checks
   both.
7. Write the replay test in the crate (`crates/<crate>/tests/<name>.rs`),
   add a row to [oracle/README.md](../oracle/README.md) and any extra
   packages to the table under [Running them](#running-them), and commit the
   golden file, `ORIGINAL_COMMIT`, `build.sh` and the `.cpp` together.

### Running them

```
sudo apt-get update
sudo apt install g++ pkg-config qt6-base-dev qt6-5compat-dev
git clone https://github.com/inkvolcano/casparcg-client /tmp/casparcg-client
oracle/build.sh /tmp/casparcg-client
```

Per-oracle extra packages:

| Oracle | Extra packages |
|---|---|
| `db_oracle.sh` | `libqt6sql6-sqlite` |
| `gpi/` | `libboost-dev libboost-thread-dev libboost-chrono-dev` (no Qt) |
| `osc/` | `CLIENT=` and `OSCPACK=` (CasparCG/oscpack at the client's submodule pin) |
| `playout/`, `playout-control/` | `libboost-dev` |
| `suites/` | see [oracle/suites/README.md](../oracle/suites/README.md) |

A changed golden file is a change in the original's behaviour (or in the
cases): read the diff before committing it, and commit it with the change that
needed it.

The oracles run on Linux; the golden files they write are committed, so the
Rust tests run on every platform in CI without Qt.

## Differences and known issues

Three places, each with its own reader:

- **`crates/<name>/DIFFERENCES.md`**: every place the port deliberately
  behaves differently from the original, and every odd behaviour kept on
  purpose, with the reason. For the next developer. (The list in PORTING.md
  holds the cross-cutting ones and those from before per-crate files.)
- **[known-issues-in-cpp-client.md](known-issues-in-cpp-client.md)**: each
  bug found in the original, with a reproduction against the C++ build and its
  severity, so nick can decide whether to patch the client still in
  production. No change is made to the C++ repository.
- **The "The Rust Client" section of `docs/user/CHANGES.md` and
  `CHANGES.html`**: what an operator would notice. Add a line there when a fix
  changes what someone sees on screen or on air, in both files.

## Documentation

`docs/` is laid out as:

| Path | What |
|---|---|
| `docs/user/MANUAL.html` | The user manual, carried over from the C++ client with notes where the Rust client differs |
| `docs/user/CHANGES.md`, `CHANGES.html` | The changelog; the HTML is what the What's New dialog shows (`include_str!` it) |
| `docs/user/migrating.md` | Operator guide to moving from the C++ client and back; its known-gaps list is checked on release day, and a new operator-visible difference in a `DIFFERENCES.md` belongs here too |
| `docs/testing/windows.md`, `macos.md`, `linux.md` | Manual test plans run by hand before a release, one per platform; only what CI and the acceptance run cannot check. Keep the three in step when a step changes |
| `docs/testing/flakes.md` | Every flaky or red CI test found in the Actions history, its cause and fix, and the workflow concurrency rule that keeps the runner queue short |
| `docs/testing/ci-speed.md` | Where CI time goes, what was cut (nextest, fewer jobs, cache and concurrency rules), and the nightly integration of all open pull requests |
| `docs/user/ORIGINAL_COMMIT` | The C++ commit the user docs were carried over from |
| `docs/developer-guide.md` | This guide |
| `docs/coverage.md` | Port coverage, generated by `tools/coverage-audit.py` |
| `docs/porting-changes.md` | The playbook for porting a later C++ change: `tools/cpp-diff-to-rust.py`, oracle, golden files, port, DIFFERENCES.md |
| `docs/method-parity.md` | Every public method and signal of src/Caspar, Osc, Gpi, Repository, Web, Ndi, Core and Common mapped to Rust, generated by `tools/method-parity-audit.py` (reasons for the rest under "Method parity" in each crate's DIFFERENCES.md; the oracle workflow runs it with `--check`) |
| `docs/parity/playout-window.md` | Every item type and playout action from the keys, GPI and OSC in the Rust window against the whole C++ client, generated in part by `oracle/playout_window/report.py` (item 160), again with the preview redirect on (PVW); a follow-up scenario covers the preview channel, server OSC (Auto Play, Auto-Loop), GPI/OSC Output, HTTP, Shell Command and a shadow server |
| `docs/parity/status-window.md` | Every status bar message, Server Status slot and window title change of the C++ client, checked in the Rust window (item 163); open gaps at the end |
| `docs/parity/server-errors.md` | What each client shows when a server answers a command or listing with 400-502, nothing, or a dropped connection, captured from both whole applications over AT-SPI (`oracle/server_errors`, item 359) |
| `docs/parity/settings-window.md` | Every Settings field changed in the Rust window vs the C++ dialog: rows written, signals, effects (item 162), and who reads each setting (the five unread ones are now read) |
| `docs/parity/tabs-window.md` | Rundown tabs, split view, the ≡ menu, clipboard, presets and cross-tab gateways of the C++ `RundownWidget`, checked in the Rust window (item 174); open gaps at the end |
| `docs/parity/attention.md` | Every sound, flash, raise and activate of the C++ client and of Qt itself (message box and menu sounds on Windows, one-window dialogs, Readiness Show), and the Rust window at the same moments (item 428) |
| `docs/parity/between-rundowns.md` | Rows dragged between rundowns, preset and Library drops, tab moves and which rundown Edit > Undo acts on, checked against the C++ client (item 201) |
| `docs/parity/message-boxes.md` | Every QMessageBox and QInputDialog of the C++ client, its icon, buttons, default and Esc result, and the Rust counterpart on the shared helper (item 231); `tools/message-box-audit.py --check` keeps it complete |
| `docs/parity/dialogs.md` | How every dialog opens and answers keys in the C++ client (size, smallest size, placement, focus, default button, Tab stops, Enter, Esc, nothing remembered) and in Rust (item 400); recorded by `oracle/dialog_behaviour/build.sh`, sizes and placement checked by `caspar-common/tests/dialog_behaviour.rs`. A new dialog takes a row in `caspar_common::dialog_behaviour` and `OsWindow::behaviour` |
| `docs/parity/context-menus.md` | Every right-click menu of the C++ client (entries, order, separators, checkables, disabled states) next to the Rust one, and the C++ stale-index bug (item 232) |
| `docs/parity/layout-carryover.md` | Panel layouts arranged in one client and opened in the other, both ways, through both windows; what is stored, what is not (window geometry), fixes and heights still drawn differently (item 235) |
| `docs/test-coverage.md` | Every C++ test check and the Rust test that ports it, generated by `tools/test-port-audit.py` |
| `docs/mutants.md` | Mutation testing with cargo-mutants: which crates, the weekly job on changed code, known survivors, and the scores of items 351-353 |
| `docs/acceptance.md` | The venue acceptance run: a scripted show day on the C++ client, the Rust client over the same install, and the C++ client put back, generated by `tools/acceptance/run.py` (see `tools/acceptance/README.md`) |
| `docs/known-issues-in-cpp-client.md` | Bugs in the C++ client found while porting |
| `docs/accessibility.md` | Screen readers and keyboard: what names each control, the Tab order per panel, Ctrl+F6, what is checked and what to check by hand (item 120) |
| `docs/release.md` | The release dry run: how to run one (a dispatch of `release.yml`) and what the last one found |

### User docs

The manual and changelog describe one client. When a feature lands in the C++
client after `docs/user/ORIGINAL_COMMIT`, carry its sections over (newest
section at the top of the changelog, as the original does) and update
`ORIGINAL_COMMIT`. When the Rust client changes something a user sees, write
it in the manual where the feature is described, in both changelog files, and
in plain words: what the operator gets, not how it was done.

`cargo test -p caspar-docs` runs the port of `tools/check-changelog.py`: every
feature the fork added must be described in both `CHANGES.md` and
`CHANGES.html`. Add an entry to its list when a change gives somebody
something they could notice.

`cargo run -p caspar-docs --bin release-notes -- --since-build 321` prints
what `CHANGES.md` gained since a build, for a release's notes (the port of
`tools/release-notes.py`). The build number is `DEV_BUILD_ID` in
`crates/caspar-ui/src/shell.rs`; `--version-file` points it elsewhere.

### Rustdoc

Every public item gets a doc comment that says what it is in the client's
terms and which C++ it ports, for example

```rust
/// `CasparDevice::playMovie`: `PLAY 1-10 "AMB" ...`, as the original sends it.
pub fn play_movie(...) -> String
```

Every library and binary root in the workspace has `#![deny(missing_docs)]`:
an undocumented public item, field or variant does not build. A new crate or
binary adds the attribute in its first commit;
`crates/caspar-docs/tests/missing_docs.rs` reads the workspace members from
the root `Cargo.toml` and fails if any `src/lib.rs`, `src/main.rs` or
`src/bin/*.rs` lacks it. The `doc` CI job builds the docs with
`RUSTDOCFLAGS=-D warnings`, so a broken intra-doc link or an unescaped
`<placeholder>` (put it in backticks) fails as well.

Build the docs locally with

```
cargo doc --workspace --no-deps --open
```

## Dependencies

Versions shared by several crates live in `[workspace.dependencies]`; see
[dependencies.md](dependencies.md) for the rules, the feature flags and how
test-only code is kept out of release builds, and for Dependabot and the
MSRV (`rust-version`, checked by the `msrv` CI job). Upgrading egui is a
port of its own: see [upgrading-egui.md](upgrading-egui.md),
including how to check the panels visually.
MSRV (`rust-version`, checked by the `msrv` CI job). Upgrading egui or
egui_dock is a port of its own: see [upgrading-egui.md](upgrading-egui.md),
including how to check the panels visually. Everything egui cannot yet do the
way Qt does, and the plan to close each, is in [egui-limits.md](egui-limits.md);
a new toolkit-caused difference gets a row there, not only a DIFFERENCES entry.

## Releases

Version numbers, the build number (which continues the C++ client's) and the
release feature set are in [releasing.md](releasing.md).

## Before you push

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the same on Linux, Windows and macOS, with `cargo nextest run` in
place of `cargo test` (about 3 minutes instead of 8 on Linux; `cargo install
cargo-nextest`, then `cargo nextest run --workspace`, plus `cargo test
--workspace --doc` and the `harness = false` targets nextest leaves out; see
docs/testing/ci-speed.md). If you touched an oracle, run
its `build.sh` and commit the regenerated golden file with the change.

Code behind `#[cfg(windows)]` is not compiled on Linux. Before pushing a
change to it, check it from Linux as CI's `windows-cross` job does (needs
`gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 nasm cmake` from apt):

```sh
rustup target add x86_64-pc-windows-gnu
cargo clippy --target x86_64-pc-windows-gnu --workspace --all-targets --all-features -- -D warnings
```

The Windows package itself is tested on Windows 10, 11 and ARM64 by
`windows-matrix.yml` (docs/windows-matrix.md).
