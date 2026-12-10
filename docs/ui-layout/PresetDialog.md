# PresetDialog

Source: `src/Widgets/PresetDialog.ui`

## Window

- Root class: `QDialog`
- Default size (Designer geometry): 290x98
- Minimum size: 290x98
- Maximum size: 290x98
- Window title: "Save Preset"

## Layout tree

- `QDialog` **PresetDialog**: geom 0,0 290x98, min 290x98, max 290x98, windowTitle "Save Preset"
  - `QGridLayout` **gridLayout**
    - `QLabel` **labelLogo**: r0c0, policy Fixed/Fixed, pixmap :/Graphics/Images/Preset.png, scaledContents True, alignment AlignLeading|AlignLeft|AlignVCenter
    - `QLabel` **labelName**: r0c1, text "Name", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditName**: r0c2 span 1x2
    - spacer **horizontalSpacer**: r1c2, hint 40x20, orientation Horizontal
    - `QPushButton` **pushButtonOK**: r1c3, focusPolicy NoFocus, text "&OK"

## Tab order (document order)

1. `lineEditName`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`PresetDialog.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- pushButtonOK.clicked() -> PresetDialog.accept()
- lineEditName.textChanged(QString) -> PresetDialog.nameChanged(QString)
