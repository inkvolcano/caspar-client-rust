# Oracle

Programs that compile the original C++ client's own code, unmodified, against
Qt 6 and print what it does. The Rust tests compare against their output, so
"the same as the original" is checked rather than remembered.

```
sudo apt install qt6-base-dev qt6-5compat-dev
git clone https://github.com/inkvolcano/casparcg-client /tmp/casparcg-client
python3 oracle/decided_fixes/apply.py /tmp/casparcg-client
oracle/build.sh /tmp/casparcg-client
```

**Decided fixes.** Where nick answered "fix both" in
`docs/decisions-for-nick.md`, the Rust client already behaves the fixed way
and the C++ client is to be fixed the same way. Until that is on the C++
client's main branch, `oracle/decided_fixes/apply.py` makes those edits in the
checkout (in place: use a scratch clone), so the golden files describe the
fixed C++ client. `tools/ci/run-oracles.sh` copies the checkout it is given
to `target/oracle-client` and applies them there, leaving yours alone, and
reports a failed apply as the `decided_fixes` row without building anything;
run it by hand on a scratch clone before any single `build.sh`. It is idempotent, stops when a C++ file changed
so that neither the original nor the fixed text is there, and its edits are
the reference for the C++ fix itself. So far: Q2a (template/HTTP rows
replaced on read), Q4 a/b/c (shadows), Q7 (skipped spring hour), Q12
(`DurationUnit`).

`build.sh` regenerates every `*.golden` file and records the original's commit
in `ORIGINAL_COMMIT` beside them. Commit the regenerated files with the change
that needed them; a diff in a golden file is a change in the original's
behaviour and needs reading.

`common_rules/run.sh` and `common_media/build.sh` clone the original themselves
when `CASPARCG_CLIENT` is not set, and check out the commit recorded in
`crates/caspar-common/tests/golden/<name>.ORIGINAL_COMMIT`, so regenerating
reproduces the committed golden file. To move the pin, run with
`ORIGINAL_COMMIT=main` (or any commit) and commit the new golden file together
with the updated `ORIGINAL_COMMIT` file.

The oracle nightly (`.github/workflows/oracle-nightly.yml`) runs all of them
through `tools/ci/run-oracles.sh`. Every test that needs an oracle, and the
workflow that runs it, is listed in `docs/testing/oracle-tests.md`; add a row
there with a new one.

