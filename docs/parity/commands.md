# Every command in every state: C++ vs Rust (item 387)

`menu-hotkey-sweep` (item 200) proved that every main-menu command and hotkey
has a handler. This pass runs each of them, in each state the window can be
in, in both whole applications, and compares what happened: what was sent to
the server, what changed in the rundowns and the settings database, the
status bar, dialogs and windows that opened, the selection, the keyboard
focus and the window title.

**Result: in all 456 cells (76 commands x 6 states) the Rust window does what
the C++ client does, except where the keyboard focus ends up after a menu
command or a dialog,** which is the open focus-return work of PR #343.
The pass found and fixed eight differences in the Rust window (below).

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
| Ticked menu entries | `QAction` checkable, read as a check menu item by screen readers | a plain button for AccessKit | `app.rs` menu entries report `MenuItemCheckBox` with their tick |

## Kept

| What | Why |
|---|---|
| Focus after a menu command or a dialog: C++ back on the rundown (or on the window that opened), Rust on nothing | Qt returns focus to the widget that had it when a menu or modal box closes. This is PR #343's work (platform habits, items 280-283); the matrix allows `focus:` lines in every cell until it lands (`* \| * \| focus` in the differences file); keys that do not open a menu (Ctrl+F, Esc, Ctrl+1..9) already match |
| Window title build number | Rust builds continue from 322 (`caspar-release-versioning`); both transcripts write `build N`. ` - RUST` at the end of the Rust title is approved |

## The table

`=` the same, `= f` the same but for the focus, `off` greyed out in both.
The second column says what the C++ client did with one row selected.

