# InspectorKeyerWidget

Source: `src/Widgets/Inspector/InspectorKeyerWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x51

## Layout tree

- `QWidget` **InspectorKeyerWidget**: geom 0,0 300x51, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelDefer**: r0c0, text "Defer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutDefer**: r0c1
      - `QCheckBox` **checkBoxDefer**: layoutDirection RightToLeft
      - spacer **horizontalSpacerDefer2**: hint 40x20, orientation Horizontal

## Tab order (explicit)

1. `checkBoxDefer`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorKeyerWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- labelDefer.linkActivated(QString) -> InspectorKeyerWidget.resetDefer(QString)
- checkBoxDefer.stateChanged(int) -> InspectorKeyerWidget.deferChanged(int)
