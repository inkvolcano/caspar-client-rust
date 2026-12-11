# Porting plan

The source is the customised CasparCG Client, Qt 6 / C++17, about 158,000
lines in `src/`. This document maps every part of it to a Rust crate, sets the
order the work happens in, and states the rules the port follows.

## Rules

1. **No shortcuts.** Nothing from the C++ client is linked, wrapped or called.
   Third-party protocol libraries the original vendors (oscpack, the NDI SDK)
   are replaced by Rust implementations or Rust crates, except where a vendor
   SDK is the only way to reach the hardware (NDI), which is then loaded at
   runtime exactly as the original does.
2. **Same bytes on the wire.** Every AMCP command, OSC message and HTTP request
   is the text the original sends. Qt formatting quirks that reach the wire
   (`QString::arg(float)` is `%g`, `qChecksum` is CRC-16/X-25) live in the
   `qtcompat` crate and are checked against Qt itself.
3. **Same data on disk.** The SQLite schema and its change scripts, the rundown
   XML and the settings are read and written unchanged, so a venue can move
   between the old and the new client and back. The way back is checked by
   `oracle/reverse/` (the C++ client reading what the Rust client wrote) and
   each crate's `tests/reverse.rs`. A new database change script
   (`ChangeScript-263` and on) lands in the C++ client first: the C++
   `upgradeDatabase` leaves a database at or above its own version alone, so
   a C++ build going back to a newer Rust schema would run on it unawares.
4. **Tests come across too.** Every `tools/test-*.cpp` and `src/Tests/*Test.cpp`
   check is ported as a Rust test with the same wording, and the header-only
   rules are additionally compared against the compiled original by the oracle.
5. **Bugs are kept unless they are bugs on air.** Where the original's behaviour
   is odd but something may rely on it, it is kept and commented. Where it is a
   plain defect (for example `%N` in a clip name being substituted by Qt's
   chained `arg()`), the port fixes it and lists it under *Deliberate
   differences* below.
6. **UI is egui** (chosen 2026-12-10). The panels are laid out by
   `caspar_ui::dock`, our own port of `MainWindow::rebuildLayout` (splitters,
   box and grid layouts, `PanelResizeHandle`), which replaced egui_dock
   (EL-10). Everything below the UI is
   UI-independent and testable without a window.

## Module map

