# Accessibility

How the Rust client works with screen readers and the keyboard (work item
120), what has been checked, and what is still to check by hand.

## What is in place

- **AccessKit is on.** `caspar-ui` builds eframe with the `accesskit` feature,
  so the window publishes its widgets to UI Automation (Windows, Narrator),
  NSAccessibility (macOS, VoiceOver) and AT-SPI (Linux, Orca). The tree is
  built only once an assistive technology asks for it, so it costs nothing
  when no screen reader runs.
- **Every control has a name.** `caspar_common::accessible::audit` lists the
  buttons, toggles, fields, lists, sliders and focusable widgets in one frame
  that a screen reader would announce without a name, or by a glyph alone
  ("⏵", "×"). Two tests fail on any:
  - `caspar_ui::a11y::tests::every_panel_names_its_controls`: every panel the
    layout can place, the rundown and Simple Mode.
  - `caspar_panel_settings::settings_dialog::tests::every_settings_page_names_its_controls`:
    every page of Settings.
- **Where the names come from** (`caspar_common::accessible`):
  - visible text, as before;
  - the tooltip, which egui 0.38 already uses as the description and, for a
    widget with no name, as its name. `Accessible::tip` does the same and also
    replaces a glyph name, which egui keeps;
  - the label left of a field on the same row (`name_from_neighbours`, called
    by the window once per frame), as `QFormLayout` and `QLabel::setBuddy`
    name a field in Qt. Only a label with nothing operable between it and the
    field counts;
  - an explicit name (`Accessible::named`, egui's `accessible_name`) where
    nothing on screen names the control. The C++ client set no
    `accessibleName` anywhere and the .ui files have none, so these names are
    new: the corner ≡ menus are "Menu", the find buttons "Find previous" and
    "Find next", the tab close button "Close Tab" (QTabBar's own name), the
    lock buttons "Studio A channel 1: unlocked", the hotkey buttons "Play
    Primary Hotkey: F2", the GPI action lists "GPI Input 1 Action", the
    Simple Mode keys their item's label ("Empty slot 3" when free).
- **The rundown reads as a tree.** Each row is a tree item named by its label,
  type, server, channel, layer and states (on air, disabled, used, autoplay,
  loop), and reports whether it is selected. The Library's trees are named
  after their page.
- **Panels without a mouse.**
  - **Tab** walks every control in the window in drawing order, which follows
    each panel's layout (the .ui tab order where the form sets one; see the
    table below).
  - **Ctrl+F6 / Ctrl+Shift+F6** move focus to the next or previous panel in
    layout order, bring its dock tab to the front if another tab covers it,
    and draw a ring round it. A screen reader reads the panel's name (each
    panel is a named region), and the next Tab lands on the panel's first
    control. F6 alone is the Update hotkey, so the panel key takes Ctrl, as
    Ctrl+F6 moves between document windows on Windows. A hotkey bound to
    Ctrl+F6 in Settings wins over it.
  - **The rundown is one Tab stop**, as its QTreeWidget was: Tab passes it in
    one press, and the arrow keys move the selection while it has focus. Before
    this, every row was a Tab stop and the tree itself could not be reached
    with Tab. The Go to top/bottom buttons are not Tab stops (`Qt::NoFocus` in
    the original; Ctrl+Home and Ctrl+End do the same).
  - The Library's sort list is skipped by Tab (`Qt::NoFocus`), as before.
  - **The Layout and Simple Mode editors in Settings** (the drag lists) are
    Tab stops entry by entry, and the arrow keys move focus between them.
    On a focused column, **Alt+Left / Alt+Right** move it one place along
    the column order. On a focused panel, **Alt+Up / Alt+Down** move it
    within its list and **Alt+Left / Alt+Right** move it to the list beside
    it, keeping its row (or going to the end of a shorter list); the last
    list is Hidden. Focus stays on the entry it moved. Each entry reads its
    name, its place ("2 of 8") and, as its description, the list it is in
    and the keys. A hint line shows under the editor while an entry has
    focus. The original's `QListWidget` drag lists had no keyboard move.
  - **Splitters** (the handles between panel columns and the
    `PanelResizeHandle` under a resizable panel, `dock::Handle`) are
    AccessKit splitters with their orientation; as in the original, they
    are dragged with the mouse. `a11y::name_splitters` names each after the
    panels either side, "Between Library and Rundown", from the panels'
    region markers.
  - **Trigger bank indicators B1-B9** are not Tab stops, as in the original
    (they were `QLabel`s): they show which banks hold an item and do
    nothing when clicked. They read as text, "Bank 1: assigned" or "Bank 1:
    empty", and each bank row reads "Bank 3", its label and "Channel and
    layer 1-10". Banks are assigned from the keyboard with the bank hotkeys,
    Ctrl+1 to Ctrl+9 by default (Settings > Hotkeys, `HotkeyBank1`..`9`).
  - **The menu bar by keyboard** (Windows and Linux; macOS has the system's
    menu bar). Alt pressed and let go on its own lights File, as
    `QMenuBar` does: Left and Right walk the titles, Down, Up, Return or
    Space open the menu with its first entry current, Right opens a
    submenu or the next menu, Left goes back, Return runs the entry, Esc
    closes the menu and Esc or Alt again leaves the bar, giving the focus
    back where it was. While the bar has the keyboard the window shortcuts
    stop (`caspar_ui::menu_keys`, test `alt_opens_the_menu_bar_without_a_mouse`).
  - **The Menu key** on a focused Library tree opens the current row's
    context menu under it (Add item, Add image, Delete...), as Qt's
    `contextMenuEvent` from the keyboard does. Home and End go to the first
    and last row. After Add item the focus goes to the rundown, as
    `treeWidgetRundown->setFocus()` does in the original.
  - **Inspector lists** (Server, Transition, Tween...) take Up, Down, Home and
    End while closed, picking the item without opening the list, as a
    closed `QComboBox` does.
  - **Message boxes** answer a button's underlined letter alone, as
    `QMessageBox` does: the Quit box (Yes, No, Cancel) has no default
    button in either client, so Y, N or Esc answer it.
  - The Shotbox is not reachable by keyboard, as in the original (its
    buttons are `Qt::NoFocus`; items reach it by drag and drop).
  - Picture-only widgets that are not Tab stops in Qt are not here either: the
    Preview picture, the audio meters and the loudness readout. They read as an
    image and meters.

