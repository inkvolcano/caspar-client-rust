# Keyboard shortcuts

Generated from `caspar-ui/src/shortcuts.rs` with the default hotkeys
(`cargo test -p caspar-ui shortcuts_md` checks it; set
`UPDATE_SHORTCUTS_MD=1` to rewrite it). Ctrl is Command on macOS.
The playout keys, banks and toggles are set in Settings > Hotkeys.

| Where | Keys | Does | From |
|---|---|---|---|
| Main window | Ctrl+N | File > New Rundown | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+O | File > Open Rundown... | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+Shift+O | File > Open Rundown from repository... | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+S | File > Save | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+Shift+S | File > Save As... | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+Z | Edit > Undo | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+Y | Edit > Redo | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+Shift+F | Edit > Find and Replace... | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+, | Edit > Settings... | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+\ | View > Split Horizontal | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+Shift+\ | View > Split Vertical | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+R | Library > Refresh Library | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Shift+C | Rundown > Copy Item Properties | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Shift+V | Rundown > Paste Item Properties | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+Home | Rundown > Go to Top | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+End | Rundown > Go to Bottom | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ins | Rundown > Insert Repository Changes (when enabled) | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+L | Rundown > Reload Rundown | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+W | Rundown > Close Rundown | `Widgets/MainWindow.cpp setupMenu` |
| Main window | Ctrl+H | Help > View Help (when enabled) | `Widgets/MainWindow.cpp setupMenu` |
| Main window | F1 | Playout > Stop; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | F2 | Playout > Play; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | (none) | Playout > Play Now; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | F3 | Playout > Load; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | F4 | Playout > Pause / Resume; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | F5 | Playout > Next; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | F6 | Playout > Update; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | F7 | Playout > Invoke; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | F8 | Playout > Preview; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | F10 | Playout > Clear; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | F11 | Playout > Clear Video Layer; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | F12 | Playout > Clear Channel; with Shift held, to the preview channel | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | Ctrl+1 | Assign the selection to trigger bank 1 | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | Ctrl+2 | Assign the selection to trigger bank 2 | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | Ctrl+3 | Assign the selection to trigger bank 3 | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | Ctrl+4 | Assign the selection to trigger bank 4 | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | Ctrl+5 | Assign the selection to trigger bank 5 | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | Ctrl+6 | Assign the selection to trigger bank 6 | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | Ctrl+7 | Assign the selection to trigger bank 7 | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | Ctrl+8 | Assign the selection to trigger bank 8 | `Widgets/MainWindow.cpp loadHotkeys` |
| Main window | Ctrl+9 | Assign the selection to trigger bank 9 | `Widgets/MainWindow.cpp loadHotkeys` |
| Any window | Ctrl+P | Toggle Preview Mode | `Widgets/MainWindow.cpp loadHotkeys` |
| Any window | Ctrl+Shift+N | Toggle Autostep Mode | `Widgets/MainWindow.cpp loadHotkeys` |
| Any window | Esc, Esc | Panic clear, when switched on in Settings > Hotkeys (off) | `Widgets/MainWindow.cpp panicClearAll` |
| Any window | Ctrl+] | Next rundown tab in the focused pane | `Widgets/Rundown/RundownWidget.cpp` |
| Any window | Ctrl+[ | Previous rundown tab in the focused pane | `Widgets/Rundown/RundownWidget.cpp` |
| Main window | Ctrl+F | Search the rundown | `Widgets/Rundown/RundownWidget.cpp` |
| Rundown search | Esc | Back to the rundown | `Widgets/Rundown/RundownWidget.cpp` |
| Rundown search | Return | Next match | `Widgets/Rundown/RundownWidget.cpp` |
| Split view | Left, Left / Right, Right | Within 400 ms: move to the other pane | `Widgets/Rundown/RundownWidget.cpp eventFilter` |
| Rundown | Del | Remove the selected items | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ctrl+X | Cut | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ctrl+C | Copy (also in a repository rundown) | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ctrl+V | Paste (moves after a cut) | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ctrl+Shift+V | Paste as linked clones | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ctrl+D | Disable / enable the selected items | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ctrl+Shift+D | Duplicate | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ctrl+G | Group | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ctrl+U | Ungroup | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ctrl+Up / Ctrl+Down | Move up / down (keypad arrows too) | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ctrl+Left / Ctrl+Right | Move out of / into a group | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Left / Right | Collapse / expand the group | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Rundown | Ins | Repository rundown: apply the repository's changes | `Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent` |
| Inspector data table | Return / Enter | Add a row | `Widgets/Inspector/Inspector{Template,HttpGet,HttpPost}Widget.cpp eventFilter` |
| Inspector data table | Shift+Return | Edit the row | `Widgets/Inspector/Inspector{Template,HttpGet,HttpPost}Widget.cpp eventFilter` |
| Inspector data table | Del | Remove the row | `Widgets/Inspector/Inspector{Template,HttpGet,HttpPost}Widget.cpp eventFilter` |
| Inspector data table | Ctrl+D | Duplicate the row | `Widgets/Inspector/Inspector{Template,HttpGet,HttpPost}Widget.cpp eventFilter` |
| Inspector data table | Ctrl+C / Ctrl+V | Copy / paste the row | `Widgets/Inspector/Inspector{Template,HttpGet,HttpPost}Widget.cpp eventFilter` |
| Inspector field | Ctrl+Z / Ctrl+Y | Record the edit in progress, then undo / redo | `Widgets/InspectorUndo.cpp` |
| Library presets | Del | Delete the selected presets | `Widgets/Library/PresetTreeBaseWidget.cpp` |
| Simple Mode | Arrows | Move the cursor across the buttons | `Widgets/SimpleModeWidget.cpp` |
| Key / value dialog | Enter (keypad) | OK (Return is a new line) | `Widgets/Inspector/KeyValueDialog.cpp` |
| Open from repository | Return / Enter | Open the selected rundown | `Widgets/Rundown/OpenRundownFromUrlDialog.cpp` |
| Server / OSC output name | , and : | Not typed (they separate stored names) | `Widgets/DeviceDialog.cpp, OscOutputDialog.cpp` |
