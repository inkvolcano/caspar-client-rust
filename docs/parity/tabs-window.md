# Rundown tabs, split panes, presets and the clipboard in the window: C++ vs Rust (item 174)

Re-audit of `RundownWidget` (tabs, split view, the ≡ menu, cross-tab gateways), the clipboard paths of
`RundownTreeBaseWidget` and `RundownTreeWidget::saveAsPreset` / `insertPresetItem` in the C++ client
(inkvolcano/casparcg-client `main` at `073ece65`), checked against the Rust window after the tabs host
(PR #148) merged. `caspar-rundown-tabs` itself was ported line by line in item 50 and its tests cover the
rules; this pass looked at what the **window** does with it: which entry, key, click and drag reaches the
workspace, and what the operator sees. Fixes made in this pass are marked **FIXED**; what is still open
is under [Open gaps](#open-gaps).

## Tabs

| C++ | What it does | Rust | Result |
|---|---|---|---|
| constructor | one tab, "New Rundown", tooltip "New Rundown" | `Workspace::new` | OK |
| `newRundown` | new tab at the end of the **focused** pane, made current; at `MAX_NUMBER_OF_RUNDONWS` New/Open/Open from repository go off | `Workspace::new_rundown`, file host `new_tab` | OK |
| `openRundown`, `openRundownFromUrl` | new tab in the focused pane, tooltip = path, tab text from `activeRundownChanged` | `open_rundown`, `open_from_url_accepted`, file host | OK |
| `activeRundownChanged` | tab text: `QFileInfo::baseName` (up to the **first** dot) or the URL's last part; padlock kept | `active_rundown_changed` (`qtcompat::file_info::base_name`); the panel draws `format::tab_title`, same rules | OK |
| `lockRundown(bool)` | `🔒 ` prefix on the tab text | `LOCK_PREFIX`, `tab_title(locked)` | OK |
| `allowRemoteTriggering` | `RemoteTriggeringSmall.png` icon on the current tab | panel tab bar | **FIXED**: no mark at all; now a ⚡ glyph in front of the title of a tab whose rundown allows remote triggering |
| `tabCloseRequested` | last tab of either pane in split view closes the split; never the last tab of all; otherwise `deleteTabFromPane` (unsaved prompt "You have unsaved changes in your %1 rundown...") | `tabs::close_effect` → `Workspace::tab_close_requested` → `Out::CloseRequested` → file host `close_tab` (`UnsavedPrompt`) | OK |
| `closeRundown` (≡ Close Rundown, Rundown > Close) | with more than one tab: in split view the focused pane's only tab **closes the split**; otherwise the current tab | app.rs `Command::CloseRundown` went straight to the file host | **FIXED**: closed the rundown itself and left an empty pane. Now `CoreRundownVm::close_split_instead` first |
| `setMovable(true)` | drag a tab along its bar | panel tab bar | **FIXED**: tabs could not be dragged at all. A tab now drags (`TabDrag`); letting go on another tab of its bar moves it there (`RundownAction::MoveTab`) |
| tab context menu | Move Left / Move Right (where they apply), separator, Move to Other Pane (split only) | `tabs::tab_menu`, panel | OK |
| `Ctrl+]` / `Ctrl+[` (`Qt::ApplicationShortcut`) | next / previous tab of the focused pane, wrapping, nothing with one tab | shortcut map had them; app.rs answered "waits for the part of the client that does it" | **FIXED**: `CoreRundownVm::cycle_tab` → `Workspace::next_tab`/`previous_tab` |
| `selectTab(index)` | numbered tab selection, counting from 1 | `Workspace::select_tab` | no caller in the C++ client either; nothing to wire |
| `checkForSaveBeforeQuit` | asks per unsaved tab, both panes in order; clears recovery copies | `caspar-rundown-io` quit flow (item 49) | OK |

## Split view

| C++ | What it does | Rust | Result |
|---|---|---|---|
| ≡ Split Horizontal / Split Vertical | opens the split; tab right of the current one moves across (or a new rundown when there is one tab); same orientation again closes, the other turns it | `Workspace::split_horizontal`/`split_vertical` | OK |
| View > Split Horizontal (`Ctrl+\`), Split Vertical (`Ctrl+Shift+\`) | the same slots | menu entries existed; nothing ran them ("waits") | **FIXED**: `host/commands.rs` runs them on the rundown |
| ≡ Close Split | every secondary tab back to the end of the primary pane | `close_split_view` | OK (deliberate difference: the other active tab is deactivated, see caspar-rundown-tabs DIFFERENCES.md) |
| ≡ menu entries shown | Split H/V while not split, Close Split while split | panel `dropdown_menu` | OK |
| `moveTabToOtherPane` | tab to the end of the other pane, made current; an emptied pane closes the split | `move_tab_to_other_pane` | OK |
| tab dragged out of its bar onto the other pane (`application/rundown-tab`) | the other pane (bar or body) takes it, its own pane refuses it; focus follows; an emptied pane closes the split after the drag | `drop_tab_on_other_pane` had no caller | **FIXED**: the drag above, let go anywhere on the other pane → `RundownAction::DropTabOnOtherPane`; over its own pane the cursor shows no-drop |
| mouse press in a pane | `setFocusedPane`: the old pane's tabs go inactive, the new pane's current tab active, menu checks follow, keyboard focus to the tree | `RundownAction::FocusPane`/`SelectTab` → `set_focused_pane`, `Out::FocusTree` | OK |
| Left/Right twice within 400 ms | other pane gets the focus, second key eaten | panel `double_tap` (`keys::double_tap_pane`) | OK (the window's own copy in `shortcuts` stays off: `split_view: false`, so the key is not handled twice) |

## The ≡ menu

Entries, order, separators and wording match `setupMenus` (see also docs/strings.md). What changed:

| Entry | C++ enabled when | Rust before | Result |
|---|---|---|---|
| New Rundown, Open Rundown..., Open Rundown from repository... | fewer than `MAX_NUMBER_OF_RUNDONWS` tabs (`NewRundownMenuEvent` & co.) | always on | **FIXED** (`RundownView::menu`, from `Workspace::menu()`) |
| Save, Save As..., Allow Remote Triggering | not a repository rundown (`RepositoryRundownEvent`) | always on | **FIXED** |
| Insert Repository Changes | a repository rundown | only while changes were pending | **FIXED**: follows the original (the main menu already did) |
| Reload Rundown | `ReloadRundownMenuEvent` | always on | **FIXED** |
| Compact View check | the last `CompactViewEvent` | the current tab's own state | kept: the Rust check is the tab's, which is what the entry toggles |

## Ctrl+F: find in all rundowns

`QKeySequence::Find` (`showSearch`) took the key in the window's shortcut map, which then answered
"ShowSearch: waits for the part of the client that does it"; the rundown's search field never saw it.
**FIXED**: the window focuses `caspar_panel_rundown::panel::search_field_id()`. The search bar is always
shown in the Rust panel (caspar-panel-rundown DIFFERENCES.md) and, as in the original, its Esc
(`hideSearch`, a window shortcut) is live wherever the focus is in the main window; with the panic
double-Esc on, Esc there is ambiguous and does nothing (`ui/panic-double-esc-esc-does-nothing`).

### The search bar, step by step (item 426)

`oracle/rundown_search` cuts `setupSearchBar`, `showSearch`, `hideSearch`, `searchTextChanged`,
`navigateToSearchResult`, `searchNext` and `searchPrev` out of `RundownWidget.cpp` and runs them on Qt
with real `QLineEdit`, `QPushButton`, `QShortcut` and `QTreeWidget`s, driven by keys and clicks
(`crates/caspar-ui/tests/golden/rundown_search.cases`). `keys.rs::rundown_search_bar_matches_the_original`
plays the same steps in the real Rust window and must write the same lines: the field's text, the count
label, the focus, the tab in front, its current and selected rows and the group's state.

What the original does, and the port now does too:

- Matching: label or name contains the text, Qt case folding one character at a time and no accent
  folding (`cafe` finds `Café` only through its name `cafe_loop`; `ẞ` folds to `ß`, which is never
  `ss`). Every keystroke starts again at the first match.
- Next: Return or keypad Enter with any modifiers held, and ▼. Previous: ▲ only. Both wrap. F3,
  Shift+F3, Up, Down and Ctrl+G do nothing to the search.
- The modifiers held when landing on a match select as a click would: Ctrl flips the match's selection,
  Shift replaces the last landing's change (`setCurrentItem` reads `keyboardModifiers`). **FIXED**: the
  port always selected only the match (`rundown-tabs/search-shift-after-other-selection` for the one
  case kept apart).
- A match inside a collapsed group opens the group (`scrollToItem`), in the panel too. **FIXED**
  (deep review batch 11: the panel kept the group drawn closed until something else rebuilt the tab).
- Focus: landing on a match puts the focus back in the field, after Enter, a click on ▲/▼ or Space on a
  focused arrow, and when the match is in the other pane of a split (`setFocusedPane` focuses that
  pane's tree, then `navigateToSearchResult` focuses the field). With nothing found, or with the match's
  tab gone from its pane, a clicked arrow keeps the focus and the label stays on the last match shown.
  Return or Enter on a focused arrow does nothing (not `autoDefault` outside a dialog); Space clicks it.
  **FIXED** (the field lost the focus; batch 11: the split pane, the gone tab, Enter on an arrow).
- Ctrl+F selects all the text, so typing starts a new search. **FIXED** (the text was appended to).
- Ctrl+Return found the next match. **FIXED** (egui ends a one-line edit only on Return or Shift+Return).
- The clear button empties the field and focuses it (`Qt::NoFocus` passes the click focus on to the
  line edit), also for a click whose press and release come in one frame. **FIXED** (a click on it
  dropped the focus, in every field using `caspar_common::line_edit`).
- Nothing found: "0 of 0", the selection stays. Esc anywhere in the main window (panic double-Esc off)
  empties the field, clears the count and focuses the tree of the tab in front. With the panic double-Esc on,
  Esc is ambiguous between the panic and the bar wherever the focus is (field, tree, another widget,
  empty bar): neither fires, the text and focus stay (four `panic on` cases pin this).
- No search colours: a match is shown as the current, selected row.

## Clipboard (copy/paste between tabs and between the two clients)

| C++ | Rust | Result |
|---|---|---|
| `copySelectedItems`: formatted rundown XML (`<items>`, 4-space indent) as **text** on the system clipboard; `s_copiedCommands`, `s_isCutOperation` window-wide | `Workspace::copy_selected_items`, `Rundown::copy_xml` / `rundown_xml::copy_items`, `CopyState` | OK. Text checked byte for byte against the C++ output (`crates/caspar-commands/tests/compat.rs`, "copy" goldens from `oracle/rundown`), and the C++ client reads what Rust copies (`crates/caspar-commands/tests/reverse.rs`, `oracle/reverse` "copy") |
| paste between tabs and panes | clipboard text, so any tab, pane or client | OK |
| Paste Item Properties (and No Data, which keeps template data) | `Workspace::paste_item_properties` | OK (crate tests) |
| `qApp->clipboard()` lives as long as the application | `ShellClipboard` opened an `arboard::Clipboard` per copy and dropped it | **FIXED**, Linux/X11: the copied text was served only while that handle lived. Without a clipboard manager (a bare playout machine) every paste after a Rust copy, in the Rust or the C++ client, found nothing, and **Save as Preset stored an empty preset** (it reads the clipboard back). The handle is now kept; `shell_clipboard_keeps_serving_what_it_copied` fails on the old code under Xvfb |

## Presets

| C++ | Rust | Result |
|---|---|---|
| `saveAsPreset`: copy the selection, `PresetDialog` ("Save Preset", label "Name", only an OK button, OK refused while the name is empty, firebrick border), `insertPreset(name, clipboard text)`, `PresetChangedEvent` | `Workspace::save_as_preset`/`finish_save_as_preset` | **FIXED**: the window drew its own stand-in ("New Preset", "Name:", Cancel button). It now shows the ported `caspar_panel_library::PresetDialog` |
| `insertPresetItem`: `pasteXml` straight (clipboard untouched), then `selectItemBelow` | `Workspace::insert_preset_item` | OK |
| File > Import Preset... / Export Preset... / Save as Preset... | PR #183 (`host/presets.rs`) | open in #183; on main these still answer "waits" |
| preset text on disk and in the DB | `rundown_file::{import_preset, export_preset}`, oracle `presets/*.xml` | OK (byte goldens) |

## Cross-tab gateways

| C++ | Rust | Result |
|---|---|---|
| `handleCrossTabGateway`, `...Relay`, `...FocusGateway` (deferred one event) | `caspar-rundown-tabs/src/gateways.rs` (`pump`, deferred focus jumps, 64-round cut) | OK in the crate; the on-air side across tabs is `caspar_onair::TabsPlayout` (PR #155) and the window wiring is PR #197 (open) |
| gateway entrance / exit-label providers scan **every tab of both panes** | `Workspace::gateway_entrances`/`gateway_exit_labels` | **FIXED**: the Inspector asked only the active tab's rundown, so an exit in another tab could not be picked. It now asks the workspace |

## Deliberate differences (kept)

- **A dragged tab moves when it is let go**, not live along the bar as `QTabBar` slides it; there is no
  floating picture of the tab (the cursor shows grab/no-drop).
- **Remote triggering mark** is a ⚡ glyph, like the panel's other icons (caspar-panel-rundown DIFFERENCES.md).
  The original set the icon only on the tab that was current when the event fired and never cleared it
  from a tab that stopped being current; the glyph follows each tab's own switch.
- **Tab tooltip** is always the rundown's current path. The original set it when a tab opened a file and
  never after Save As, and a tab made by New Rundown had none.

## Open gaps

- File > Import/Export/Save as Preset: land PR #183.
- Gateways and linked clones played across tabs in the window: land PR #197.
- Window-level key tests: there is no harness that drives `CasparApp` with key events, so Ctrl+] / Ctrl+[,
  Ctrl+F and View > Split are tested at the view-model and command level, not through the keyboard map.
