# InspectorPlayoutCommandWidget

Source: `src/Widgets/Inspector/InspectorPlayoutCommandWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 307x55

## Layout tree

- `QWidget` **InspectorPlayoutCommandWidget**: geom 0,0 307x55, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QComboBox` **comboBoxPlayoutCommand**: r0c1, policy Expanding/Fixed, items ["Stop", "Play", "Play Now", "Pause / Resume", "Load", "Next", "Update", "Invoke", "Preview", "Clear", "Clear Video Layer", "Clear Channel", "Go to Top", "Go to Bottom"]
    - `QLabel` **labelPlayout**: r0c0, text "Playout", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `comboBoxPlayoutCommand`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorPlayoutCommandWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- comboBoxPlayoutCommand.currentTextChanged(QString) -> InspectorPlayoutCommandWidget.playoutCommandChanged(QString)
