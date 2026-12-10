# HelpDialog

Source: `src/Widgets/HelpDialog.ui`

## Window

- Root class: `QDialog`
- Default size (Designer geometry): 540x460
- Window title: "Help"

## Layout tree

- `QDialog` **HelpDialog**: geom 0,0 540x460, windowTitle "Help"
  - `QGridLayout` **gridLayout**
    - `QPushButton` **pushButtonOk**: r1c1, focusPolicy NoFocus, text "&OK"
    - `QPlainTextEdit` **plainTextEdit**: r0c0 span 1x2, readOnly True, plainText Default keys. The playout keys, trigger banks, preview toggle and autostep toggle can be changed in Settings > Hotkeys; the editing keys are fixed.

F1
Function: Stop
Description: Call stop on selected item in the rundown.

F2
Function: Play
Description: Call play on selected item in the rundown.

F3
Function: Load
Description: Call load on selected item in the rundown.

F4
Function: Pause / Resume
Description: Call pause or resume on selected item in the rundown.

F5
Function: Next
Description: Call next on selected item in the rundown.

F6
Function: Update
Description: Call update on selected item in the rundown.

F7
Function: Invoke
Description: Call invoke on selected item in the rundown.

F8
Function: Preview
Description: Play selected item on the server's preview channel.

F10
Function: Clear
Description: Call clear on selected item in the rundown.

F11
Function: Clear Layer
Description: Call clear on selected items video layer in the rundown.

F12
Function: Clear Channel
Description: Call clear on selected items channel in the rundown.

Ctrl+1 - Ctrl+9
Function: Trigger banks
Description: Play the item assigned to trigger bank 1 to 9.

Ctrl+] / Ctrl+[
Function: Rundown tabs
Description: Switch to the next / previous rundown tab.

Ctrl+G / Ctrl+U
Function: Group / Ungroup
Description: Group / Ungroup one or more items in the rundown.

Ctrl+Shift+D
Function: Duplicate
Description: Duplicate selected item in the rundown.

Ctrl+D
Function: Disable / Enable
Description: A disabled item does not fire.

Ctrl+C / Ctrl+V
Function: Copy / Paste
Description: Copy / Paste selected item in the rundown.

Ctrl+X
Function: Cut
Description: Cut selected item in the rundown.

Ctrl+Up / Ctrl+Down
Function: Navigation.
Description: Move item up / down in the rundown.

Ctrl+Right / Ctrl+Left
Function: Navigation
Description: Move item in / out of a group in the rundown.

Delete
Function: Delete
Description: Delete item / group in the rundown.

Ctrl+Z / Ctrl+Y
Function: Undo / Redo
Description: Undo / redo the last change to the rundown.

Ctrl+F
Function: Search
Description: Search the rundown.

Ctrl+O / Ctrl+S / Ctrl+Shift+S
Function: Open / Save / Save As
Description: Open or save a rundown file.

Escape, twice within half a second
Function: Panic
Description: Clear every output on every server. Off unless switched on in Settings > Hotkeys.

Ctrl+H
Function: Help
Description: Show this help dialog.
    - spacer **horizontalSpacer**: r1c0, hint 40x20, orientation Horizontal

## Tab order (document order)

1. `plainTextEdit`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`HelpDialog.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- pushButtonOk.clicked() -> HelpDialog.accept()