| C++ (`src/`) | Lines | Rust crate | Notes |
|---|---:|---|---|
| Qt behaviour the port depends on | - | `qtcompat` | `%g`, CRC-16, `toLongLong`; `qchar` (Qt's own class and case-fold tables), `string` (UTF-16 length/left/compare, case-insensitive search by folding), `utf8` (`fromUtf8`, streaming `QStringDecoder`), `file_info`, `percent`, `color` (`QColor(QString)`, `fromHslF`, `qRound`), `url` feature (`QUrl`, `QUrlQuery`, IDNA). Oracle: `oracle/qtcompat/build.sh` |
| `Common/` (57 files, the testable "rules") | 9,544 | `caspar-common` | header-only rules, one module each |
| `Caspar/` AmcpDevice, CasparDevice, Models | 1,575 | `caspar-amcp` | sans-IO parser + tokio connection |
| `Osc/` + `lib/oscpack` | 604 + vendored | `caspar-osc` | OSC 1.0 codec, UDP + WebSocket listeners |
| `Gpi/` | 1,283 | `caspar-gpi` | serial GPI/GPO boxes |
| `Repository/` | 390 | `caspar-repository` | rundown repository + RRUP device |
| `Web/` | 139 | `caspar-web` | HTTP GET/POST actions |
| `Ndi/` + `lib/ndi` | 751 | `caspar-ndi` | runtime-loaded NDI SDK |
| `Core/Sql`, `DatabaseManager`, `Core/Models` | 2,804 SQL + manager | `caspar-db` | rusqlite, same schema and 55 change scripts; owns the model types |
| `Core/Commands` (45 command types) | ~9,000 | `caspar-core` | commands, XML (de)serialisation, registries |
| `Core/` managers (Device, Event, Gpi, Osc, Library, Thumbnail) | ~5,000 | `caspar-core` | event bus replaces Qt signals |
| `Widgets/Rundown` (autoplay, groups, timing) | 42,294 | `caspar-rundown` + `caspar-panel-rundown` | logic split out of the widgets first; the view is `caspar-panel-rundown` |
| `Widgets/Rundown/RundownWidget` (tabs, split panes, cross-tab gateways, find in all rundowns), clipboard copy/paste, Save as Preset | 1,918 | `caspar-rundown-tabs` | every open rundown at once, without widgets; XML through `XmlCodec`. Oracle: `oracle/rundown_tabs/build.sh` |
| `Widgets/Utils/ItemScheduler`, `AutoLoopController`, the item widgets' device and shadow calls | 250 + in the widgets | `caspar-onair` | joins `caspar-rundown`, `caspar-playout` and `caspar-core`: timers in Qt's order, auto-loop, shadows, autoplay hand-over |
| `Widgets/Utils/ItemScheduler`, `AutoLoopController`, the item widgets' device and shadow calls | 250 + in the widgets | `caspar-onair` | joins `caspar-rundown`, `caspar-playout` and `caspar-core`: timers in Qt's order, auto-loop, shadows, autoplay hand-over |
| `Widgets/Rundown/RundownWidget` (tabs, split panes, cross-tab gateways, find in all rundowns), clipboard copy/paste, Save as Preset | 1,918 | `caspar-rundown-tabs` | every open rundown at once, without widgets; XML through `XmlCodec`. Oracle: `oracle/rundown_tabs/build.sh` |
| `Widgets/Inspector` | 11,103 | `caspar-ui` | |
| `Widgets/Library`, other panels and dialogs | ~50,000 | `caspar-ui` | panels in `caspar_ui::dock` frames |
| `MainWindow::constrainToScreen`, `QScreen` | - | `caspar-screens` | screens, work areas and scale factors from the OS (Windows, macOS, X11; none on Wayland); placement rules. Used by `caspar-ui::window::ScreenClamp` |
| (none: Qt Widgets paint in software) | - | `caspar-renderer` | opens eframe windows with OpenGL, or with wgpu down to a software adapter (WARP, lavapipe) over Remote Desktop, in VMs and on basic drivers; `CASPARCG_RENDERER`. See docs/software-rendering.md |
| `Shell/` | 607 | `caspar-client` (bin) | application entry; window shell, layout, themes in `caspar-ui` |
| `Widgets/Rundown` file handling (`openRundown`, `saveRundown`, auto-save, `checkForSaveBeforeQuit`), `MainWindow::offerAutoSaveRecovery` | - | `caspar-rundown-io` | open, save, save as, recent files, recovery copies in `~/.CasparCG/Client/AutoSave`, the recovery offer, unsaved-changes prompts as data. Oracle: `oracle/rundown_io/build.sh` |
| `Shell/Main.cpp` messageHandler, crash dumps, `tools/read-crash-dump.ps1` | - | `caspar-log` | daily log file and retention, panic hook, Windows minidumps; `read-crash-dump` bin, and `cargo xtask symbolicate` on every OS |
| `Push/` | 2,355 | `caspar-push` (bin) | the push/assignments tool |
| QSettings (Push), data folder, `Common/LayoutPreset` storage | - | `caspar-settings` | INI/registry/plist as Qt stores them, layout preset JSON |
| (none: the crates joined) | - | `caspar-e2e` | tests only: a rundown file saved by the C++ client, opened and played on servers the test plays on sockets |
| (none: a real server) | - | `caspar-real-server` (`tests/real_server`) | tests only: the engine, Library and OSC against CasparCG Server 2.4.3 and its media scanner, checked by what the server reports (`INFO`, OSC, an HTML template that reports back); `.github/workflows/real-server.yml` |
| `Tests/`, `tools/test-*` | 1,647 + ~60 suites | tests in each crate + `oracle/` | |

## Order of work

Each step is one or more reviewable pull requests.

1. **Foundation** - workspace, `qtcompat`, the oracle harness, `caspar-common`
   (Timecode, Xml, MediaListing, StreamCommand to start), `caspar-amcp`.
2. **The rest of `Common/`** - the ~45 remaining rules headers with their
   `tools/test-*.cpp` suites.
3. **Protocols** - `caspar-osc` (replacing oscpack), `caspar-gpi`, `caspar-web`,
   `caspar-repository`.
4. **Data** - `caspar-db` with the schema and every change script, tested by
   upgrading a database written by the C++ client.
5. **Core** - the 45 command types and their XML round trip
   (`CommandSerializationTest`), models, registries, managers.
6. **Rundown logic** - autoplay, nested groups, timing, undo, pulled out of
   `Widgets/Rundown` into a UI-free crate and tested on its own.
7. **UI** - egui shell, docking layout and presets, then panel by panel:
   Rundown, Inspector, Library, Live, meters, settings, dialogs.
8. **Packaging** - Windows/macOS/Linux builds, the updater against
   `casparcg-builds` releases.

## Deliberate differences

Kept on purpose, though odd: `loadStill` never sends `AUTO` (its format string
has one placeholder fewer than its arguments, so Qt drops it). Sending it
would change what plays on air.

- Command builders do not re-substitute `%1`..`%99` found inside clip, template
  or file names. Qt's chained `QString::arg` does, so a file named `50%2.mov`
  was sent with its name mangled.
- The AMCP reply parser resets after every reply. The original skipped the
  reset after a failed one (code 400 and up): after a `400 ERROR` it never
  delivered another reply or connection change until restarted, and after a
  one-line failure it reported the next reply with the failed line in place of
  its own. Shown by the oracle; see
  `crates/caspar-amcp/tests/golden/replies.divergent`.
- Each AMCP connection starts with fresh line and decoder state. The original
  kept a half-read line across a reconnect and glued it to the new server's
  first reply.
- Disconnecting cancels a pending reconnect. The original's five-second timer
  could still reconnect after a Disconnect that came soon after a Connect.
- Where the original would index past the end of a malformed server reply
  (for example a `THUMBNAIL LIST` line with no size), the port skips the line
  instead of crashing.
- NDI (`caspar-ndi`) loads the runtime on macOS and Linux as well as Windows
  (the original says "Only supported on Windows"): the same bundled-copy and
  `NDI_RUNTIME_DIR_V6` lookup, then the bare library name for the system
  loader, as the SDK's own examples do.
- NDI: a runtime whose function table lacks a function the client calls
  unconditionally is refused at load (`LoadError::MissingFunction`); the
  original would call the null pointer.
- NDI preview frames are scaled with the crate's own filters. The output size
  is exactly `QImage::scaled(..., Qt::KeepAspectRatio)`'s, but smooth-scaled
  pixels can differ by a few levels from Qt's; they only reach the screen.
- NDI audio playback also opens output devices that take only float samples
  (common on CoreAudio and WASAPI), feeding them converted 16-bit samples,
  where `QAudioDevice::isFormatSupported(Int16)` could refuse them.
- `caspar-db`: a `GpiPort` row whose `Action` is not a playout type made
  `Playout::fromString` throw and the client exit; the row is now skipped and
  logged.
- `caspar-db`: the library queries filtered by device pasted each address
  between quotes into the SQL, so an address containing `'` broke the query and
  the list came back empty. The addresses are now bound as parameters.
- GPI box (`caspar-gpi`): when a box that has already reported its port
  counts goes away, the original sets an already-fulfilled promise, the IO
  thread throws `promise_already_satisfied` and the client terminates. The
  port keeps the known counts and reconnects.
- GPI box: a read or write error in the half second between opening the port
  and the first keep-alive check leaves the original's writer marked busy for
  good, so the box never connects until the client restarts. The port closes
  the port and retries.
- GPI box: `gpo_switch` never stores its state, so `get()`, `toggle()` and the
  level re-sent on reconnect read an uninitialised member. The port keeps the
  state. (`GpiDevice` uses only pulse outputs, so the client never hit this.)
- GPI box: on Unix the serial port is opened exclusively (the `serialport`
  crate sets `TIOCEXCL`), so a second program cannot open it at the same
  time. Port counts are `async` and wait up to the same one second instead of
  blocking the caller.
- Check Before Going Live: the locked-channel finding is built with chained
  `QString::arg`, so an item labelled `100% %1` came out as garbage with the
  channel and server in the wrong places. The port writes the label as typed.
- Undo steps are packed in `qCompress` format and unpack the original's steps,
  but the compressed bytes are miniz_oxide's, not Qt's zlib's. They never leave
  memory.
- Layout spans (`caspar-ui`, `MainWindow::rebuildLayout`): when a panel
  spanning to the right runs into the main column, the C++ fills the rest of the
  span leftwards with a loop that counts `i++` instead of `i--`, so it covered
  its own column twice (a grid wider than the group) and could index past the
  end of the column list. The port walks left as intended.
- Layout spans: the same spanning panel listed in two side columns made the C++
  advance the wrong column's cursor and loop forever while building the window.
  The port advances the column the panel was found in, which is what the C++
  does in every case that does not hang.
- Layout spans: span panels at the same position in different columns were put
  in order by `std::sort`, which may reorder equals; the port keeps them in
  column order.
- File > Open Recent Rundown: the C++ ignored any recent path containing
  "Clear", because it told the Clear Menu entry apart by its text. The port
  tells them apart by entry.

## Working in parallel

Several porting threads work at once, one crate each. To keep them from
colliding:

- **One crate per thread.** Create `crates/<name>/` and touch nothing outside
  it except, where unavoidable, adding a line to this file's module map. The
  workspace picks crates up by glob, so the root `Cargo.toml` never needs
  editing.
- **Shared code goes through its owner.** `qtcompat` (Qt formatting and parsing
  behaviour) and `caspar-common` (ports of `src/Common`) are shared. If you need
  something added there, put it in your own crate's `src/qt.rs` for now and say
  so in your PR; it gets moved when merged. Look in `qtcompat` first: it
  already has `QChar` classes and case folding, UTF-16 `left`/`size`,
  case-insensitive `contains`/`startsWith`/`endsWith`/`compare` (Qt folds,
  it does not lower-case), `fromUtf8` and the streaming decoder, `QFileInfo`
  names, `cleanPath`, `absolutePath`, percent encoding,
  `QColor(QString)`/`fromHslF`, `qRound`/`qBound`, `mid`/`section`/
  `simplified`/`rightJustified`/`arg(int, width, base, fill)`, `toInt(&ok,
  base)`, `QDir::entryList`, text-mode reading, MD5 hex and `QUrl`. Use them
  rather than `to_lowercase`, `from_utf8_lossy` or `trim` where Qt's answer
  matters. All JSON goes through `caspar_common::qt_json` (Qt's parser and
  writer); CI (`tools/ci/qt-json-check.py`) refuses a crate's own `qjson.rs`
  and serde_json in a crate whose JSON is Qt's.
- **Port the tests with the code.** Every check in the matching
  `tools/test-*.cpp` and `src/Tests/*Test.cpp` becomes a Rust test with the
  same wording. Name the source file at the top of each test module.
- **Prove fidelity against the original.** Where output is text on a wire or
  on disk, add an oracle program under `oracle/` that compiles the original
  C++ against Qt 6 (`apt install qt6-base-dev qt6-5compat-dev`) and writes a
  golden file the Rust tests compare against. `oracle/amcp_oracle.cpp` is the
  pattern.
- **Record every deliberate difference** with the reason in your crate's own
  `crates/<name>/DIFFERENCES.md` (not in this file, which every thread would
  otherwise edit in the same place). Give each new entry an id
  (`python3 tools/differences-index.py --assign`) and a test that asserts the
  Rust behaviour with a `// difference: <id>` comment above it, then rerun
  the script to refresh `docs/differences-index.md`. The list below keeps the cross-cutting
  ones and those recorded before this rule.
- **Oracles live in their own folder**: `oracle/<name>/build.sh` taking the
  path of the C++ checkout. `oracle/build.sh` runs every one of them, so it
  never needs editing.
- **Branches and PRs.** Branch `port/<crate>` from `main`, open a PR against
  `main`. Rebase on `main` before asking for review; if `Cargo.lock` conflicts,
  take `main`'s and run `cargo build` to regenerate it.
- **Before pushing:** `cargo fmt --all`, then `cargo xtask check` (format, clippy,
  every `.rs` file reached by a `mod`, the panel registry consumers, and
  `cargo test --workspace`, with one summary; `--fast` skips clippy and doc tests,
  `--oracle <checkout>` also rebuilds the oracle and flags any golden file that moved).
