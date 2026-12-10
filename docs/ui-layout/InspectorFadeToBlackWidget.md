# InspectorFadeToBlackWidget

Source: `src/Widgets/Inspector/InspectorFadeToBlackWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x208

## Layout tree

- `QWidget` **InspectorFadeToBlackWidget**: geom 0,0 300x208, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelTween**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelUseAuto**: r4c0, text "Use auto", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QLabel` **labelTriggerOnNext**: r5c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelDirection**: r3c0, text "Direction", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransition**: r0c0, text "Transition", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxDirection**: r3c1 span 1x2, policy Expanding/Fixed
    - `QHBoxLayout` **horizontalLayoutUseAuto**: r4c1 span 1x2
      - `QCheckBox` **checkBoxUseAuto**: layoutDirection RightToLeft
      - spacer **horizontalSpacerUseAuto2**: hint 40x20, orientation Horizontal
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r5c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QComboBox` **comboBoxTransition**: r0c1 span 1x2, policy Expanding/Fixed

## Tab order (explicit)

1. `comboBoxTransition`
2. `spinBoxTransitionDuration`
3. `comboBoxTween`
4. `comboBoxDirection`
5. `checkBoxUseAuto`
6. `checkBoxTriggerOnNext`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorFadeToBlackWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorFadeToBlackWidget.transitionDurationChanged(int)
- comboBoxTransition.currentTextChanged(QString) -> InspectorFadeToBlackWidget.transitionChanged(QString)
- comboBoxDirection.currentTextChanged(QString) -> InspectorFadeToBlackWidget.directionChanged(QString)
- comboBoxTween.currentTextChanged(QString) -> InspectorFadeToBlackWidget.tweenChanged(QString)
- checkBoxUseAuto.stateChanged(int) -> InspectorFadeToBlackWidget.useAutoChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorFadeToBlackWidget.triggerOnNextChanged(int)
