# caspar-panel-settings: deliberate differences

Where the port does not do exactly what `SettingsDialog`, `DeviceDialog`,
`ImportDeviceDialog`, `OscOutputDialog`, `ServerConfigDialog`,
`LayoutEditorWidget`, `LayoutPresetBar`, `AboutDialog`, `HelpDialog`,
and `WhatsNewDialog` do, and why. `SimpleIconDialog` is caspar-ops' (see its
DIFFERENCES.md); this crate re-exports it.

## Behaviour

- **General > Library has "Rescan after refreshing the library"**
  (`RescanAfterLibraryRefresh`, item 214), a row the C++ dialog does not
  have. It is off by default and in Reset to defaults, so the window does what
  the C++ does until it is turned on; the C++ client never reads the row.
  What it rescans: caspar-ui `src/host/rescan.rs`. <!-- difference: panel-settings/rescan-after-library-refresh-row -->

- **Name fields filter `,` and `:` however the text arrives.** The original's
  validator only filters typing; a pasted name could carry them. Both
  characters break the device and OSC output lists that are stored joined. <!-- difference: panel-settings/name-fields-filter-however-text-arrives -->
- **Dialogs are egui modals and windows**, not nested event loops. Questions
  (`QMessageBox`) are state machines answered on a later frame; nothing a
  question guards runs until it is answered, as before. <!-- difference: panel-settings/dialogs-egui-modals-windows -->
- **The layout editors move from the keyboard too** (item 218). The
  original's drag lists could only be rearranged with the mouse. Here a
  focused column moves with Alt+Left/Right and a focused panel with
  Alt+Up/Down (within its list) and Alt+Left/Right (to the list beside it,
  Hidden last). Dragging works as before and what is saved is the same; a
  hint line shows under the editor only while one of its entries has focus. <!-- difference: panel-settings/layout-editor-keyboard-moves -->
- **Settings rows are data** (`catalog::ROWS`). The original finds rows by
  walking the widget tree for search, changed marks and Reset Section; here
  all three read the same table. Texts, defaults, ranges and tooltips are the
  original's. <!-- difference: panel-settings/settings-rows-data -->
- **Hotkeys are captured on a button** ("Press a key...") instead of
  `QKeySequenceEdit`. The stored text is `QKeySequence::toString()` form
  (`Meta+Ctrl+Alt+Shift+Key`; on macOS Command is `Ctrl` and Control is
  `Meta`, as in Qt). Esc keeps the old value, Backspace clears it. <!-- difference: panel-settings/hotkeys-captured-button -->
- **Keypad Enter cannot be captured.** Qt tells `Return` from keypad `Enter`;
  egui has one Enter key, captured as `Return`. A keypad-Enter hotkey saved by
  the C++ client is kept and shown, but cannot be typed again here. <!-- difference: panel-settings/keypad-enter-cannot-captured -->
- **The OSC input ports, Stream port and Repository port** write their default
  when left empty, as the original's slots do, on losing focus rather than on
  `editingFinished`. <!-- difference: panel-settings/osc-input-ports-stream-port-repository -->
- **A first OK on a fresh database rebuilds the layout once**: the layout
  editors write their default keys, as `saveToConfig` does in the original. <!-- difference: panel-settings/first-ok-fresh-database-rebuilds-layout -->

- **Hotkeys are stored as `caspar_ui`'s shortcut rules write them** (through
  `SettingsServices::key_sequence_text`), so Settings and the hotkey matcher
  agree. Switching from the dialog's own copy changed one capture: Shift+Tab
  is now stored as `Shift+Backtab`, as `QKeySequenceEdit` records it; the copy
  wrote `Shift+Tab`. A key Qt has no code for is ignored and the button keeps
  listening, where the copy stored egui's name for it. <!-- difference: panel-settings/hotkeys-stored-caspar-ui-s-shortcut -->
- **Saved layouts are written in `LayoutPreset`'s JSON** (caspar-common). The
  client refused to save, rename or delete them until now, because the rules
  were a stand-in with another format. <!-- difference: panel-settings/saved-layouts-written-layoutpreset-s-json -->
