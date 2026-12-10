# InspectorPrintWidget

Source: `src/Widgets/Inspector/InspectorPrintWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x55

## Layout tree

- `QWidget` **InspectorPrintWidget**: geom 0,0 300x55, policy Expanding/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLineEdit` **lineEditOutput**: r0c1
    - `QLabel` **labelOutput**: r0c0, text "Output", alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (explicit)

1. `lineEditOutput`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorPrintWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.

## Designer connections

- labelOutput.linkActivated(QString) -> InspectorPrintWidget.resetOutput(QString)
- lineEditOutput.textChanged(QString) -> InspectorPrintWidget.outputChanged(QString)