## Tab order per panel

What Tab reaches in each panel over a running client (an in-memory database,
a fake CasparCG server that answers and one that is down, the Library it lists
and a rundown with a row of every item type), as a screen reader names it. Regenerate with
`cargo test -p caspar-ui --lib a11y::tests::print_tab_orders -- --ignored --nocapture`.

| Panel | Tab order |
|---|---|
| AudioLevels | Tab "Server CH1" → Tab "Server CH2" → Tab "Studio B CH1" → Tab "Studio B CH2" → Button "Menu" |
| Preview | Tab "Preview" → Button "Menu" |
| Library | Tree "Tools" → TextInput "Filter the Library" → ComboBox "Device filter" → SpinButton "Default channel" → SpinButton "Default video layer" → Button "Menu" |
| Duration | (no Tab stops) |
| ServerStatus | Button "Menu" → Button "Server: Start, stop or restart this server and its scanner" → Button "Disconnect Server" → Button "Studio B: Start, stop or restart this server and its scanner" → Button "Connect Studio B" → Button "Server channel 1: unlocked" → Button "Server channel 1: timed lock" → Button "Server channel 2: unlocked" → Button "Server channel 2: timed lock" → Button "Studio B channel 1: unlocked" → Button "Studio B channel 1: timed lock" → Button "Studio B channel 2: unlocked" → Button "Studio B channel 2: timed lock" → Button "All servers channel 1: unlocked" → Button "All servers channel 2: unlocked" → Button "PVW" → Button "STEP" |
| Activity | Button "Menu" |
| TriggerBanks | Button "Menu" |
| Live | Tab "Live" → Button "Menu" |
| NDI | Tab "NDI" → Button "Menu" → Link "ndi.video/for-developers/ndi-sdk/" |
| Performance | Button "Menu" |
| HttpLog | Button "Menu" |
| Sheets | Button "Menu" → ComboBox "Project (folder with project.js in a device template path)" → ComboBox "Sheet tab" → Button "Refresh sheet data" → ComboBox "Auto-refresh interval" |
| Shotbox | Button "Menu" |
| SimpleInspector | Button "Menu" → TextInput "Blendmode" → SpinButton "Channel" → SpinButton "Video layer" → Button "Update" |
| Inspector | Button "Menu" → Button "Simple Mode" → Button "Metadata" → TextInput "Blendmode" → Button "Choose..." → Button "From Preview" → MultilineTextInput "" → TextInput "A time of day this item plays at, every day - only while Rundown > Arm Time Triggers is on." → Button "Output" → ComboBox "Server" → SpinButton "1" → SpinButton "10" → SpinButton "0" → Button "ms" → SpinButton "0" → Button "ms" → CheckBox "Allow GPI" → CheckBox "Allow Remote Triggering" → Button "Blend Mode" → ComboBox "Normal" |
| StatusBar | Button "Expand" |
| Clock | Button "Menu" |
| Rundown | TextInput "Find in all rundowns" → Button "Find previous" → Button "Find next" → Button "New Rundown, remote triggering on" → Button "Close Tab" → Button "Menu" → Tree "Rundown" → TextInput "Hard out" |
| SimpleMode | Button "Empty slot 1" → Button "Empty slot 2" → Button "Empty slot 3" → Button "Empty slot 4" → Button "Empty slot 5" → Button "Empty slot 6" → Button "Empty slot 7" → Button "Empty slot 8" → Button "Empty slot 9" → Button "Empty slot 10" → Button "Empty slot 11" → Button "Empty slot 12" → SpinButton "Columns" → SpinButton "Rows" |

