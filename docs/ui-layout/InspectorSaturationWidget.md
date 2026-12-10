# InspectorSaturationWidget

Source: `src/Widgets/Inspector/InspectorSaturationWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x151

## Layout tree

- `QWidget` **InspectorSaturationWidget**: geom 0,0 300x151, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelEasing**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QLabel` **labelDefer**: r3c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed
    - `QHBoxLayout` **horizontalLayoutSaturation**: r0c1 span 1x2
      - `QSlider` **sliderSaturation**: maximum 200, orientation Horizontal, tickInterval 0
      - `QSpinBox` **spinBoxSaturation**: maximum 200
    - `QHBoxLayout` **horizontalLayoutDefer**: r3c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelSaturation**: r0c0, text "Saturation", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `sliderSaturation`
2. `spinBoxSaturation`
3. `spinBoxTransitionDuration`
4. `comboBoxTween`
5. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorSaturationWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorSaturationWidget.transitionDurationChanged(int)
- sliderSaturation.valueChanged(int) -> InspectorSaturationWidget.sliderSaturationChanged(int)
- spinBoxSaturation.valueChanged(int) -> InspectorSaturationWidget.spinBoxSaturationChanged(int)
- checkBoxDefer.stateChanged(int) -> InspectorSaturationWidget.deferChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorSaturationWidget.tweenChanged(QString)
