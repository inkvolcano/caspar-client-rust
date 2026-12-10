# InspectorCropWidget

Source: `src/Widgets/Inspector/InspectorCropWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x250

## Layout tree

- `QWidget` **InspectorCropWidget**: geom 0,0 300x250, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelTransitionDuration**: r4c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelBottom**: r3c0, text "Bottom", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelRight**: r2c0, text "Right", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutTransitionDuration**: r4c1 span 1x2
      - `QSpinBox` **spinBoxTransitionDuration**: policy Expanding/Fixed, maximum 999
      - `QLabel` **labelFrm1**: text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderTop**: r1c1, orientation Horizontal
    - `QLabel` **labelLeft**: r0c0, text "Left", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderLeft**: r0c1, orientation Horizontal
    - `QHBoxLayout` **horizontalLayoutDefer**: r6c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QSpinBox` **spinBoxLeft**: r0c2
    - `QLabel` **labelTop**: r1c0, text "Top", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r5c1 span 1x2, policy Expanding/Fixed
    - `QSpinBox` **spinBoxTop**: r1c2
    - `QSlider` **sliderRight**: r2c1, orientation Horizontal
    - `QSpinBox` **spinBoxRight**: r2c2
    - `QLabel` **labelDefer**: r6c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderBottom**: r3c1, orientation Horizontal
    - `QLabel` **labelEasing**: r5c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxBottom**: r3c2

## Tab order (explicit)

1. `sliderLeft`
2. `spinBoxLeft`
3. `sliderTop`
4. `spinBoxTop`
5. `sliderRight`
6. `spinBoxRight`
7. `sliderBottom`
8. `spinBoxBottom`
9. `spinBoxTransitionDuration`
10. `comboBoxTween`
11. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorCropWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorCropWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorCropWidget.tweenChanged(QString)
- checkBoxDefer.stateChanged(int) -> InspectorCropWidget.deferChanged(int)
- sliderLeft.valueChanged(int) -> InspectorCropWidget.sliderLeftChanged(int)
- sliderTop.valueChanged(int) -> InspectorCropWidget.sliderTopChanged(int)
- sliderRight.valueChanged(int) -> InspectorCropWidget.sliderRightChanged(int)
- sliderBottom.valueChanged(int) -> InspectorCropWidget.sliderBottomChanged(int)
- spinBoxLeft.valueChanged(int) -> InspectorCropWidget.spinBoxLeftChanged(int)
- spinBoxTop.valueChanged(int) -> InspectorCropWidget.spinBoxTopChanged(int)
- spinBoxRight.valueChanged(int) -> InspectorCropWidget.spinBoxRightChanged(int)
- spinBoxBottom.valueChanged(int) -> InspectorCropWidget.spinBoxBottomChanged(int)
