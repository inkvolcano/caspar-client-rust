# InspectorBlendModeWidget

Source: `src/Widgets/Inspector/InspectorBlendModeWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x55

## Layout tree

- `QWidget` **InspectorBlendModeWidget**: geom 0,0 300x55, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QComboBox` **comboBoxBlendMode**: r0c1, policy Expanding/Fixed
    - `QLabel` **labelBlendMode**: r0c0, text "Blend Mode", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `comboBoxBlendMode`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorBlendModeWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- labelBlendMode.linkActivated(QString) -> InspectorBlendModeWidget.resetBlendMode(QString)
- comboBoxBlendMode.currentTextChanged(QString) -> InspectorBlendModeWidget.blendModeChanged(QString)
