# InspectorGpiOutputWidget

Source: `src/Widgets/Inspector/InspectorGpiOutputWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x84
- Window title: "Form"

## Layout tree

- `QWidget` **InspectorGpiOutputWidget**: geom 0,0 300x84, windowTitle "Form"
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelGpoPort**: r0c0, text "GPO Port", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r1c1
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QSpinBox` **spinBoxGpoPort**: r0c1, policy Expanding/Fixed, minimum 1, maximum 8
    - `QLabel` **labelTriggerOnNext**: r1c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `spinBoxGpoPort`
2. `checkBoxTriggerOnNext`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorGpiOutputWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- labelGpoPort.linkActivated(QString) -> InspectorGpiOutputWidget.resetGpoPort(QString)
- spinBoxGpoPort.valueChanged(int) -> InspectorGpiOutputWidget.gpoPortChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorGpiOutputWidget.triggerOnNextChanged(int)
