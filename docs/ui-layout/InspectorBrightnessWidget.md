# InspectorBrightnessWidget

Source: `src/Widgets/Inspector/InspectorBrightnessWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x151

## Layout tree

- `QWidget` **InspectorBrightnessWidget**: geom 0,0 300x151, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QHBoxLayout` **horizontalLayoutDefer**: r3c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelBrightness**: r0c0, text "Brightness", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTween**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QLabel` **labelDefer**: r3c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutBrightness**: r0c1 span 1x2
      - `QSlider` **sliderBrightness**: maximum 200, orientation Horizontal, tickInterval 0
      - `QSpinBox` **spinBoxBrightness**: maximum 200
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed

## Tab order (explicit)

1. `sliderBrightness`
2. `spinBoxBrightness`
3. `spinBoxTransitionDuration`
4. `comboBoxTween`
5. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorBrightnessWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorBrightnessWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorBrightnessWidget.tweenChanged(QString)
- sliderBrightness.valueChanged(int) -> InspectorBrightnessWidget.sliderBrightnessChanged(int)
- spinBoxBrightness.valueChanged(int) -> InspectorBrightnessWidget.spinBoxBrightnessChanged(int)
- checkBoxDefer.stateChanged(int) -> InspectorBrightnessWidget.deferChanged(int)
