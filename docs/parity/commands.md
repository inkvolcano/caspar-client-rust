# Every command in every state: C++ vs Rust (item 387)

`menu-hotkey-sweep` (item 200) proved that every main-menu command and hotkey
has a handler. This pass runs each of them, in each state the window can be
in, in both whole applications, and compares what happened: what was sent to
the server, what changed in the rundowns and the settings database, the
status bar, dialogs and windows that opened, the selection, the keyboard
focus and the window title.

**Result: in all 456 cells (76 commands x 6 states) the Rust window does what
the C++ client does, focus included,** apart from two focus cases kept on
purpose (below). The pass found and fixed ten differences in the Rust window.

## How it is checked

| | |
|---|---|
| Commands | `oracle/command_states/commands.txt`: every entry of the File, Edit, View, Library, Rundown, Playout, Other and Help menus (submenus included), and the hotkeys with no menu entry (Ctrl+1..9 colours, Ctrl+P, Ctrl+Shift+N, Ctrl+] / Ctrl+[ tab cycling, Ctrl+F search, Ctrl+F Esc, panic Esc Esc) |
| States | nothing selected, one row, three rows (Shift+click), a row on air (F2 on a fake server), rundown locked, no servers; the smoke rundown open (`crates/caspar-e2e/tests/fixtures/smoke.xml`) |
| Recorded | greyed-out entry, tick, message boxes and dialogs (title and text), windows, status bar messages, AMCP, tabs, each tab's rundown XML, used and compact rows, selection, database rows, focus, title, full screen, quit. Format: `oracle/command_states/transcript.py` |
| C++ | `oracle/command_states/build.sh <casparcg-client>`: the client's `shell` target linked with `harness.cpp`, one fresh start a cell under Xvfb; writes `crates/caspar-client/tests/fixtures/command_states.transcript` |
| Rust | `crates/caspar-client/tests/e2e/command_states.rs` (6 `#[ignore]` tests, one a state): the real window under egui_kittest, menus clicked through their AccessKit nodes, file dialogs cancelled, compared against the transcript less `fixtures/command_states.differences` |
| Table | `oracle/command_states/report.py GOLDEN RUST` |

## Fixed in the Rust window

