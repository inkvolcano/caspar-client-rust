# InspectorRouteChannelWidget

Source: `src/Widgets/Inspector/InspectorRouteChannelWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x83

## Layout tree

- `QWidget` **InspectorRouteChannelWidget**: geom 0,0 300x83, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QSpinBox` **spinBoxChannel**: r0c1, policy Expanding/Fixed, minimum 1
    - `QLabel` **labelChannelField**: r0c0, text "Channel", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelOutputDelay**: r1c0, text "Output delay", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutOutputDelay**: r1c1
      - `QSpinBox` **spinBoxOutputDelay**: policy Expanding/Fixed, maximum 999
      - `QLabel` **labelFrm**: text "frm", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `spinBoxChannel`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorRouteChannelWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxChannel.valueChanged(int) -> InspectorRouteChannelWidget.channelChanged(int)
- spinBoxOutputDelay.valueChanged(int) -> InspectorRouteChannelWidget.outputDelayChanged(int)
