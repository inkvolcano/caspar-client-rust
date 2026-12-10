# InspectorGridWidget

Source: `src/Widgets/Inspector/InspectorGridWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x149

## Layout tree

- `QWidget` **InspectorGridWidget**: geom 0,0 300x149, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QHBoxLayout` **horizontalLayoutDefer**: r3c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QLabel` **labelDefer**: r3c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelEasing**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxGrid**: r0c1 span 1x2, policy Expanding/Fixed, minimum 1
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelGrid**: r0c0, text "Grid", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `spinBoxGrid`
2. `spinBoxTransitionDuration`
3. `comboBoxTween`
4. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorGridWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxGrid.valueChanged(int) -> InspectorGridWidget.gridChanged(int)
- spinBoxTransitionDuration.valueChanged(int) -> InspectorGridWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorGridWidget.tweenChanged(QString)
- checkBoxDefer.stateChanged(int) -> InspectorGridWidget.deferChanged(int)
