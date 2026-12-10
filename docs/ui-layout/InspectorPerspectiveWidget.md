# InspectorPerspectiveWidget

Source: `src/Widgets/Inspector/InspectorPerspectiveWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x438

## Layout tree

- `QWidget` **InspectorPerspectiveWidget**: geom 0,0 300x438, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QSlider` **sliderUpperLeftY**: r1c1, orientation Horizontal
    - `QComboBox` **comboBoxTween**: r9c1 span 1x2, policy Expanding/Fixed
    - `QSlider` **sliderUpperLeftX**: r0c1, orientation Horizontal
    - `QLabel` **labelTransitionDuration**: r8c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelEasing**: r9c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderUpperRightX**: r2c1, orientation Horizontal
    - `QHBoxLayout` **horizontalLayoutTransitionDuration**: r8c1 span 1x2
      - `QSpinBox` **spinBoxTransitionDuration**: policy Expanding/Fixed, maximum 999
      - `QLabel` **labelFrm1**: text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelUpperRightX**: r2c0, text "Upper Right X", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelUpperRightY**: r3c0, text "Upper Right Y", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelUpperLeftY**: r1c0, text "Upper Left Y", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelUpperLeftX**: r0c0, text "Upper Left X", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderLowerRightX**: r4c1, orientation Horizontal
    - `QSpinBox` **spinBoxUpperLeftX**: r0c2
    - `QSpinBox` **spinBoxUpperLeftY**: r1c2
    - `QLabel` **labelUseMipmap**: r11c0, text "Use Mipmapping", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxUpperRightX**: r2c2
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r10c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QSlider` **sliderUpperRightY**: r3c1, orientation Horizontal
    - `QSpinBox` **spinBoxUpperRightY**: r3c2
    - `QSpinBox` **spinBoxLowerRightX**: r4c2
    - `QLabel` **labelLowerRightX**: r4c0, text "Lower Right X", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelLowerRightY**: r5c0, text "Lower Right Y", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelLowerLeftX**: r6c0, text "Lower Left X", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderLowerRightY**: r5c1, orientation Horizontal
    - `QLabel` **labelTriggerOnNext**: r10c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxLowerRightY**: r5c2
    - `QLabel` **labelLowerLeftY**: r7c0, text "Lower Left Y", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderLowerLeftX**: r6c1, orientation Horizontal
    - `QSpinBox` **spinBoxLowerLeftX**: r6c2
    - `QSlider` **sliderLowerLeftY**: r7c1, orientation Horizontal
    - `QSpinBox` **spinBoxLowerLeftY**: r7c2
    - `QLabel` **labelDefer**: r12c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutUseMipmap**: r11c1 span 1x2
      - `QCheckBox` **checkBoxUseMipmap**: layoutDirection RightToLeft
      - spacer **horizontalSpacerUseMipmap2**: hint 40x20, orientation Horizontal
    - `QHBoxLayout` **horizontalLayoutDefer**: r12c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal

## Tab order (explicit)

1. `sliderUpperLeftX`
2. `spinBoxUpperLeftX`
3. `sliderUpperLeftY`
4. `spinBoxUpperLeftY`
5. `sliderUpperRightX`
6. `spinBoxUpperRightX`
7. `sliderUpperRightY`
8. `spinBoxUpperRightY`
9. `sliderLowerRightX`
10. `spinBoxLowerRightX`
11. `sliderLowerRightY`
12. `spinBoxLowerRightY`
13. `sliderLowerLeftX`
14. `spinBoxLowerLeftX`
15. `sliderLowerLeftY`
16. `spinBoxLowerLeftY`
17. `spinBoxTransitionDuration`
18. `comboBoxTween`
19. `checkBoxTriggerOnNext`
20. `checkBoxUseMipmap`
21. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorPerspectiveWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorPerspectiveWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorPerspectiveWidget.tweenChanged(QString)
- checkBoxDefer.stateChanged(int) -> InspectorPerspectiveWidget.deferChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorPerspectiveWidget.triggerOnNextChanged(int)
- sliderUpperLeftX.valueChanged(int) -> InspectorPerspectiveWidget.sliderUpperLeftXChanged(int)
- sliderUpperLeftY.valueChanged(int) -> InspectorPerspectiveWidget.sliderUpperLeftYChanged(int)
- sliderUpperRightX.valueChanged(int) -> InspectorPerspectiveWidget.sliderUpperRightXChanged(int)
- sliderUpperRightY.valueChanged(int) -> InspectorPerspectiveWidget.sliderUpperRightYChanged(int)
- sliderLowerRightX.valueChanged(int) -> InspectorPerspectiveWidget.sliderLowerRightXChanged(int)
- sliderLowerRightY.valueChanged(int) -> InspectorPerspectiveWidget.sliderLowerRightYChanged(int)
- sliderLowerLeftX.valueChanged(int) -> InspectorPerspectiveWidget.sliderLowerLeftXChanged(int)
- sliderLowerLeftY.valueChanged(int) -> InspectorPerspectiveWidget.sliderLowerLeftYChanged(int)
- spinBoxUpperLeftX.valueChanged(int) -> InspectorPerspectiveWidget.spinBoxUpperLeftXChanged(int)
- spinBoxUpperLeftY.valueChanged(int) -> InspectorPerspectiveWidget.spinBoxUpperLeftYChanged(int)
- spinBoxUpperRightX.valueChanged(int) -> InspectorPerspectiveWidget.spinBoxUpperRightXChanged(int)
- spinBoxUpperRightY.valueChanged(int) -> InspectorPerspectiveWidget.spinBoxUpperRightYChanged(int)
- spinBoxLowerRightX.valueChanged(int) -> InspectorPerspectiveWidget.spinBoxLowerRightXChanged(int)
- spinBoxLowerRightY.valueChanged(int) -> InspectorPerspectiveWidget.spinBoxLowerRightYChanged(int)
- spinBoxLowerLeftX.valueChanged(int) -> InspectorPerspectiveWidget.spinBoxLowerLeftXChanged(int)
- spinBoxLowerLeftY.valueChanged(int) -> InspectorPerspectiveWidget.spinBoxLowerLeftYChanged(int)
- checkBoxUseMipmap.stateChanged(int) -> InspectorPerspectiveWidget.useMipmapChanged(int)
