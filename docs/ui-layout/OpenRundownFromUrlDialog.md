# OpenRundownFromUrlDialog

Source: `src/Widgets/Rundown/OpenRundownFromUrlDialog.ui`

## Window

- Root class: `QDialog`
- Default size (Designer geometry): 679x521
- Window title: "Open Rundown from repository"

## Layout tree

- `QDialog` **OpenRundownFromUrlDialog**: geom 0,0 679x521, windowTitle "Open Rundown from repository"
  - `QGridLayout` **gridLayout**
    - `QTreeWidget` **treeWidgetRundowns**: r0c0 span 1x2, rootIsDecorated False, uniformRowHeights True, headerDefaultSectionSize 350, headerShowSortIndicator False, columns ["Icon", "Name", "Description", "Url"]
    - spacer **horizontalSpacer**: r1c0, hint 40x20, orientation Horizontal
    - `QPushButton` **pushButtonOk**: r1c1, focusPolicy NoFocus, text "&OK", shortcut "Alt+O"

## Tab order (document order)

1. `treeWidgetRundowns`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`OpenRundownFromUrlDialog.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
23: this->treeWidgetRundowns->setColumnWidth(0, 25);
24: this->treeWidgetRundowns->setColumnHidden(2, true);
25: this->treeWidgetRundowns->setColumnHidden(3, true);
```

## Designer connections

- pushButtonOk.clicked() -> OpenRundownFromUrlDialog.accept()
- treeWidgetRundowns.itemDoubleClicked(QTreeWidgetItem*,int) -> OpenRundownFromUrlDialog.itemDoubleClicked(QTreeWidgetItem*,int)