| What | C++ | Rust before | Where |
|---|---|---|---|
| Shift+click | selects from the anchor (the last plain click) and makes the clicked row current | extended from the current row and left it current, so Mark As Used, Play and Next acted on the first row of a Shift selection | `caspar-ui` `rundown_vm::select` (`select_anchor`) |
| A click under the last row | clears the selection, the current row stays (`QAbstractItemView::mousePressEvent` on no index) | did nothing | `RundownAction::ClearSelection` (caspar-panel-rundown, caspar-ui) |
| View > Compact View | the tick follows the last `CompactViewEvent` | read the first tab's look, so an empty first tab (the startup New Rundown) untick it again at once | `host::commands::sync_checks` |
| File > Save as Preset... | enabled again by a click on a row | stayed greyed out after a click on the row that was already current (when opening the rundown had greyed it) | `app::follow_menus` hashes the click count; `SelectionFollower` fires on every new selection |
| Esc in What's New, About, View Help | closes it (modal `QDialog`) | did nothing unless a control in it had focus | `host::help` |
| About's title | `About` (AboutDialog.ui) | `About CasparCG Client` | `host::help` |
| Other > Export Run Sheet... | the Save dialog the window owns | a blocking native dialog that the window's file-dialog seam (and the tests) could not see | `host::sheets::run` takes the window's `FileDialogs` |
| Focus after New Rundown, Ctrl+] and Ctrl+[ | the new tab's rows have the keys | nothing had them | `app::file_command`, `CoreRundownVm::cycle_tab` call `focus_active_tree` |
| Focus when a window opens (Find and Replace, Rundown Versions, Check Before Going Live, Presenter View, Client Log) | the window is active, its first control has the keys | the rundown under it kept them | `focus_return::FocusReturn::focus_new_window` |
| Ticked menu entries | `QAction` checkable, read as a check menu item by screen readers | a plain button for AccessKit | `app.rs` menu entries report `MenuItemCheckBox` with their tick |

## Kept

| What | Why |
|---|---|
| View > Split Horizontal / Vertical: C++ moves the focus to a Server Status button | C++ known issue 106 (Qt hides the focused tree while its page moves into the splitter); the Rust rundown keeps the keys |
| View > Simple Mode: C++ focuses the `SimpleModeWidget`, Rust focuses nothing | the Rust grid reads the arrow keys while nothing has the focus or the pointer is over it, so the keys act the same |
| Window title build number | Rust builds continue from 322 (`caspar-release-versioning`); both transcripts write `build N`. ` - RUST` at the end of the Rust title is approved |

Focus return after menus and dialogs (PR #343) is checked in every cell.

## The table

`=` the same, `= f` the same but for the focus (the two kept cases), `off` greyed out in both.
The second column says what the C++ client did with one row selected.

| Command | C++ (one row selected) | nothing selected | one row | three rows | on air | locked | no servers |
|---|---|---|---|---|---|---|---|
| File > New Rundown | tabs change, rundown changes, selection moves, title changes | = | = | = | = | = | = |
| File > Open Rundown... | opens Open Rundown | = | = | = | = | = | = |
| File > Open Rundown from repository... | opens Open Rundown from repository | = | = | = | = | = | = |
| File > Open Recent Rundown > Clear Menu | settings change | = | = | = | = | = | = |
| File > Import Preset... | opens Import Preset | = | = | = | = | = | = |
| File > Export Preset... | greyed out | off | off | off | off | off | off |
| File > Save as Preset... | opens Save Preset | off | = | = | = | = | = |
| File > Save | status message | = | = | = | = | = | = |
| File > Save As... | opens Save Rundown | = | = | = | = | = | = |
| File > Rundown Versions... | opens Rundown Versions - Show.xml | = | = | = | = | = | = |
| File > Export Run Sheet... | opens Export Run Sheet | = | = | = | = | = | = |
| File > Export As-Run Log... | opens Export As-Run Log | = | = | = | = | = | = |
| File > Quit | opens Quit Application | = | = | = | = | = | = |
| Edit > Undo* | rundown changes, selection moves | = | = | = | = | = | = |
| Edit > Redo* | greyed out | off | off | off | off | off | off |
| Edit > Find and Replace... | opens Find and Replace | = | = | = | = | = | = |
| Edit > Settings... | opens Settings | = | = | = | = | = | = |
| View > Compact View | tick no -> yes, compact rows | = | = | = | = | = | = |
| View > Simple Mode | tick no -> yes, settings change | = f | = f | = f | = f | = f | = f |
| View > Split Horizontal | tabs change, rundown changes, selection moves, title changes | = f | = f | = f | = f | = f | = f |
| View > Split Vertical | tabs change, rundown changes, selection moves, title changes | = f | = f | = f | = f | = f | = f |
| View > Toggle Fullscreen | full screen yes | = | = | = | = | = | = |
| Library > Refresh Library | status message | = | = | = | = | = | = |
| Rundown > Mark Item > As Used | rows marked | = | = | = | = | = | = |
| Rundown > Mark Item > As Unused | nothing | = | = | = | = | = | = |
| Rundown > Mark Item > All as Used | rows marked | = | = | = | = | = | = |
| Rundown > Mark Item > All as Unused | nothing | = | = | = | = | = | = |
| Rundown > Copy Item Properties | nothing | = | = | = | = | = | = |
| Rundown > Paste Item Properties | nothing | = | = | = | = | = | = |
| Rundown > Go to Top | selection moves | = | = | = | = | = | = |
| Rundown > Go to Bottom | selection moves | = | = | = | = | = | = |
| Rundown > Allow Remote Triggering | tick yes -> no, rundown changes | = | = | = | = | = | = |
| Rundown > Lock Rundown | tick no -> yes, tabs change | = | = | = | = | = | = |
| Rundown > Arm Time Triggers | tick no -> yes, status message | = | = | = | = | = | = |
| Rundown > Check Before Going Live... | opens Check Before Going Live | = | = | = | = | = | = |
| Rundown > Presenter View On A Channel... | opens Presenter View On A Channel | = | = | = | = | = | = |
| Rundown > Insert Repository Changes | greyed out | off | off | off | off | off | off |
| Rundown > Reload Rundown | status message, selection moves | = | = | = | = | = | = |
| Rundown > Close Rundown | opens Close Rundown | = | = | = | = | = | = |
| Playout > Stop | AMCP | = | = | = | = | = | = |
| Playout > Play | AMCP | = | = | = | = | = | = |
| Playout > Load | AMCP | = | = | = | = | = | = |
| Playout > Pause / Resume | nothing | = | = | = | = | = | = |
| Playout > Next | nothing | = | = | = | = | = | = |
| Playout > Update | nothing | = | = | = | = | = | = |
| Playout > Invoke | nothing | = | = | = | = | = | = |
| Playout > Preview | nothing | = | = | = | = | = | = |
| Playout > Clear | AMCP | = | = | = | = | = | = |
| Playout > Clear Video Layer | AMCP | = | = | = | = | = | = |
| Playout > Clear Channel | AMCP | = | = | = | = | = | = |
| Playout > Play Now | AMCP | = | = | = | = | = | = |
| Other > Disable Commands | tick no -> yes | = | = | = | = | = | = |
| Other > Disconnect Stream | nothing | = | = | = | = | = | = |
| Other > Sheet Cache Bypass | greyed out | off | off | off | off | off | off |
| Help > View Help | greyed out | off | off | off | off | off | off |
| Help > What's New... | opens What's New | = | = | = | = | = | = |
| Help > Check for Updates... | opens Check for Updates | = | = | = | = | = | = |
| Help > Show Log... | opens Client Log | = | = | = | = | = | = |
| Help > Bug Report > Collect a Bug Report... | greyed out | off | off | off | off | off | off |
| Help > About CasparCG Client... | opens About | = | = | = | = | = | = |
| key Ctrl+1 | rundown changes | = | = | = | = | = | = |
| key Ctrl+2 | rundown changes | = | = | = | = | = | = |
| key Ctrl+3 | rundown changes | = | = | = | = | = | = |
| key Ctrl+4 | rundown changes | = | = | = | = | = | = |
| key Ctrl+5 | rundown changes | = | = | = | = | = | = |
| key Ctrl+6 | rundown changes | = | = | = | = | = | = |
| key Ctrl+7 | rundown changes | = | = | = | = | = | = |
| key Ctrl+8 | rundown changes | = | = | = | = | = | = |
| key Ctrl+9 | rundown changes | = | = | = | = | = | = |
| key Ctrl+P | status message | = | = | = | = | = | = |
| key Ctrl+Shift+N | status message | = | = | = | = | = | = |
| key Ctrl+] | tabs change, selection moves, title changes | = | = | = | = | = | = |
| key Ctrl+[ | tabs change, selection moves, title changes | = | = | = | = | = | = |
| key Ctrl+F | nothing | = | = | = | = | = | = |
| key Ctrl+F Esc | nothing | = | = | = | = | = | = |
| key Esc Esc | nothing | = | = | = | = | = | = |

Cells: 401 `=`, 18 `= f`, 37 `off`
