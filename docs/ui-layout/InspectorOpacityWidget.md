# InspectorOpacityWidget

Source: `src/Widgets/Inspector/InspectorOpacityWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x179

## Layout tree

- `QWidget` **InspectorOpacityWidget**: geom 0,0 300x179, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QLabel` **labelTriggerOnNext**: r3c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelOpacity**: r0c0, text "Opacity", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelEasing**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutOpacity**: r0c1 span 1x2
      - `QSlider` **sliderOpacity**: maximum 100, orientation Horizontal
      - `QSpinBox` **spinBoxOpacity**: maximum 100
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutDefer**: r4c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r3c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelDefer**: r4c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `sliderOpacity`
2. `spinBoxOpacity`
3. `spinBoxTransitionDuration`
4. `comboBoxTween`
5. `checkBoxTriggerOnNext`
6. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorOpacityWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorOpacityWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorOpacityWidget.tweenChanged(QString)
- sliderOpacity.valueChanged(int) -> InspectorOpacityWidget.sliderOpacityChanged(int)
- spinBoxOpacity.valueChanged(int) -> InspectorOpacityWidget.spinBoxOpacityChanged(int)
- checkBoxDefer.stateChanged(int) -> InspectorOpacityWidget.deferChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorOpacityWidget.triggerOnNextChanged(int)
