# RundownTreeWidget

Source: `src/Widgets/Rundown/RundownTreeWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 744x497

## Layout tree

- `QWidget` **RundownTreeWidget**: geom 0,0 744x497
  - `QVBoxLayout` **verticalLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
    - `RundownTreeBaseWidget` **treeWidgetRundown**: contextMenuPolicy CustomContextMenu, showDropIndicator False, dragEnabled True, dragDropMode QAbstractItemView::DragDrop, alternatingRowColors True, selectionMode QAbstractItemView::ExtendedSelection, indentation 20, rootIsDecorated False, uniformRowHeights False, itemsExpandable True, headerVisible False, headerDefaultSectionSize 150, headerShowSortIndicator False, columns ["Item"]

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`RundownTreeWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
132: this->verticalLayout->addWidget(this->timingBar);
533: widget->setFixedHeight(Rundown::DEFAULT_ITEM_HEIGHT);
535: widget->setFixedHeight(Rundown::COMPACT_ITEM_HEIGHT);
544: widget->setFixedHeight(Rundown::DEFAULT_ITEM_HEIGHT);
546: widget->setFixedHeight(Rundown::COMPACT_ITEM_HEIGHT);
682: dynamic_cast<QWidget*>(w)->setFixedHeight(height);
768: dynamic_cast<QWidget*>(widget)->setFixedHeight(Rundown::COMPACT_ITEM_HEIGHT);
770: dynamic_cast<QWidget*>(widget)->setFixedHeight(Rundown::DEFAULT_ITEM_HEIGHT);
802: dynamic_cast<QWidget*>(widget)->setFixedHeight(compact ? Rundown::COMPACT_ITEM_HEIGHT : Rundown::DEFAULT_ITEM_HEIGHT);
2548: qw->setFixedHeight(h);
4006: dynamic_cast<QWidget*>(exitWidget)->setFixedHeight(height);
4066: dynamic_cast<QWidget*>(exitWidget)->setFixedHeight(height);
4120: dynamic_cast<QWidget*>(exitWidget)->setFixedHeight(height);
4174: dynamic_cast<QWidget*>(exitWidget)->setFixedHeight(height);
4558: button->setFocusPolicy(Qt::NoFocus);
4559: button->setFixedSize(extent, extent);
4560: button->setToolTip(bottom ? "Go to the bottom: select the last item (Ctrl+End)"
```

## Designer connections

- treeWidgetRundown.itemDoubleClicked(QTreeWidgetItem*,int) -> RundownTreeWidget.itemDoubleClicked(QTreeWidgetItem*,int)
- treeWidgetRundown.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*) -> RundownTreeWidget.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*)
- treeWidgetRundown.itemClicked(QTreeWidgetItem*,int) -> RundownTreeWidget.itemClicked(QTreeWidgetItem*,int)
- treeWidgetRundown.itemSelectionChanged() -> RundownTreeWidget.itemSelectionChanged()
