# InspectorDeckLinkInputWidget

Source: `src/Widgets/Inspector/InspectorDeckLinkInputWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x217

## Layout tree

- `QWidget` **InspectorDeckLinkInputWidget**: geom 0,0 300x217, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelFrm1**: r3c2, text "frm", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxFormat**: r1c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelTransitionDuration**: r3c0, text "Duration", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTween**: r4c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelDeviceField**: r0c0, text "Device", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTween**: r4c0, text "Tween", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxTransition**: r2c1 span 1x2, policy Expanding/Fixed
    - `QSpinBox` **spinBoxTransitionDuration**: r3c1, policy Expanding/Fixed, maximum 999
    - `QComboBox` **comboBoxDirection**: r5c1 span 1x2, policy Expanding/Fixed
    - `QLabel` **labelFormat**: r1c0, text "Format", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTransition**: r2c0, text "Transition", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelDirection**: r5c0, text "Direction", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxDevice**: r0c1 span 1x2, policy Expanding/Fixed, minimum 1

## Tab order (explicit)

1. `spinBoxDevice`
2. `comboBoxFormat`
3. `comboBoxTransition`
4. `spinBoxTransitionDuration`
5. `comboBoxTween`
6. `comboBoxDirection`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorDeckLinkInputWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxDevice.valueChanged(int) -> InspectorDeckLinkInputWidget.deviceChanged(int)
- comboBoxFormat.currentTextChanged(QString) -> InspectorDeckLinkInputWidget.formatChanged(QString)
- comboBoxTransition.currentTextChanged(QString) -> InspectorDeckLinkInputWidget.transitionChanged(QString)
- spinBoxTransitionDuration.valueChanged(int) -> InspectorDeckLinkInputWidget.transitionDurationChanged(int)
- comboBoxTween.currentTextChanged(QString) -> InspectorDeckLinkInputWidget.tweenChanged(QString)
- comboBoxDirection.currentTextChanged(QString) -> InspectorDeckLinkInputWidget.directionChanged(QString)
