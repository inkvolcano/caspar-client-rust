# InspectorRotationWidget

Source: `src/Widgets/Inspector/InspectorRotationWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x179

## Layout tree

- `QWidget` **InspectorRotationWidget**: geom 0,0 300x179, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QLabel` **labelTriggerOnNext**: r3c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed
    - `QHBoxLayout` **horizontalLayoutDefer**: r4c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelDefer**: r4c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTween**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutRotation**: r0c1 span 1x2
      - `QSlider` **sliderRotation**: minimum -36000, maximum 36000, singleStep 100, pageStep 1000, orientation Horizontal
      - `QDoubleSpinBox` **doubleSpinBoxRotation**: minimum -360.0, maximum 360.0
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r3c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelRotation**: r0c0, text "Rotation", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `sliderRotation`
2. `doubleSpinBoxRotation`
3. `spinBoxTransitionDuration`
4. `comboBoxTween`
5. `checkBoxTriggerOnNext`
6. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorRotationWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorRotationWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorRotationWidget.tweenChanged(QString)
- sliderRotation.valueChanged(int) -> InspectorRotationWidget.sliderRotationChanged(int)
- checkBoxDefer.stateChanged(int) -> InspectorRotationWidget.deferChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorRotationWidget.triggerOnNextChanged(int)
- doubleSpinBoxRotation.valueChanged(double) -> InspectorRotationWidget.doubleSpinBoxRotationChanged(double)
