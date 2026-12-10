# InspectorShellCommandWidget

Source: `src/Widgets/Inspector/InspectorShellCommandWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x170

## Layout tree

- `QWidget` **InspectorShellCommandWidget**: geom 0,0 300x170, policy Preferred/Preferred
  - `QGridLayout` **gridLayout**: leftMargin 10, topMargin 10, rightMargin 10, bottomMargin 10, horizontalSpacing 8, verticalSpacing 8
    - `QLabel` **labelDisabledWarning**: r0c0 span 1x3, text "Shell commands are turned off. Settings → General → Rundown.", wordWrap True, styleSheet "color: rgb(230, 160, 90);"
    - `QLabel` **labelCommandLine**: r1c0, text "Command", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditCommandLine**: r1c1 span 1x2, placeholderText "program and arguments"
    - `QLabel` **labelWorkingDirectory**: r2c0, text "Run in", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditWorkingDirectory**: r2c1 span 1x2, placeholderText "working folder (optional)"
    - `QLabel` **labelTriggerOnNext**: r3c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QCheckBox` **checkBoxTriggerOnNext**: r3c1 span 1x2
    - `QLabel` **labelWaitForFinish**: r4c0, text "Wait for it", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QCheckBox` **checkBoxWaitForFinish**: r4c1 span 1x2, text "hold the rundown until it exits"
    - `QLabel` **labelTimeout**: r5c0, text "Give up after", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxTimeout**: r5c1, minimum 1, maximum 300, value 10, suffix " s"
    - spacer **horizontalSpacerTimeout**: r5c2, hint 40x20, orientation Horizontal

## Tab order (explicit)

1. `lineEditCommandLine`
2. `lineEditWorkingDirectory`
3. `checkBoxTriggerOnNext`
4. `checkBoxWaitForFinish`
5. `spinBoxTimeout`

## Tooltips

| Widget | Tooltip |
|---|---|
| `lineEditCommandLine` | Quote any path that contains a space, the way you would in a terminal. |
| `checkBoxWaitForFinish` | The client stops responding until the program exits or the timeout runs out. |

## Overrides in code (`InspectorShellCommandWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.
