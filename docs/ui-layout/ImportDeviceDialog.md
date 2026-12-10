# ImportDeviceDialog

Source: `src/Widgets/ImportDeviceDialog.ui`

## Window

- Root class: `QDialog`
- Default size (Designer geometry): 680x520
- Window title: "Import CasparCG Servers"

## Layout tree

- `QDialog` **ImportDeviceDialog**: geom 0,0 680x520, windowTitle "Import CasparCG Servers"
  - `QGridLayout` **gridLayout**
    - `QPushButton` **pushButtonOk**: r1c1, focusPolicy NoFocus, text "&OK", shortcut "Alt+O"
    - `QTreeWidget` **treeWidgetDevice**: r0c0 span 1x2, alternatingRowColors True, selectionMode QAbstractItemView::ExtendedSelection, rootIsDecorated False, uniformRowHeights True, headerDefaultSectionSize 150, headerShowSortIndicator False, columns ["Icon", "Name", "Description"]
    - spacer **horizontalSpacer**: r1c0, hint 40x20, orientation Horizontal

## Tab order (document order)

1. `treeWidgetDevice`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`ImportDeviceDialog.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
20: this->treeWidgetDevice->setColumnWidth(0, 25);
```

## Designer connections

- pushButtonOk.clicked() -> ImportDeviceDialog.accept()