| Command | C++ (one row selected) | nothing selected | one row | three rows | on air | locked | no servers |
|---|---|---|---|---|---|---|---|
| File > New Rundown | tabs change, rundown changes, selection moves, title changes | = f | = f | = f | = f | = f | = f |
| File > Open Rundown... | opens Open Rundown | = | = | = | = | = | = |
| File > Open Rundown from repository... | opens Open Rundown from repository | = f | = f | = f | = f | = f | = f |
| File > Open Recent Rundown > Clear Menu | settings change | = f | = f | = f | = f | = f | = f |
| File > Import Preset... | opens Import Preset | = f | = f | = f | = f | = f | = f |
| File > Export Preset... | greyed out | off | off | off | off | off | off |
| File > Save as Preset... | opens Save Preset | off | = f | = f | = f | = f | = f |
| File > Save | status message | = f | = f | = f | = f | = f | = f |
| File > Save As... | opens Save Rundown | = f | = f | = f | = f | = f | = f |
| File > Rundown Versions... | opens Rundown Versions - Show.xml | = f | = f | = f | = f | = f | = f |
| File > Export Run Sheet... | opens Export Run Sheet | = f | = f | = f | = f | = f | = f |
| File > Export As-Run Log... | opens Export As-Run Log | = f | = f | = f | = f | = f | = f |
| File > Quit | opens Quit Application | = f | = f | = f | = f | = f | = f |
| Edit > Undo* | rundown changes, selection moves | = f | = f | = f | = f | = f | = f |
| Edit > Redo* | greyed out | off | off | off | off | off | off |
| Edit > Find and Replace... | opens Find and Replace | = f | = f | = f | = f | = f | = f |
| Edit > Settings... | opens Settings | = f | = f | = f | = f | = f | = f |
| View > Compact View | tick no -> yes, compact rows | = f | = f | = f | = f | = f | = f |
| View > Simple Mode | tick no -> yes, settings change | = f | = f | = f | = f | = f | = f |
| View > Split Horizontal | tabs change, rundown changes, selection moves, title changes | = f | = f | = f | = f | = f | = f |
| View > Split Vertical | tabs change, rundown changes, selection moves, title changes | = f | = f | = f | = f | = f | = f |
| View > Toggle Fullscreen | full screen yes | = f | = f | = f | = f | = f | = f |
| Library > Refresh Library | status message | = f | = f | = f | = f | = f | = f |
| Rundown > Mark Item > As Used | rows marked | = f | = f | = f | = f | = f | = f |
| Rundown > Mark Item > As Unused | nothing | = f | = f | = f | = f | = f | = f |
| Rundown > Mark Item > All as Used | rows marked | = f | = f | = f | = f | = f | = f |
| Rundown > Mark Item > All as Unused | nothing | = f | = f | = f | = f | = f | = f |
| Rundown > Copy Item Properties | nothing | = f | = f | = f | = f | = f | = f |
| Rundown > Paste Item Properties | nothing | = f | = f | = f | = f | = f | = f |
| Rundown > Go to Top | selection moves | = f | = f | = f | = f | = f | = f |
| Rundown > Go to Bottom | selection moves | = f | = f | = f | = f | = f | = f |
| Rundown > Allow Remote Triggering | tick yes -> no, rundown changes | = f | = f | = f | = f | = f | = f |
| Rundown > Lock Rundown | tick no -> yes, tabs change | = f | = f | = f | = f | = f | = f |
| Rundown > Arm Time Triggers | tick no -> yes, status message | = f | = f | = f | = f | = f | = f |
| Rundown > Check Before Going Live... | opens Check Before Going Live | = f | = f | = f | = f | = f | = f |
| Rundown > Presenter View On A Channel... | opens Presenter View On A Channel | = f | = f | = f | = f | = f | = f |
| Rundown > Insert Repository Changes | greyed out | off | off | off | off | off | off |
| Rundown > Reload Rundown | status message, selection moves | = f | = f | = f | = f | = f | = f |
| Rundown > Close Rundown | opens Close Rundown | = f | = f | = f | = f | = f | = f |
| Playout > Stop | AMCP | = f | = f | = f | = f | = f | = f |
| Playout > Play | AMCP | = f | = f | = f | = f | = f | = f |
| Playout > Load | AMCP | = f | = f | = f | = f | = f | = f |
| Playout > Pause / Resume | nothing | = f | = f | = f | = f | = f | = f |
| Playout > Next | nothing | = f | = f | = f | = f | = f | = f |
| Playout > Update | nothing | = f | = f | = f | = f | = f | = f |
| Playout > Invoke | nothing | = f | = f | = f | = f | = f | = f |
| Playout > Preview | nothing | = f | = f | = f | = f | = f | = f |
| Playout > Clear | AMCP | = f | = f | = f | = f | = f | = f |
| Playout > Clear Video Layer | AMCP | = f | = f | = f | = f | = f | = f |
| Playout > Clear Channel | AMCP | = f | = f | = f | = f | = f | = f |
| Playout > Play Now | AMCP | = f | = f | = f | = f | = f | = f |
| Other > Disable Commands | tick no -> yes | = f | = f | = f | = f | = f | = f |
| Other > Disconnect Stream | nothing | = f | = f | = f | = f | = f | = f |
| Other > Sheet Cache Bypass | greyed out | off | off | off | off | off | off |
| Help > View Help | greyed out | off | off | off | off | off | off |
| Help > What's New... | opens What's New | = f | = f | = f | = f | = f | = f |
| Help > Check for Updates... | opens Check for Updates | = f | = f | = f | = f | = f | = f |
| Help > Show Log... | opens Client Log | = f | = f | = f | = f | = f | = f |
| Help > Bug Report > Collect a Bug Report... | greyed out | off | off | off | off | off | off |
| Help > About CasparCG Client... | opens About | = f | = f | = f | = f | = f | = f |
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
| key Ctrl+] | tabs change, selection moves, title changes | = f | = f | = f | = f | = f | = f |
| key Ctrl+[ | tabs change, selection moves, title changes | = f | = f | = f | = f | = f | = f |
| key Ctrl+F | nothing | = | = | = | = | = | = |
| key Ctrl+F Esc | nothing | = | = | = | = | = | = |
| key Esc Esc | nothing | = | = | = | = | = | = |

Cells: 90 `=`, 329 `= f`, 37 `off`
