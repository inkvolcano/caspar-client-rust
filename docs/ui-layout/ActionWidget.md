# ActionWidget

Source: `src/Widgets/Action/ActionWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 499x197

## Layout tree

- `QWidget` **ActionWidget**: geom 0,0 499x197, policy Expanding/Preferred
  - `QVBoxLayout` **verticalLayout**: margin 0, spacing 0
    - `QTabWidget` **tabWidgetAction**: currentIndex 0
      - `QWidget` **tab**: title "Actions"
        - `QVBoxLayout` **verticalLayout_2**: margin 0, spacing 0
          - `QListWidget` **listWidgetAction**: spacing 8, verticalScrollMode QAbstractItemView::ScrollPerPixel, horizontalScrollMode QAbstractItemView::ScrollPerPixel, movement QListView::Static, flow QListView::LeftToRight, isWrapping True, resizeMode QListView::Adjust, viewMode QListView::IconMode, selectionRectVisible False

## Tab order (document order)

1. `tabWidgetAction`
2. `listWidgetAction`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`ActionWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

None.
