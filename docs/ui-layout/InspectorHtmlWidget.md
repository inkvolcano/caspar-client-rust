# InspectorHtmlWidget

Source: `src/Widgets/Inspector/InspectorHtmlWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x240

## Layout tree

- `QWidget` **InspectorHtmlWidget**: geom 0,0 300x240, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r6c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QLineEdit` **lineEditUrl**: r0c1 span 1x2
    - `QComboBox` **comboBoxTween**: r3c1 span 1x2, policy Expanding/Fixed
    - `QComboBox` **comboBoxTransition**: r1c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelDirection**: r4c0, text "Direction", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTriggerOnNext**: r6c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransition**: r1c0, text "Transition", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelUseAuto**: r5c0, text "Use auto", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransitionDuration**: r2c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxTransitionDuration**: r2c1, policy Expanding/Fixed, maximum 999
    - `QComboBox` **comboBoxDirection**: r4c1 span 1x2, policy Expanding/Fixed
    - `QHBoxLayout` **horizontalLayoutUseAuto**: r5c1 span 1x2
      - `QCheckBox` **checkBoxUseAuto**: layoutDirection RightToLeft
      - spacer **horizontalSpacerUseAuto2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelUrl**: r0c0, text "URL", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTween**: r3c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelFrm1**: r2c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `lineEditUrl`
2. `comboBoxTransition`
3. `spinBoxTransitionDuration`
4. `comboBoxTween`
5. `comboBoxDirection`
6. `checkBoxUseAuto`
7. `checkBoxTriggerOnNext`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorHtmlWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- comboBoxTransition.currentTextChanged(QString) -> InspectorHtmlWidget.transitionChanged(QString)
- comboBoxDirection.currentTextChanged(QString) -> InspectorHtmlWidget.directionChanged(QString)
- comboBoxTween.currentTextChanged(QString) -> InspectorHtmlWidget.tweenChanged(QString)
- checkBoxUseAuto.stateChanged(int) -> InspectorHtmlWidget.useAutoChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorHtmlWidget.triggerOnNextChanged(int)
- spinBoxTransitionDuration.valueChanged(int) -> InspectorHtmlWidget.transitionDurationChanged(int)
- lineEditUrl.textChanged(QString) -> InspectorHtmlWidget.urlChanged(QString)
