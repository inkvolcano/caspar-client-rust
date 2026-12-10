# LiveDialog

Source: `src/Widgets/LiveDialog.ui`

## Window

- Root class: `QDialog`
- Default size (Designer geometry): 1280x720
- Window title: "Live"

## Layout tree

- `QDialog` **LiveDialog**: geom 0,0 1280x720, windowTitle "Live"
  - `QVBoxLayout` **verticalLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
    - `QLabel` **labelLive**: scaledContents True, alignment AlignCenter

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`LiveDialog.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.
