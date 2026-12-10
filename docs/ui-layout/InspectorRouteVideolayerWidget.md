# InspectorRouteVideolayerWidget

Source: `src/Widgets/Inspector/InspectorRouteVideolayerWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x112

## Layout tree

- `QWidget` **InspectorRouteVideolayerWidget**: geom 0,0 300x112, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelVideolayerField**: r1c0, text "Video layer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxVideolayer**: r1c1, policy Expanding/Fixed, minimum 1
    - `QSpinBox` **spinBoxChannel**: r0c1, policy Expanding/Fixed, minimum 1
    - `QLabel` **labelChannelField**: r0c0, text "Channel", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QLabel` **labelOutputDelay**: r2c0, text "Output delay", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutOutputDelay**: r2c1
      - `QSpinBox` **spinBoxOutputDelay**: policy Expanding/Fixed, maximum 999
      - `QLabel` **labelFrm**: text "frm", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `spinBoxChannel`
2. `spinBoxVideolayer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorRouteVideolayerWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- spinBoxChannel.valueChanged(int) -> InspectorRouteVideolayerWidget.channelChanged(int)
- spinBoxVideolayer.valueChanged(int) -> InspectorRouteVideolayerWidget.videolayerChanged(int)
- spinBoxOutputDelay.valueChanged(int) -> InspectorRouteVideolayerWidget.outputDelayChanged(int)