Compared with the .ui tab orders in `docs/ui-layout/`:

- **Library** (explicit order `treeWidgetTool`, `lineEditFilter`, then the
  other trees): the open page's tree, then the filter. Only the open page's
  tree is drawn, so the other trees are reached by switching page.
- **Sheets** (`comboBoxProject`, `comboBoxTab`): matches, followed by Refresh
  and the poll interval, which the .ui lists after them in document order.
- **Rundown** (`tabWidgetRundown`): the search bar the C++ adds above it in
  code comes first, then the tab bar and the tree, then Hard out below it.
- The corner ≡ menu comes first or last depending on where the panel draws
  it; Qt puts a tab widget's corner widget after the tabs. This is the one
  ordering difference left and is harmless for a screen reader (the button is
  named).
- Duration has no Tab stops, as in the original. A text field reads its
  label's text when it has one beside it ("Label:" for the Inspector's label
  field) and its content after that.

## Checked

- **Linux, AT-SPI (Orca's view).** `tools/a11y/atspi-tree.sh` starts the
  example shell under Xvfb with the AT-SPI bus and prints the tree Orca reads.
  Run on 2026-12-10: the menu bar, dock tabs, every panel region and control
  are there with their names and roles (push button, entry, combo box, spin
  button, tree, tree item, page tab), and no focusable widget is nameless
  apart from the dock splitters (below).
- **Linux, AT-SPI, again for item 218** (2026-12-10): the dock splitters
  read "Between Audio Levels and Library", "Between Clock and Server Status"
  and so on, and the bank indicators "Bank 1: empty" .. "Bank 9: empty".
- **Automated**: the two audit tests above, the rundown keyboard test
  (`the_rundown_is_one_tab_stop_driven_by_the_arrows`) and the panel key test
  (`ctrl_f6_cycles_the_panels`), the splitter names
  (`dock_splitters_are_named_after_the_panels_beside_them`), the bank
  indicators (`trigger_bank_indicators_read_as_status`) and the layout
  editor keys (`caspar_panel_settings::layout_editor::tests::the_editor_moves_the_focused_entry_from_the_keyboard`,
  `tab_reaches_the_editor_entries`, `alt_arrows_move_panels_within_and_between_lists`).

- **Linux, Orca itself (item 357).** `tools/a11y/orca/run.sh [C++ binary]`
  starts Orca 46 under Xvfb with its debug log, plays the scenes below with
  real keys and keeps every phrase Orca speaks, next to the Qt client's on
  the same data. The `orca` step of the `linux-desktop` workflow runs the
  Rust half and fails on a control read as a bare role ("frame", "menu",
  "push button") or a scene where nothing is read. Result in
  [Orca read-out](#orca-read-out-linux) below.

## Orca read-out (Linux)

What Orca says, scene by scene (2026-12-10, Orca 46.1, Qt 6.4.2, the smoke
rundown). The C++ client sets no accessible names, so Qt reads many controls
by role alone ("layered pane", "tree", "1 spin button").

| Scene | Rust | Qt (C++ client) |
|---|---|---|
| Where Am I (Orca+KP_Enter) | the window title | the window title |
| File menu (click File, Down x3) | "File menu", "New Rundown", "Open Rundown...", "Open Rundown from repository..." | "File", "New Rundown", "Open Rundown...", "Open Rundown from repository..." |
| Rundown, Home then Down x3 | each row: "Opener, movie, Server, channel 1, layer 10", "Card, still, Server, channel 1, layer 20", ... | "layered pane", "tree" (rows are item widgets: nothing per row) |
| Inspector, Tab x8 from Label | "Label entry Red", "Choose... push button" and its tooltip, "Notes entry", ..., "Channel 1 spin button" | "text", "Audio Levels page tab list", "≡ push button", "layered pane", "1 spin button", "10 spin button" |
| Settings (Ctrl+,), Tab x8 | "Settings dialog" and its note, "Search settings entry", "General toggle button pressed", "Rundown toggle button not pressed", ... | "Settings dialog" and its note, "tree", "Remove CasparCG Server push button", ..., "layered pane" |
| Status bar (Orca+KP_Enter twice) | the window title (no status bar role) | the window title (no status bar role) |

Where the two differ, the port reads more: Qt reads the Inspector and the
rundown by role alone because the C++ client names nothing. The full log of
a run is `report.md` and `<kind>-orca.debug` in the output folder.

Fixed in this pass (each was wrong before):

- **The window had no name.** Orca said "frame" for the main window and Where
  Am I read nothing; the window's root node now carries the window title
  (`a11y::name_window`), as Qt's top-level window does.
- **The rundown rows were silent.** The tree has the focus and the arrows
  move the current row, but no row ever got focus, so Orca said "Rundown
  tree" and nothing more. The current row is now the tree's active
  descendant, which Orca reads as the arrows move (as a QTreeView reports its
  current index).
- **Menus read as push buttons.** "New Rundown Ctrl+N push button" and two
  bare "menu"s for the bar and the open menu. The bar is a menu bar, the open
  menu is named after its title, titles and entries are menu items named
  without their shortcut (the shortcut is their key binding), and the
  checkable entries are check menu items with their state
  (`a11y::menu_role`, `a11y::name_menu`). Orca now reads the File menu word
  for word as in the C++ client.
- **Settings opened without the focus.** The focus stayed on the main window,
  so Tab walked the menu bar behind the dialog and Orca never read it. The
  Settings window is now a modal dialog named "Settings" that takes the focus
  on its search field, and gets it back if it ends up behind
  (`a11y::modal_dialog`), as `QDialog::exec` does.

Left as they are: Orca's status-bar command finds no status bar in either
client (the C++ `StatusBarWidget` is a plain widget), and the Settings
sections are toggle buttons where Qt has a list.

## Still to check by hand

These need a Windows and a Mac with the real screen readers; the cloud
machines this was written on have neither.

**Windows, Narrator** (Ctrl+Win+Enter to start):

1. Start the client with a database and a server. Narrator should say the
   window title.
2. Tab from the menu bar through the Library: each field is read with its
   name ("Filter the Library, edit", "Default channel, spinner 1").
3. Ctrl+F6 until the rundown: Narrator says "Rundown" (or the rundown's
   file name). Tab once: "Rundown, tree". Down arrow: the next item is read
   with its type, channel and layer, and "selected".
4. Play an item (F2): the row now reads "on air".
5. Server Status: the lock buttons read "Studio A channel 1: unlocked".
6. Open Settings (Ctrl+,): each field is read with the
   label beside it; the Hotkeys page buttons read "Play Primary Hotkey: F2".
7. Scan mode (Caps Lock+Space) over the rundown: the items are listed as a
   tree.
8. Ctrl+F6 to a panel next to a column divider and Tab to the divider:
   Narrator says "Between Library and Rundown, splitter" (or the panels
   either side); Left and Right move it.
9. Settings > Layout: Tab to "Panel 1" in Column Order, Alt+Right: Narrator
   reads it again in its new place. Tab to a panel in a list, Alt+Down,
   Alt+Right: the panel moves and is read with its new position ("3 of 9").
10. Trigger Banks: the indicators read "Bank 1: empty" (or "assigned").

Not run yet: neither a Windows nor a Mac machine with a person at it was
available to item 218 either. The Linux run above covers what AccessKit
publishes; what Narrator and VoiceOver then say is the part left.

**macOS, VoiceOver** (Cmd+F5): the same steps; VO+Right walks the rundown
items, VO+U opens the rotor (form controls, headings).

Write what differs into the list below.

## Known gaps

The dock splitters, the trigger bank indicators and the drag-only layout
editors were listed here until item 218; see *Panels without a mouse* above.

- **egui window title bars** (What's New, the Inspector's pop-out windows)
  are a focusable area that AT-SPI lists as an unnamed "unknown" between the
  close button and the window's content. It moves the window with the mouse
  only; Tab passes it. It comes from egui's `Window`.
- **Live announcements** (an item going on air, a server dropping) are not
  spoken unless focus is on them; Qt did not announce them either.
- Contrast, large fonts and Windows high contrast are covered in [accessibility-contrast.md](accessibility-contrast.md) (item 121).
