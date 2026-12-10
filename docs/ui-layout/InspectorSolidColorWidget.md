# InspectorSolidColorWidget

Source: `src/Widgets/Inspector/InspectorSolidColorWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x240

## Layout tree

- `QWidget` **InspectorSolidColorWidget**: geom 0,0 300x240, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QSpinBox` **spinBoxTransitionDuration**: r2c1, policy Expanding/Fixed, maximum 999
    - `QLabel` **labelDirection**: r4c0, text "Direction", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QToolButton` **toolButtonColor**: r0c2, min 21x21, max 21x21
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r6c1 span 1x2
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelColor**: r0c0, text "Color", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r3c1 span 1x2, policy Expanding/Fixed
    - `QHBoxLayout` **horizontalLayoutUseAuto**: r5c1 span 1x2
      - `QCheckBox` **checkBoxUseAuto**: layoutDirection RightToLeft
      - spacer **horizontalSpacerUseAuto2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelTransitionDuration**: r2c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLineEdit` **lineEditColor**: r0c1
    - `QLabel` **labelFrm1**: r2c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTriggerOnNext**: r6c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTween**: r3c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelUseAuto**: r5c0, text "Use auto", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxDirection**: r4c1 span 1x2, policy Expanding/Fixed
    - `QComboBox` **comboBoxTransition**: r1c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelTransition**: r1c0, text "Transition", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `lineEditColor`
2. `toolButtonColor`
3. `comboBoxTransition`
4. `spinBoxTransitionDuration`
5. `comboBoxTween`
6. `comboBoxDirection`
7. `checkBoxUseAuto`
8. `checkBoxTriggerOnNext`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorSolidColorWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxTransitionDuration.valueChanged(int) -> InspectorSolidColorWidget.transitionDurationChanged(int)
- comboBoxTransition.currentTextChanged(QString) -> InspectorSolidColorWidget.transitionChanged(QString)
- comboBoxDirection.currentTextChanged(QString) -> InspectorSolidColorWidget.directionChanged(QString)
- comboBoxTween.currentTextChanged(QString) -> InspectorSolidColorWidget.tweenChanged(QString)
- checkBoxUseAuto.stateChanged(int) -> InspectorSolidColorWidget.useAutoChanged(int)
- toolButtonColor.clicked(bool) -> InspectorSolidColorWidget.colorDialogClicked()
- lineEditColor.textChanged(QString) -> InspectorSolidColorWidget.colorChanged(QString)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorSolidColorWidget.triggerOnNextChanged(int)
