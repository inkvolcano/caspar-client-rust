# InspectorLevelsWidget

Source: `src/Widgets/Inspector/InspectorLevelsWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x283

## Layout tree

- `QWidget` **InspectorLevelsWidget**: geom 0,0 300x283, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelGamma**: r4c0, text "Gamma", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderMaxIn**: r1c1, maximum 100, orientation Horizontal
    - `QLabel` **labelEasing**: r6c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutDefer**: r7c1 span 1x2
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal
    - `QSlider` **sliderMaxOut**: r3c1, maximum 100, orientation Horizontal
    - `QSpinBox` **spinBoxGamma**: r4c2, maximum 100
    - `QSpinBox` **spinBoxMinOut**: r2c2, maximum 100
    - `QLabel` **labelMaxOut**: r3c0, text "Max out", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelMinIn**: r0c0, text "Min in", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxMaxOut**: r3c2, maximum 100
    - `QLabel` **labelDefer**: r7c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r6c1 span 1x2, policy Expanding/Fixed
    - `QSlider` **sliderMinOut**: r2c1, maximum 100, orientation Horizontal
    - `QSpinBox` **spinBoxMinIn**: r0c2, maximum 100
    - `QLabel` **labelTransitionDuration**: r5c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelMaxIn**: r1c0, text "Max in", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSlider` **sliderMinIn**: r0c1, maximum 100, orientation Horizontal
    - `QSlider` **sliderGamma**: r4c1, maximum 100, orientation Horizontal
    - `QSpinBox` **spinBoxMaxIn**: r1c2, maximum 100
    - `QLabel` **labelMinOut**: r2c0, text "Min out", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutTransitionDuration**: r5c1 span 1x2
      - `QSpinBox` **spinBoxTransitionDuration**: policy Expanding/Fixed, maximum 999
      - `QLabel` **labelFrm1**: text "frm", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `sliderMinIn`
2. `spinBoxMinIn`
3. `sliderMaxIn`
4. `spinBoxMaxIn`
5. `sliderMinOut`
6. `spinBoxMinOut`
7. `sliderMaxOut`
8. `spinBoxMaxOut`
9. `sliderGamma`
10. `spinBoxGamma`
11. `spinBoxTransitionDuration`
12. `comboBoxTween`
13. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorLevelsWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorLevelsWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorLevelsWidget.tweenChanged(QString)
- sliderMinIn.valueChanged(int) -> InspectorLevelsWidget.sliderMinInChanged(int)
- sliderMaxIn.valueChanged(int) -> InspectorLevelsWidget.sliderMaxInChanged(int)
- sliderMinOut.valueChanged(int) -> InspectorLevelsWidget.sliderMinOutChanged(int)
- sliderMaxOut.valueChanged(int) -> InspectorLevelsWidget.sliderMaxOutChanged(int)
- spinBoxMinIn.valueChanged(int) -> InspectorLevelsWidget.spinBoxMinInChanged(int)
- spinBoxMaxIn.valueChanged(int) -> InspectorLevelsWidget.spinBoxMaxInChanged(int)
- spinBoxMinOut.valueChanged(int) -> InspectorLevelsWidget.spinBoxMinOutChanged(int)
- spinBoxMaxOut.valueChanged(int) -> InspectorLevelsWidget.spinBoxMaxOutChanged(int)
- spinBoxGamma.valueChanged(int) -> InspectorLevelsWidget.spinBoxGammaChanged(int)
- sliderGamma.valueChanged(int) -> InspectorLevelsWidget.sliderGammaChanged(int)
- checkBoxDefer.stateChanged(int) -> InspectorLevelsWidget.deferChanged(int)
