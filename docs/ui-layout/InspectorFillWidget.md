# InspectorFillWidget

Source: `src/Widgets/Inspector/InspectorFillWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x306

## Layout tree

- `QWidget` **InspectorFillWidget**: geom 0,0 300x306, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelPositionX**: r0c0, text "Position X", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelEasing**: r5c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelUseMipmap**: r7c0, text "Use Mipmapping", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelScaleY**: r3c0, text "Size Y", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r6c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QHBoxLayout` **horizontalLayoutDefer**: r8c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelTriggerOnNext**: r6c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderScaleX**: r2c1, orientation Horizontal
    - `QLabel` **labelTransitionDuration**: r4c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderPositionX**: r0c1, orientation Horizontal
    - `QSpinBox` **spinBoxPositionX**: r0c2
    - `QLabel` **labelPositionY**: r1c0, text "Position Y", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelScaleX**: r2c0, text "Size X", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderPositionY**: r1c1, orientation Horizontal
    - `QSpinBox` **spinBoxPositionY**: r1c2
    - `QSlider` **sliderScaleY**: r3c1, orientation Horizontal
    - `QSpinBox` **spinBoxScaleX**: r2c2
    - `QSpinBox` **spinBoxScaleY**: r3c2
    - `QLabel` **labelDefer**: r8c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutUseMipmap**: r7c1 span 1x2
      - `QCheckBox` **checkBoxUseMipmap**: layoutDirection RightToLeft
      - spacer **horizontalSpacerUseMipmap2**: hint 40x20, orientation Horizontal
    - `QComboBox` **comboBoxTween**: r5c1 span 1x2, policy Expanding/Fixed
    - `QHBoxLayout` **horizontalLayoutTransitionDuration**: r4c1 span 1x2
      - `QSpinBox` **spinBoxTransitionDuration**: policy Expanding/Fixed, maximum 999
      - `QLabel` **labelFrm1**: text "frm", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `sliderPositionX`
2. `spinBoxPositionX`
3. `sliderPositionY`
4. `spinBoxPositionY`
5. `sliderScaleX`
6. `spinBoxScaleX`
7. `sliderScaleY`
8. `spinBoxScaleY`
9. `spinBoxTransitionDuration`
10. `comboBoxTween`
11. `checkBoxTriggerOnNext`
12. `checkBoxUseMipmap`
13. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorFillWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorFillWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorFillWidget.tweenChanged(QString)
- sliderPositionX.valueChanged(int) -> InspectorFillWidget.sliderPositionXChanged(int)
- spinBoxPositionX.valueChanged(int) -> InspectorFillWidget.spinBoxPositionXChanged(int)
- sliderPositionY.valueChanged(int) -> InspectorFillWidget.sliderPositionYChanged(int)
- spinBoxPositionY.valueChanged(int) -> InspectorFillWidget.spinBoxPositionYChanged(int)
- sliderScaleX.valueChanged(int) -> InspectorFillWidget.sliderScaleXChanged(int)
- spinBoxScaleX.valueChanged(int) -> InspectorFillWidget.spinBoxScaleXChanged(int)
- sliderScaleY.valueChanged(int) -> InspectorFillWidget.sliderScaleYChanged(int)
- spinBoxScaleY.valueChanged(int) -> InspectorFillWidget.spinBoxScaleYChanged(int)
- checkBoxDefer.stateChanged(int) -> InspectorFillWidget.deferChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorFillWidget.triggerOnNextChanged(int)
- checkBoxUseMipmap.stateChanged(int) -> InspectorFillWidget.useMipmapChanged(int)
