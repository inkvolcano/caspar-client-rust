# InspectorClipWidget

Source: `src/Widgets/Inspector/InspectorClipWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x250

## Layout tree

- `QWidget` **InspectorClipWidget**: geom 0,0 300x250, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QSlider` **sliderTop**: r2c1, maximum 100, orientation Horizontal
    - `QHBoxLayout` **horizontalLayoutDefer**: r6c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelWidth**: r1c0, text "Width", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutTransitionDuration**: r4c1 span 1x2
      - `QSpinBox` **spinBoxTransitionDuration**: policy Expanding/Fixed, maximum 999
      - `QLabel` **labelFrm1**: text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelHeight**: r3c0, text "Height", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderLeft**: r0c1, maximum 100, orientation Horizontal
    - `QSpinBox` **spinBoxHeight**: r3c2, maximum 100
    - `QSpinBox` **spinBoxLeft**: r0c2, maximum 100
    - `QLabel` **labelLeft**: r0c0, text "Left", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderWidth**: r1c1, maximum 100, orientation Horizontal
    - `QLabel` **labelTop**: r2c0, text "Top", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelEasing**: r5c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxWidth**: r1c2, maximum 100
    - `QSpinBox` **spinBoxTop**: r2c2, maximum 100
    - `QSlider` **sliderHeight**: r3c1, maximum 100, orientation Horizontal
    - `QLabel` **labelDefer**: r6c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransitionDuration**: r4c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r5c1 span 1x2, policy Expanding/Fixed

## Tab order (explicit)

1. `sliderLeft`
2. `spinBoxLeft`
3. `sliderWidth`
4. `spinBoxWidth`
5. `sliderTop`
6. `spinBoxTop`
7. `sliderHeight`
8. `spinBoxHeight`
9. `spinBoxTransitionDuration`
10. `comboBoxTween`
11. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorClipWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorClipWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorClipWidget.tweenChanged(QString)
- sliderLeft.valueChanged(int) -> InspectorClipWidget.sliderLeftChanged(int)
- spinBoxLeft.valueChanged(int) -> InspectorClipWidget.spinBoxLeftChanged(int)
- checkBoxDefer.stateChanged(int) -> InspectorClipWidget.deferChanged(int)
- sliderTop.valueChanged(int) -> InspectorClipWidget.sliderTopChanged(int)
- sliderWidth.valueChanged(int) -> InspectorClipWidget.sliderWidthChanged(int)
- spinBoxWidth.valueChanged(int) -> InspectorClipWidget.spinBoxWidthChanged(int)
- sliderHeight.valueChanged(int) -> InspectorClipWidget.sliderHeightChanged(int)
- spinBoxHeight.valueChanged(int) -> InspectorClipWidget.spinBoxHeightChanged(int)
- spinBoxTop.valueChanged(int) -> InspectorClipWidget.spinBoxTopChanged(int)
