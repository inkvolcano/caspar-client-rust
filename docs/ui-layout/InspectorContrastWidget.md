# InspectorContrastWidget

Source: `src/Widgets/Inspector/InspectorContrastWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x151

## Layout tree

- `QWidget` **InspectorContrastWidget**: geom 0,0 300x151, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QLabel` **labelContrast**: r0c0, text "Contrast", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelEasing**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutDefer**: r3c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelDefer**: r3c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutContrast**: r0c1 span 1x2
      - `QSlider` **sliderContrast**: maximum 200, orientation Horizontal, tickInterval 0
      - `QSpinBox` **spinBoxContrast**: maximum 200

## Tab order (explicit)

1. `sliderContrast`
2. `spinBoxContrast`
3. `spinBoxTransitionDuration`
4. `comboBoxTween`
5. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorContrastWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorContrastWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorContrastWidget.tweenChanged(QString)
- sliderContrast.valueChanged(int) -> InspectorContrastWidget.sliderContrastChanged(int)
- spinBoxContrast.valueChanged(int) -> InspectorContrastWidget.spinBoxContrastChanged(int)
- checkBoxDefer.stateChanged(int) -> InspectorContrastWidget.deferChanged(int)
