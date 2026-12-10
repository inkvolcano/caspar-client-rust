# InspectorClearOutputWidget

Source: `src/Widgets/Inspector/InspectorClearOutputWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x79

## Layout tree

- `QWidget` **InspectorClearOutputWidget**: geom 0,0 300x79, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelClearChannel**: r0c0, text "Clear Channel", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelTriggerOnNext**: r1c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutClearChannel**: r0c1
      - `QCheckBox` **checkBoxClearChannel**: layoutDirection RightToLeft
      - spacer **horizontalSpacerClearChannel2**: hint 40x20, orientation Horizontal
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r1c1
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal

## Tab order (explicit)

1. `checkBoxClearChannel`
2. `checkBoxTriggerOnNext`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorClearOutputWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- labelClearChannel.linkActivated(QString) -> InspectorClearOutputWidget.resetClearChannel(QString)
- checkBoxClearChannel.stateChanged(int) -> InspectorClearOutputWidget.clearChannelChanged(int)
- labelTriggerOnNext.linkActivated(QString) -> InspectorClearOutputWidget.resetTriggerOnNext(QString)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorClearOutputWidget.triggerOnNextChanged(int)