- **Changing a Simple Mode layout key on OK rebuilds the window**
  (`SimpleModeShowPreview`, `SimpleModeShowPlayStop`, rows, columns), because
  they are `LayoutPreset` simple-scope keys, as in the original. The stand-in
  rules missed them. <!-- difference: panel-settings/changing-simple-mode-layout-key-ok -->

## Look

- **Some Settings widths are close to Qt's, not equal.** Widgets fill their
  boxes as in the original (`docs/visual/settings.md`, "Widgets fill their
  boxes"), but the makePage grid shares columns 1-3 equally where
  `QGridLayout` also weighs the widest editor's size hint (Panels: column 1 is
  183 px against 211), Look's sliders are 188 px against 244, and the Control
  pages (OSC, GPI, Live Stream) take the `.ui` widths but not its absolute
  positions. <!-- difference: panel-settings/settings-widths-close-to-qt (no test: pixel widths checked by the visual harness) -->
- About says "Based on egui" where the original names its Qt version. <!-- difference: panel-settings/about-says-based-egui-where-original -->
- About adds a line under the casparcg.com one: "NDI® is a registered
  trademark of Vizrt NDI AB. See ndi.video." with the link. NDI's SDK licence
  asks for that line in the About box of any application that uses NDI, and
  the Windows package ships the NDI runtime; the original's About box has only
  the GPL and casparcg.com lines (`AboutDialog.ui`). <!-- difference: panel-settings/about-adds-line-under-casparcg-com -->
- What's New lays CHANGES.html out itself (`src/change_list.rs`) rather than
  in a `QTextBrowser`, following what Qt 6 makes of the page's style sheet as
  read off the C++ dialog's own `QTextDocument` (`tests/visual/whats-new`):
  the same margins, sizes, colours, 150 % lines, list indents and discs,
  contents box, tables, code and `pre` lines, in a 700 x 740 dialog laid out
  like the original's. The text is Open Sans where the original asks for
  "Segoe UI", Arial, so lines are as tall as Open Sans makes them (on Windows
  about what Segoe UI makes them); the scroll bars are egui's. Text cannot be
  selected. Its links work as in a `QTextBrowser`: a line of the contents
  scrolls to its section; a web address opens in the browser. Each link is
  one Tab stop, Enter follows the focused one (it keeps the focus when a
  jump scrolls it away) and Space pages. Screen readers get the blocks in
  view (headings, paragraphs, list items, tables) and their links, where a
  `QTextBrowser` exposes the whole document as one text; Tab reaches only
  the links in view (a `QTextBrowser` also scrolls to the next one further
  down). <!-- difference: panel-settings/what-s-new-renders-release-notes -->
- Colour pickers are egui's, not `QColorDialog`; the stored text is still
  `QColor::name(HexArgb)` form, `#aarrggbb` in lower case. <!-- difference: panel-settings/colour-pickers-egui-s-not-qcolordialog -->

## Kept on purpose

- Importing servers keeps boost `property_tree`'s blank entries: comments and
  attributes under `<servers>` become blank devices, as in the original. <!-- difference: panel-settings/importing-servers-keeps-boost-property-tree -->
- **A broken server export shows the error instead of quitting** (item 332).
  The import reads through `caspar_commands::ptree` (the boost
  `property_tree` port), so a file reads to the same servers and fails with
  the same text (`<unspecified file>(1): expected >`, `No such node
  (servers)`) as the original's 430 oracle cases (`oracle/import_devices`).
  The original does not catch that exception and the client quits; here the
  dialog shows the text and lists nothing. <!-- difference: panel-settings/broken-server-export-shows-error -->
- `SheetsWarmSpacingMs` set to 0 reads back as 1500 (the original's
  `toInt() > 0 ? ... : 1500`), even though the spin box allows 0. <!-- difference: panel-settings/sheetswarmspacingms-set-0-reads-back-1500 -->
