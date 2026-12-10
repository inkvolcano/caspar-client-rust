# InspectorAnchorWidget

Source: `src/Widgets/Inspector/InspectorAnchorWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x212

## Layout tree

- `QWidget` **InspectorAnchorWidget**: geom 0,0 300x212, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QSlider` **sliderPositionX**: r0c1, orientation Horizontal
    - `QLabel` **labelEasing**: r3c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r4c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelPositionY**: r1c0, text "Position Y", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutDefer**: r5c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QSpinBox` **spinBoxPositionX**: r0c2
    - `QSlider` **sliderPositionY**: r1c1, orientation Horizontal
    - `QLabel` **labelTransitionDuration**: r2c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutTransitionDuration**: r2c1 span 1x2
      - `QSpinBox` **spinBoxTransitionDuration**: policy Expanding/Fixed, maximum 999
      - `QLabel` **labelFrm1**: text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r3c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelPositionX**: r0c0, text "Position X", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxPositionY**: r1c2
    - `QLabel` **labelTriggerOnNext**: r4c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelDefer**: r5c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `sliderPositionX`
2. `spinBoxPositionX`
3. `sliderPositionY`
4. `spinBoxPositionY`
5. `spinBoxTransitionDuration`
6. `comboBoxTween`
7. `checkBoxTriggerOnNext`
8. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorAnchorWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorAnchorWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorAnchorWidget.tweenChanged(QString)
- sliderPositionX.valueChanged(int) -> InspectorAnchorWidget.sliderPositionXChanged(int)
- spinBoxPositionX.valueChanged(int) -> InspectorAnchorWidget.spinBoxPositionXChanged(int)
- sliderPositionY.valueChanged(int) -> InspectorAnchorWidget.sliderPositionYChanged(int)
- spinBoxPositionY.valueChanged(int) -> InspectorAnchorWidget.spinBoxPositionYChanged(int)
- checkBoxDefer.stateChanged(int) -> InspectorAnchorWidget.deferChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorAnchorWidget.triggerOnNextChanged(int)
