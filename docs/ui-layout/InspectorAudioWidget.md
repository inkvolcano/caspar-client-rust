# InspectorAudioWidget

Source: `src/Widgets/Inspector/InspectorAudioWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x236

## Layout tree

- `QWidget` **InspectorAudioWidget**: geom 0,0 300x236, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r6c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QHBoxLayout` **horizontalLayoutUseAuto**: r5c1 span 1x2
      - `QCheckBox` **checkBoxUseAuto**: layoutDirection RightToLeft
      - spacer **horizontalSpacerUseAuto2**: hint 40x20, orientation Horizontal
    - `QComboBox` **comboBoxDirection**: r3c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelUseAuto**: r5c0, text "Use auto", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTriggerOnNext**: r6c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTransition**: r0c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelDirection**: r3c0, text "Direction", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransitionDuration**: r1c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutLoop**: r4c1 span 1x2
      - `QCheckBox` **checkBoxLoop**: layoutDirection RightToLeft
      - spacer **horizontalSpacerLoop2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelTransition**: r0c0, text "Transition", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTween**: r2c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelFrm1**: r1c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelLoop**: r4c0, text "Loop", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxTransitionDuration**: r1c1, policy Expanding/Fixed, maximum 999
    - `QComboBox` **comboBoxTween**: r2c1 span 1x2, policy Expanding/Fixed

## Tab order (explicit)

1. `comboBoxTransition`
2. `spinBoxTransitionDuration`
3. `comboBoxTween`
4. `comboBoxDirection`
5. `checkBoxLoop`
6. `checkBoxUseAuto`
7. `checkBoxTriggerOnNext`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorAudioWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- checkBoxLoop.stateChanged(int) -> InspectorAudioWidget.loopChanged(int)
- comboBoxTransition.currentTextChanged(QString) -> InspectorAudioWidget.transitionChanged(QString)
- comboBoxDirection.currentTextChanged(QString) -> InspectorAudioWidget.directionChanged(QString)
- comboBoxTween.currentTextChanged(QString) -> InspectorAudioWidget.tweenChanged(QString)
- checkBoxUseAuto.stateChanged(int) -> InspectorAudioWidget.useAutoChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorAudioWidget.triggerOnNextChanged(int)
- spinBoxTransitionDuration.valueChanged(int) -> InspectorAudioWidget.transitionDurationChanged(int)