| Program | Drives | Golden files |
|---|---|---|
| `markdown/markdown_oracle` (`oracle/markdown/build.sh`) | Qt's `QTextEdit::setMarkdown` as `UpdateDialog` and `ServerDownloadDialog` call it, over the release notes in `crates/caspar-common/tests/markdown/` (real casparcg-builds bodies, the build 322 notes): every block and fragment of the document it builds; with `PICTURES` and `FONTS`, pictures for `tests/visual/release-notes/run.sh` | `crates/caspar-common/tests/golden/markdown.golden` |
| `repository/differential_oracle` (`oracle/repository/build.sh`) | `Repository/RrupDevice` and `RepositoryDevice` on the random RRUP streams `crates/caspar-repository/tests/differential.rs` writes, read by read through a scripted socket; set `RRUP_ORACLE` to its path to test fresh seeds (the nightly run does, 5000 cases) | `crates/caspar-repository/tests/data/differential.golden` |
| `bus_differential/build/bus_oracle` (`oracle/bus_differential/build.sh`) | `Core/EventManager`, `DeviceManager`, `LibraryManager` and `ThumbnailWorker`, unchanged (the original's own CMake), with real `CasparDevice`s against servers in the process on a virtual clock, one process per case, on the random bus event / server reply cases `crates/caspar-core/tests/bus_differential.rs` writes (connect, refuse, drop, CLS/TLS/DATA/THUMBNAIL/INFO/VERSION listings, Settings rows added, moved and removed, refreshes, auto refresh, locks, timed locks, time passing); set `BUS_DIFF_ORACLE` to its path to test fresh seeds (the nightly run does, 2000 cases). See `oracle/bus_differential/README.md` | `crates/caspar-core/tests/golden/bus_differential.{cases,transcript}.gz` |
| `gpi/differential_oracle` (`oracle/gpi/differential.sh`) | `Gpi/gpio-client.cpp` (`serial_port_device`) against a scripted GPI box on a pty, one per case, on the random scripts `crates/caspar-gpi/tests/differential.rs` writes (noise, partial frames, fast toggles, subscriptions changing, GPO pulses, port counts, the box going away); set `GPI_ORACLE` to its path to test fresh seeds (the nightly run does, 400 cases) | `crates/caspar-gpi/tests/data/differential.golden` |
| `two_clients_db/dbclient` (`oracle/two_clients_db/build.sh`) | `Core/DatabaseManager` in two client processes on one database file, with `crates/caspar-db/examples/dbclient` as the Rust client, every pair, through `scenario.py` (another program holding the file is Python's sqlite3); work item 291 | `crates/caspar-db/tests/two_clients/*.txt` |
| `rundown_history/history_oracle` (`oracle/rundown_history/build.sh`) | Each past build's own `Core/Commands` (`releases.txt`: the last build of each version since the fork, and the upstream client), saving every item type as a rundown and a preset, and the current client opening those files; `layout_preset` for named layouts (work item 293) | `crates/caspar-rundown-io/tests/compat/` |
| `amcp_oracle` | `Caspar/AmcpDevice`, `Caspar/CasparDevice` (commands, replies, and `readMessage` framing through Qt's UTF-8 decoder) | `crates/caspar-amcp/tests/golden/` |
| `shortcuts/` (`shortcuts_oracle`, `map_oracle`) | Qt's `QKeySequence` text, `QLineEdit`/`QTextEdit` shortcut overrides (offscreen, Windows' keyboard scheme, and xcb under Xvfb for X11's) and `QShortcutMap` (offscreen), and `Common/HotkeyRelease.h` on a scripted trace; also runs `tools/test-hotkeyrelease` | `crates/caspar-ui/tests/golden/shortcuts/` |
| `number_fields/` (`locale_oracle`, `spin_oracle`; `oracle/number_fields/build.sh`) | Every `QLocale`'s number data, `QLocale::toInt`/`toDouble`/`toString` on random (seeded) text per locale, and real `QSpinBox`/`QDoubleSpinBox` sessions (typing, Up/Down, Page Up/Down, Ctrl, the wheel, Enter, focus out) under nine locales (items 277, 278); the client's own fields come from `settings_window/` and `inspector_window/` with `SPIN_FIELDS=1` | `crates/qtcompat/src/locale_data.rs`, `crates/qtcompat/tests/golden/locale.txt.gz`, `crates/caspar-widgets/tests/golden/spin/`, `crates/caspar-ui/tests/golden/number_fields/` |
| `text_fields/` (`text_fields_oracle`) | Real `QLineEdit`, `QPlainTextEdit` and `QTextEdit` widgets (Qt only, no client checkout) on typed keys, clicks and menu entries, offscreen (Windows key scheme) and on xcb under Xvfb (X11 scheme); see `docs/parity/text-fields.md` | `crates/qtcompat/tests/golden/text_fields/` |
| `rundown_search/` (`search_oracle`) | `RundownWidget`'s search bar functions cut out of `RundownWidget.cpp` (`extract.py`), on stand-in rundown tabs of real `QTreeWidget`s, driven by keys and clicks offscreen; see `docs/parity/tabs-window.md` | `crates/caspar-ui/tests/golden/rundown_search.{cases,golden}` |
| `item_view_keys/` (`item_view_oracle`) | Random key and click sequences on `QTreeWidget`s and `QListWidget`s set up as the client's lists (Library, Settings, Open Rundown, Find/Readiness/Versions): current row, selection, expanded and ticked rows, `activated`, accepted keys, type-ahead (item 395) | `crates/caspar-common/tests/golden/item_view/` |
| `locale_time/` (`locale_time_oracle`) | `Common/TimeTriggerRules.h` across DST changes and every local-time stamp the client writes or reads, per zone (`TZ=`), under eight locales that must agree; see `docs/locale-time.md` | `crates/caspar-ui/tests/golden/locale_time/` |
| `sheets/` (`sheets_oracle`, `oracle/sheets/build.sh`) | `SheetDataResolver` (rows, template declarations, quota and strain), `SheetsProjectRegistry`, `SheetCacheServer` over a real socket, `RelayClient`'s pure functions and the Sheets panel's data XML, on the hand-written cases and on random (seeded) ones from `gen_cases.py` (item 176: unicode from every plane, formulas as text, empty and ragged rows, a 2,500-row sheet, relay manifests and trees); `gen_cases.py` also writes `common_rules/sheets_random_cases.txt` (run sheet starts, live run sheet, relay check-in) | `crates/caspar-sheets/tests/golden/`, `random/*.gz`; `crates/caspar-common/tests/golden/common_rules_sheets_random.txt` |
| `dst_triggers/` (`dst_triggers_oracle`) | Random (seeded, `gen_cases.py`) time-trigger ticks, as-run writes and rundown version names around both DST changes in Amsterdam and four southern zones (item 172) | `crates/caspar-ops/tests/golden/dst_triggers/` |
| `ops_differential/` (`ops_differential_oracle`) | Random (seeded, `gen_cases.py`) inputs through find/replace, readiness, rundown versions, Shotbox, time trigger, as-run, watch folder and template installer rules, `installFile` and `QDir::cleanPath` (item 175) | `crates/caspar-ops/tests/golden/differential/` |
| `undo_stack/undo_stack_oracle` (`oracle/undo_stack/build.sh`, needs only qt6-base-dev) | Qt's `QUndoStack` holding commands built like `TreeSnapshotCommand` (first redo skipped), on random push/undo/redo/`setUndoLimit`/clear scripts from `crates/caspar-rundown/tests/undo_stack_vs_qt.rs`; then fresh scripts live (item 354) | `crates/caspar-rundown/tests/golden/undo_stack_vs_qt.*` |
| `settings/settings_oracle` (`oracle/settings/build.sh`) | Qt's `QSettings` INI format, `QJsonDocument` compact output, `Common/LayoutPreset.h`, `PushWindow::loadSettings` | `crates/caspar-settings/tests/golden/` |
| `playout-control/control_oracle` | `Caspar/CasparDevice` as the mixer rundown widgets call it, `QProcess::splitCommand`, the OSC item's `QString` conversions | `crates/caspar-playout/tests/golden/control.*` |
| `network/probe` (`oracle/network/run.sh`) | `QNetworkAccessManager` as the updater and Template Push use it (transfer timeout, no `sslErrors` handler) against the local servers of `network/servers.py`, one per case of `network/cases.txt`: refused, closed and reset connections, non-HTTP answers, short bodies, 50 and 51 redirects, `https` to `http`, and certificates self-signed, untrusted, expired, not yet valid and for another host (`network/make_certs.py` wrote the fixed ones in `crates/qtcompat/tests/data/tls`). The Rust tests run the same servers (`qtcompat::network::testing`) | `crates/qtcompat/tests/golden/network.golden` |
| `ptree_write/ptree_write_oracle` (`oracle/ptree_write/build.sh`, needs `libboost-dev`) | Boost 1.83 `write_xml` (default settings) of what `read_xml` read, for every document of `ptree.cases` and `ptree_write.cases`, and `pasteItemsAsLinkedClones`'s clipboard rewrite (clone group ids put into each copied `<item>`, then `write_xml`) | `crates/caspar-commands/tests/golden/ptree_write.golden` |
| `locale_names/` (`oracle/locale_names/build.sh`) | `QLocale(name).name()` and Linux `QLocale::system().name()` (`LC_ALL`/`LC_MESSAGES`/`LANG`/`LANGUAGE`): writes `crates/caspar-web/src/qt_locales.rs` (the locales Qt has data for) after checking caspar-web's lookup rule against every language, script and territory code, then 550 seeded cases (`cases.py`) | `crates/caspar-web/tests/golden/locale_names.golden` |
| `ndi_layout_oracle` | NDI SDK headers in `lib/ndi/include`: struct, field and function-table layout | `crates/caspar-ndi/tests/golden/` |
| `preview/preview_differential` (`preview/differential.sh`, also run by `preview/build.sh`) | Random cases from `crates/caspar-preview/tests/differential.rs` through `StreamCommand.h`, `PresenterOutputRules.h`, `ReferenceCaptureRules.h`, `NdiInputRules.h`, `LoudnessMeter.h` (random audio from a shared splitmix64 stream, readings compared bit for bit) and `MeterBallistics.h`; then fresh random cases straight against the oracle | `crates/caspar-preview/tests/golden/differential.golden.gz` |
| `template_view/template_view` (`template_view/compare.sh`, needs Qt WebEngine, WebKitGTK and Xvfb) | Template preview in Qt WebEngine driven by copies of PreviewWidget's template functions (`mirror.py` checks they are current) and `TemplatePreviewData.h`, against the Rust Preview panel with wry: scripts, template calls, markup and pictures ([docs/visual/template-preview.md](../docs/visual/template-preview.md)) | `crates/caspar-preview/tests/golden/template_view/*.json` |
| `common_media/common_media_oracle` | Batch B of `src/Common`: media info, loudness/meters, NDI and presenter commands, reference capture/image strings, watch folders, OGraf, template preview/root/scan, and Qt's JSON reader/writer through them (`common_media/build.sh`) | `crates/caspar-common/tests/golden/common_media.txt` |
| `theme/theme_oracle` | `Common/Global.h` colours and `ChannelColor`, `Common/ChannelBadge.h`, `QColor::fromHslF`, and the three themes' stylesheets rendered offscreen (pixels sampled per palette field, plus a gallery PNG) | `crates/caspar-ui/tests/golden/theme/` |
| `qt_chrome/chrome_oracle` | The three themes' `QScrollBar` (subcontrol rects for nine cases, pixel rows, clicks, held-button repeat), `QToolTip` (font, size, margins, palette, placement, timing hints), item-view hover/selection/focus colours and which controls change on focus, offscreen with the client's fonts and Linux sheets (`qt_chrome/build.sh <client>`; `compare.py` makes the side-by-side pictures in `docs/visual/qt-chrome/`) | `crates/caspar-ui/tests/golden/qt_chrome/` |
| `commands/commands_oracle` | `Core/Commands` (all 45 types), `CloneGroupRegistry`, `KeyValueModel`; Boost 1.83 `read_xml` and typed `get`, `QXmlStreamWriter`, and the rundown file wrapper of `RundownTreeBaseWidget`/`RundownTreeWidget` (open, save, undo snapshot) (`commands/build.sh`, needs `libboost-dev`) | `crates/caspar-commands/tests/golden/` |
| `rundown/rundown_oracle` (`oracle/rundown/build.sh`) | the rundown file compatibility corpus: every one of the 46 item types with every property off its default, written by File > Save, Save as Preset + Export Preset, and the auto-save recovery copy, plus hand-edited and older files opened and saved; `audit.py` checks every element any `readProperties` reads is in the corpus | `crates/caspar-commands/tests/compat/` |
| `open_from_url/open_from_url_oracle` (`oracle/open_from_url/build.sh`) | `Widgets/Rundown/OpenRundownFromUrlDialog` itself (DatabaseManager stubbed) against a local HTTP server, plus `RundownTreeWidget`'s URL download, MD5 and repository subscription split; needs `qt6-base-dev-tools` for `uic` | `crates/caspar-panel-rundown/tests/open_from_url/golden.txt` |
| `log/oracle` | `Shell/Main.cpp` `messageHandler` and `logKeepDays`, cut out of the file unchanged by `log/build.sh`: the daily log file, its retention, stderr, a `qFatal` (time stamps and thread ids masked) | `crates/caspar-log/tests/golden/` |
| `rundown_transforms/transforms_oracle` | `RundownTreeWidget::absorbTransforms` / `extractTransforms`, cut from the original source unchanged and run on the original commands in a real `QTreeWidget` (`rundown_transforms/build.sh`, needs what `commands/` needs) | `crates/caspar-rundown/tests/golden/transforms.*` |
| `clone_sync/clone_sync_oracle` | Linked clones: the original commands and `CloneGroupRegistry`, with `RundownWidgetHelper::setupCloneSupport` cut from the header unchanged, run on scripted reads, edits, links, unlinks and removals with a real event loop (`clone_sync/build.sh`, needs what `commands/` needs) | `crates/caspar-rundown/tests/golden/clone_sync.*` |
| `rundown_mouse/rundown_mouse_oracle` (`oracle/rundown_mouse/build.sh <client>`) | Every mouse button with every modifier on the original's own `RundownTreeWidget` (rows, a group, a group's rows and indentation, under the rows; single and double clicks; sequences from `gen_cases.py`), through Qt's input path (`QTest` on the `QWindow`, offscreen): selection in `selectedItems()` order, current row, focus, open groups, the Inspector's last `RundownItemSelectedEvent`, the context menu. See `docs/parity/rundown-mouse.md` | `crates/caspar-ui/tests/golden/rundown_mouse.golden` |
| `clone_factory/clone_factory_oracle` (`oracle/clone_factory/build.sh <client> [cases] [seed]`) | Linked clones and new rows at random in the original's own rundowns: the real `RundownTreeWidget`, `RundownItemFactory`, item widgets and `CloneGroupRegistry` built with the client's CMake (as `inspector_window` does). `gen_cases.py` adds Library items of every type, Create Linked Clone, Copy/Paste/Paste as Linked Clones across tabs, Unlink, Delete and edits; each pass prints every tab's `serializeTree()`. Steps that would hit known issue #39 are skipped; Create Linked Clone is given the port's deliberate whole-command copy | `crates/caspar-rundown/tests/golden/clone_factory.*` |
| `selection/selection_oracle` (`oracle/selection/build.sh <client> [cases] [seed]`) | Which rows are selected and which is current after every rundown operation, in the original's own `RundownTreeWidget` built with the client's CMake: Library rows added, selections made, Delete, Ctrl+X/C/V, Ctrl+Shift+D, Ctrl+arrows, Ctrl+G/U, Ctrl+Z/Y and Ctrl+L pressed through QTest on the window (so the held modifiers are real), drags inside the rundown, Find and Replace's Show, groups opened and closed. `gen_cases.py` adds random cases to `cases.txt`; steps that crash the original or lose rows (known issues 95-97) or hit a deliberate difference are skipped. Table: `docs/parity/selection.md` | `crates/caspar-ui/tests/golden/selection.*` |
| `perf/perf_oracle`, `perf/perf_db_oracle` (`oracle/perf/build.sh`) | the original timed on the bench workloads: AMCP framing and parsing, MediaListing, applySort, UndoSnapshot, RundownTiming, `QImage::scaled`, DatabaseManager | `oracle/perf/build/cpp.txt` (not committed; compared in `docs/performance.md`) |
| `rundown_io/names_oracle` (`oracle/rundown_io/build.sh`) | `Common/AutoSaveNaming.h` on `crates/caspar-rundown-io/tests/names.txt`: recovery copy names for Unix and for Windows (the path as `QFileSystemEntry` hands it to `QFileInfo` there), the marker line and reading it back from damaged first lines, and `QDir::homePath()` for `$HOME` values (where the auto-save folder and the database with the recent-rundowns list are) | `crates/caspar-rundown-io/tests/golden/names.txt` |
| `rundown_tabs/clipboard_oracle` (`oracle/rundown_tabs/build.sh`) | `RundownTreeBaseWidget::copySelectedItems`, `writeProperties` and `pasteAsLinkedClones` cut out unchanged, on rows selected in a given order (Copy, Save as Preset, Paste as Linked Clones); cases from `gen_cases.py` | `crates/caspar-rundown-tabs/tests/golden/clipboard.golden` |
| `tables/tables_oracle` (`oracle/tables/build.sh <client>`) | The original's tables driven by mouse and keys (item 398): the real `SettingsDialog` servers and OSC output trees and the real `InspectorTemplateWidget` data tree, built with the client's CMake libraries, offscreen. `cases.txt` clicks, double clicks, keys, typing, header drags and viewport widths; each step prints the current cell, selection, scrolling, focus, the dialog opened, keys passed on, clipboard, rows written and column widths/order | `crates/caspar-common/tests/golden/tables.*` |
| `rundown_io/oracle` (`oracle/rundown_io/build.sh`) | `RundownTreeWidget::openRundown`, `saveRundown`, `checkForSave`, `writeAutoSaveCopy`, `openAutoSaveCopy`, `RundownWidget`'s auto-save functions, quit and close prompts, `MainWindow::offerAutoSaveRecovery` and `RundownVersionsDialog::keepVersion`, cut out of the sources unchanged by `extract.py` and run on `tests/scenario.txt` with the widgets, dialogs, database and event bus stubbed | `crates/caspar-rundown-io/tests/golden/scenario.txt` |
| `command_line/caspar-client` (`oracle/command_line/build.sh`) | `Shell/Main.cpp` `parseCommandLine` and the switch after it, cut out of the file unchanged, in a `QApplication` on xcb (so Qt's own `argv` options are taken first), once per line of `cases.txt` | `crates/caspar-client/tests/golden/command_line.golden` |
| `panel_action/action_oracle` | `Widgets/Action/ActionWidget.ui` through `uic`, under each theme: tile sizes, `QListView` wrap points (widths 150-520 px), colours, tab size (`panel_action/build.sh`, needs `qt6-base-dev-tools` for `uic`) | `crates/caspar-panel-action/tests/golden/` |
| `drag_look/autoscroll_oracle` (`oracle/drag_look/build.sh`) | `QAbstractItemView`'s auto-scroll under a drag in a `QTreeWidget` set up as `RundownTreeWidget.ui` and `RundownTreeBaseWidget` set theirs up (per-pixel, no Qt drop indicator, drags taken without `DraggingState`); the timer is fired by hand so the scroll values do not depend on the machine | `crates/caspar-common/tests/golden/drag_autoscroll.golden` |
| `reverse/` (`oracle/reverse/build.sh`) | The other direction: the original's `DatabaseManager`, command `readProperties`, `importPreset`, `QSettings`, `LayoutPreset.h`, `RundownVersions.h` and `AsRunLog.h` reading what the Rust client wrote (see `reverse/README.md`); needs `libqt6sql6-sqlite` and `libboost-dev` | `crates/*/tests/reverse/` |
| `library_differential/harness` (`oracle/library_differential/build.sh <client> [build-dir]`) | The original `LibraryWidget` with its real `DatabaseManager`, `DeviceManager` and `EventManager`, linked from the client's CMake `shell` objects, over a random fixture database per case (servers with clashing names, addresses and shadows; rows with Unicode, case pairs, `%`/`_`, odd timecodes, sizes and stamps; presets; drop-frame and sort settings), then the operator's steps (filter + Enter, server filter picks, sort choice): every list's rows, page titles, server filter and sort after each. `crates/caspar-panel-library/tests/differential.rs` writes the cases; set `LIBRARY_ORACLE` to the harness to test fresh seeds (the nightly run does, 2,000 cases) | `crates/caspar-panel-library/tests/differential/cases/*.golden` |
| `library_refresh/harness` (`oracle/library_refresh/build.sh <client> [build-dir]`, reuses `library_differential`'s client build) | The original `LibraryWidget` over a fixed fixture (300 clips, images, templates, stored data, presets) through `library_refresh/script.txt`: scrolls, clicks, a search, a collapsed Tools category, then the `*Changed` events `LibraryManager`, `deviceRemoved` and the thumbnail worker fire after a refresh; after each step every list's selection, current row, first row in view, scroll bar and row count, the open page, the search text, the focus widget and Tools' collapsed categories (item 427). `crates/caspar-panel-library/src/refresh_tests.rs` replays the script on the panel | `crates/caspar-panel-library/tests/golden/library_refresh.golden` |
| `differential_amcp/build.sh` | builds `amcp_oracle`, `playout/playout_oracle` and `playout-control/control_oracle` without touching any golden file, for the random differential tests (`crates/caspar-amcp/tests/differential.rs`, `crates/caspar-playout/tests/differential.rs`; CI: `.github/workflows/differential-amcp.yml`, 500 cases per PR, 10,000 nightly) | none: cases are generated each run |
| `failure_modes/oracle` (`oracle/failure_modes/build.sh`) | `DatabaseManager::initialize` and `updateConfiguration` on a damaged, truncated and locked database, `parseRundownXml` on broken rundown files, `ServerConfigXml::parse` on broken configs, and `QFile` on a full disk (`/dev/full`); needs `libqt6sql6-sqlite` and `libboost-dev`, Linux only | `crates/caspar-e2e/tests/failure_modes/golden/original.txt` |
| `smoke/` (`oracle/smoke/build.sh`) | the whole C++ application (CMake build of `src/`) under Xvfb against a scripted CasparCG server (`fake_server.py`), with `crates/caspar-e2e/tests/fixtures/smoke.xml` open, driven through `smoke.scenario` by real key presses (xdotool), a GPI box on a pty and OSC on the control port (`capture.py`); every AMCP line per step. `smoke/rust.sh` drives the Rust window through the same steps | `crates/caspar-e2e/tests/fixtures/smoke.transcript` |
| `playout_window/` (`oracle/playout_window/build.sh`) | the whole C++ application as `smoke/` runs it, with `fixtures/playout_window.xml` (one row of every item type, from `make_fixture.py`) open: every playout action on every row from the keys, a 12-input GPI box and OSC `/control/`, plus timed delay/auto-play/loop rows (times from a `MARK` the driver writes to the server). `playout_window/rust.sh` plays it on the Rust window; `report.py` writes the matrix in `docs/parity/playout-window.md`. With a second argument `playout_window_more` (`make_more.py`): a preview channel, the server's movie OSC (Auto Play, Auto-Loop), GPI and OSC Output, HTTP, Shell Command and a shadow server, all recorded by the driver | `crates/caspar-e2e/tests/fixtures/playout_window.transcript`, `playout_window_more.transcript` |
| `server_errors/` (`oracle/server_errors/build.sh`) | the whole C++ application as `smoke/` runs it, with the fake server answering commands and listings with 400-502, nothing or half a reply (`FAKE` faults), read back after each step over AT-SPI (`surfaces.py`) and from its log; `server_errors/rust.sh` plays it on the Rust window and `compare.py` compares (item 359) | `crates/caspar-e2e/tests/fixtures/server_errors.transcript` |
| `smoke/` (`oracle/smoke/build.sh`) | the whole C++ application (CMake build of `src/`) under Xvfb against a scripted CasparCG server (`fake_server.py`), with `crates/caspar-e2e/tests/fixtures/smoke.xml` open, driven through `smoke.scenario` by real key presses (xdotool), a GPI box on a pty and OSC on the control port (`capture.py`); every AMCP line per step. `smoke/rust.sh` drives the Rust window through the same steps. `SHOW=gateways` plays the gateway and group show instead (`gateways_show.py` writes its rundown; item 221) | `crates/caspar-e2e/tests/fixtures/smoke.transcript`, `gateways.transcript` |
| `playout_window/` (`oracle/playout_window/build.sh`) | the whole C++ application as `smoke/` runs it, with `fixtures/playout_window.xml` (one row of every item type, from `make_fixture.py`) open: every playout action on every row from the keys, a 12-input GPI box and OSC `/control/`, plus timed delay/auto-play/loop rows (times from a `MARK` the driver writes to the server). `playout_window/rust.sh` plays it on the Rust window; `report.py` writes the matrix in `docs/parity/playout-window.md` | `crates/caspar-e2e/tests/fixtures/playout_window.transcript` |
| `smoke/` (`oracle/smoke/build.sh`) | the whole C++ application (CMake build of `src/`) under Xvfb against a scripted CasparCG server (`fake_server.py`), with `crates/caspar-e2e/tests/fixtures/smoke.xml` open, driven through `smoke.scenario` by real key presses (xdotool), a GPI box on a pty and OSC on the control port (`capture.py`); every AMCP line per step. `smoke/rust.sh` drives the Rust window through the same steps. `SHOW=gateways` plays the gateway and group show instead (`gateways_show.py` writes its rundown; item 221) | `crates/caspar-e2e/tests/fixtures/smoke.transcript`, `gateways.transcript` |
| `playout_window/` (`oracle/playout_window/build.sh`) | the whole C++ application as `smoke/` runs it, with `fixtures/playout_window.xml` (one row of every item type, from `make_fixture.py`) open: every playout action on every row from the keys, a 12-input GPI box and OSC `/control/`, plus timed delay/auto-play/loop rows (times from a `MARK` the driver writes to the server). `playout_window/rust.sh` plays it on the Rust window; `report.py` writes the matrix in `docs/parity/playout-window.md`. With a second argument `playout_window_more` (`make_more.py`): a preview channel, the server's movie OSC (Auto Play, Auto-Loop), GPI and OSC Output, HTTP, Shell Command and a shadow server, all recorded by the driver | `crates/caspar-e2e/tests/fixtures/playout_window.transcript`, `playout_window_more.transcript` |
| `bidi_text/bidi_text_oracle` (`oracle/bidi_text/build.sh`, Qt only, no client checkout) | Qt's own text engine on `cases.txt` (Hebrew, Arabic, mixed-direction clip names, numbers, brackets, explicit overrides/isolates, marks, emoji sequences) in Open Sans with the test fonts: `QTextLayout::cursorToX` at every grapheme boundary for auto and left-to-right paragraphs, and a `QLineEdit` walked with Left/Right, Delete and Backspace (see `docs/bidi-text.md`) | `crates/caspar-ui/tests/golden/bidi_text/` |
| `smoke/` (`oracle/smoke/build.sh`) | the whole C++ application (CMake build of `src/`) under Xvfb against a scripted CasparCG server (`fake_server.py`), with `crates/caspar-e2e/tests/fixtures/smoke.xml` open, driven through `smoke.scenario` by real key presses (xdotool), a GPI box on a pty and OSC on the control port (`capture.py`); every AMCP line per step. `smoke/rust.sh` drives the Rust window through the same steps. `SHOW=gateways` plays the gateway and group show instead (`gateways_show.py` writes its rundown; item 221) | `crates/caspar-e2e/tests/fixtures/smoke.transcript`, `gateways.transcript` |
| `playout_window/` (`oracle/playout_window/build.sh`) | the whole C++ application as `smoke/` runs it, with `fixtures/playout_window.xml` (one row of every item type, from `make_fixture.py`) open: every playout action on every row from the keys, a 12-input GPI box and OSC `/control/`, plus timed delay/auto-play/loop rows (times from a `MARK` the driver writes to the server). `playout_window/rust.sh` plays it on the Rust window; `report.py` writes the matrix in `docs/parity/playout-window.md`. With a second argument `playout_window_pvw` (`make_fixture.py --pvw`): the same matrix with the preview redirect on, a 59.94 preview channel and a shadow on its own address. With `playout_window_more` (`make_more.py`): a preview channel, the server's movie OSC (Auto Play, Auto-Loop), GPI and OSC Output, HTTP, Shell Command and a shadow server, all recorded by the driver | `crates/caspar-e2e/tests/fixtures/playout_window.transcript`, `playout_window_pvw.transcript`, `playout_window_more.transcript` |
| `emoji_fonts/emoji_fonts_oracle` (`oracle/emoji_fonts/build.sh`, Qt only, no client checkout) | Qt's fontconfig font fallback for Open Sans on a Linux desktop's fonts (`fonts.conf`: DejaVu Sans, Noto Color Emoji): per grapheme of the fixture labels in `labels.txt`, whether a colour font draws it and in how many glyphs (see `docs/emoji.md`) | `crates/caspar-ui/tests/golden/emoji_fonts/` |
| `file_dialog/file_dialog_oracle` (`oracle/file_dialog/build.sh <casparcg-client>`, run inside `tests/visual/desktops/desktop.sh kde`) | Qt 6.4's widget `QFileDialog` as the client opens it on Plasma 5 (client fonts and theme stylesheets, Flat/Curve/Light x open/save/folder, a fixed folder): geometry of every child, labels, tool and push buttons, combos, sidebar places (and whether each is valid), header sections, rows with sizes/types/dates, icons as PNG | measured constants and tests in `crates/caspar-ui/src/qt_file_dialog/` |
| `xml_names/xml_names` (`oracle/xml_names/build.sh`, Qt only, no client checkout) | QXmlStreamReader on `<a:Xb .../>` and `<aXb/>` for every UTF-16 unit X from U+0080: which characters Qt takes first and later in a name part (`QXmlUtils::isNCName`) | `crates/qtcompat/tests/golden/xml_name_chars.txt` |

The only liberty taken is `#define private public` around the original's
headers, so the reply parser can be fed lines without a socket.

## Nightly run

`.github/workflows/oracle-nightly.yml` runs every oracle each night against
the latest `main` of the original client (`tools/ci/run-oracles.sh`, which keeps
going past a failing oracle), then runs `cargo test` against the regenerated
golden files. A red run means the original changed behaviour or an oracle no
longer builds against it; the golden diff and each oracle's log are in the run's
artefacts. Run it by hand from the Actions tab with another branch or commit
of the original. Locally: `tools/ci/run-oracles.sh /path/to/casparcg-client`.

## Drift watch

The "Oracle nightly" workflow rebuilds every oracle against the latest
casparcg-client main each night and leaves the regenerated golden files in
its work tree. Its last step, `tools/ci/golden-drift-issue.py`, keeps one
open issue labelled `golden-drift` in step with that tree:

- a golden file changed, or an oracle no longer builds: the issue is opened,
  with the C++ commits since the golden files were made, a table of changed
  files by crate, and each diff (gzipped golden files are shown unpacked);
- the drift changed since the issue was written: its description is
  rewritten and a comment says so;
- the same drift as last night: nothing is posted;
- everything matches again: the issue is closed.

`ORIGINAL_COMMIT` and `QT_VERSION` files are provenance and never count as
drift on their own. To close the issue, port the C++ change, run the owning
`oracle/<name>/build.sh` and commit the regenerated golden files with it.
The issue quotes the original's output (golden-file diffs from
inkvolcano/casparcg-client). That is fine while both repositories are
private; if this one is made public, the issue body should drop the diffs.

To see the report locally after running the oracles:

```
tools/ci/golden-drift-issue.py --client /tmp/casparcg-client --dry-run
```

## Qt 6.5.3 run

The golden files are made with Ubuntu's Qt 6.4.2; the released C++ client is
built with Qt 6.5.3. `.github/workflows/oracle-qt.yml` ("Oracle Qt 6.5.3")
runs every oracle twice each night against the commit the golden files record
(`ORIGINAL_COMMIT`), once on distro Qt 6.4.2 and once on Qt 6.5.3 from
aqtinstall, and compares the regenerated files
(`tools/ci/qt-version-compare.py`). A red run lists each golden file that comes
out differently under the two versions, with its diff: there the shipped client
and the port (which matches 6.4.2) may disagree, so port the 6.5.3 behaviour or
record why not in the crate's `DIFFERENCES.md`. It also fails when an oracle
builds or runs on one version only. `QT_VERSION` files are expected to differ.
Run it by hand from the Actions tab to try another Qt version or commit.

`tools/ci/setup-aqt-qt.sh <Qt>/6.5.3/gcc_64` points the oracle scripts at such a
Qt (pkg-config, link and load paths, and the Debian fallback paths they use) and
refuses when a distro Qt 6 is installed (it links `/usr/lib/qt6` and
`/usr/include/x86_64-linux-gnu/qt6` to it, so use a container or CI machine); `tools/ci/check-qt-linkage.sh` then
checks that every oracle program loaded that Qt. Locally:
`eval "$(tools/ci/setup-aqt-qt.sh ~/Qt/6.5.3/gcc_64)"` before
`tools/ci/run-oracles.sh`.
