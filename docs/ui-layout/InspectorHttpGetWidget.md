# InspectorHttpGetWidget

Source: `src/Widgets/Inspector/InspectorHttpGetWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x480
- Minimum size: 0x480

## Layout tree

- `QWidget` **InspectorHttpGetWidget**: geom 0,0 300x480, min 0x480, policy Preferred/MinimumExpanding
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QToolButton` **toolButtonRemoveHttpData**: r4c0, min 33x22, max 33x22, font {"weight": "75", "bold": "true"}
    - `QLabel` **labelUrl**: r0c0, text "URL", alignment AlignRight|AlignTrailing|AlignVCenter
    - spacer **verticalSpacerDataTop**: r2c0, hint 20x23, orientation Vertical, sizeType QSizePolicy::Fixed
    - spacer **verticalSpacerDataBottom**: r5c0, hint 20x40, orientation Vertical, sizeType QSizePolicy::MinimumExpanding
    - `QLineEdit` **lineEditUrl**: r0c1
    - `QToolButton` **toolButtonAddHttpData**: r3c0, min 33x22, max 33x22, font {"weight": "75", "bold": "true"}
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r1c0 span 1x2
      - `QLabel` **labelTriggerOnNext**: text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `HttpDataTreeBaseWidget` **treeWidgetHttpData**: r2c1 span 4x1, showDropIndicator False, dragEnabled True, dragDropMode QAbstractItemView::DropOnly, alternatingRowColors True, rootIsDecorated False, headerDefaultSectionSize 87, headerShowSortIndicator False, columns ["Key", "Value"]

## Tab order (explicit)

1. `lineEditUrl`
2. `checkBoxTriggerOnNext`
3. `treeWidgetHttpData`
4. `toolButtonAddHttpData`
5. `toolButtonRemoveHttpData`

## Tooltips

| Widget | Tooltip |
|---|---|
| `toolButtonRemoveHttpData` | Remove device |
| `toolButtonAddHttpData` | Add new device |

## Overrides in code (`InspectorHttpGetWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
26: this->treeWidgetHttpData->setColumnWidth(1, 87);
```

## Designer connections

- toolButtonAddHttpData.clicked() -> InspectorHttpGetWidget.addRow()
- toolButtonRemoveHttpData.clicked() -> InspectorHttpGetWidget.removeRow()
- treeWidgetHttpData.itemDoubleClicked(QTreeWidgetItem*,int) -> InspectorHttpGetWidget.itemDoubleClicked(QTreeWidgetItem*,int)
- treeWidgetHttpData.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*) -> InspectorHttpGetWidget.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorHttpGetWidget.triggerOnNextChanged(int)
- lineEditUrl.textChanged(QString) -> InspectorHttpGetWidget.urlChanged(QString)
