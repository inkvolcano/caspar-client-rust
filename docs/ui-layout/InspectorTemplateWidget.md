# InspectorTemplateWidget

Source: `src/Widgets/Inspector/InspectorTemplateWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x480
- Minimum size: 0x0

## Layout tree

- `QWidget` **InspectorTemplateWidget**: geom 0,0 300x480, min 0x0, policy Preferred/Preferred
  - `QGridLayout` **gridLayout**: bottomMargin 20
    - `QLabel` **labelFlashlayerField**: r0c0, text "Flash layer", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QSpinBox` **spinBoxFlashlayer**: r0c1, policy Expanding/Fixed, maximum 99, value 0
    - `QLabel` **labelUseStoredData**: r1c0, text "Use stored data", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutLoop**: r1c1
      - `QCheckBox` **checkBoxUseStoredData**: layoutDirection RightToLeft
      - spacer **horizontalSpacerUseStoredData2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelUseUppercaseData**: r2c0, text "Use uppercase data", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutLoop_2**: r2c1
      - `QCheckBox` **checkBoxUseUppercaseData**: layoutDirection RightToLeft
      - spacer **horizontalSpacerUseUppercaseData2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelTriggerOnNext**: r3c0, text "Trigger on next", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutTriggerOnNext**: r3c1
      - `QCheckBox` **checkBoxTriggerOnNext**: layoutDirection RightToLeft
      - spacer **horizontalSpacerTriggerOnNext2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelSendAsJson**: r4c0, text "Send as JSON", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QHBoxLayout` **horizontalLayoutSendAsJson**: r4c1
      - `QCheckBox` **checkBoxSendAsJson**: layoutDirection RightToLeft
      - spacer **horizontalSpacerSendAsJsonxt2_2**: hint 40x20, orientation Horizontal
    - `QLabel` **labelNewlineBehavior**: r5c0, text "Newline behavior", alignment AlignRight|AlignTrailing|AlignVCenter
    - `QComboBox` **comboBoxNewlineBehavior**: r5c1, policy Expanding/Fixed
    - `QVBoxLayout` **verticalLayoutData**: r6c0 span 1x2, spacing 4
      - `QHBoxLayout` **horizontalLayoutDataButtons**
        - spacer **horizontalSpacerDataButtons**: hint 40x20, orientation Horizontal
        - `QToolButton` **toolButtonAddTemplateData**: min 40x20, max 40x20, font {"weight": "75", "bold": "true"}, styleSheet "QToolButton { background-color: rgba(50, 50, 50, 200); color: rgba(100, 100, ..."
        - `QToolButton` **toolButtonRemoveTemplateData**: min 40x20, max 40x20, font {"weight": "75", "bold": "true"}, styleSheet "QToolButton { background-color: rgba(50, 50, 50, 200); color: rgba(100, 100, ..."
      - `HttpDataTreeBaseWidget` **treeWidgetTemplateData**: showDropIndicator False, dragEnabled True, dragDropMode QAbstractItemView::DropOnly, alternatingRowColors True, rootIsDecorated False, headerDefaultSectionSize 44, headerShowSortIndicator False, columns ["Key", "Value"]
    - `QHBoxLayout` **horizontalLayoutImportRow**: r7c0 span 1x2, topMargin 4
      - `QPushButton` **toolButtonLoadDebugData**: min 0x24, max ∞x24, focusPolicy NoFocus, styleSheet "QPushButton { background-color: rgba(50, 50, 50, 200); color: rgba(100, 100, ...", text "Import Fields"
      - `QCheckBox` **checkBoxImportValues**: focusPolicy NoFocus, text "+ values", checked False
      - spacer **horizontalSpacerImportRow**: hint 40x20, orientation Horizontal

## Tab order (explicit)

1. `spinBoxFlashlayer`
2. `checkBoxUseStoredData`
3. `checkBoxUseUppercaseData`
4. `checkBoxTriggerOnNext`
5. `checkBoxSendAsJson`
6. `comboBoxNewlineBehavior`
7. `toolButtonAddTemplateData`
8. `toolButtonRemoveTemplateData`
9. `treeWidgetTemplateData`
10. `toolButtonLoadDebugData`
11. `checkBoxImportValues`

## Tooltips

| Widget | Tooltip |
|---|---|
| `toolButtonAddTemplateData` | Add new field |
| `toolButtonRemoveTemplateData` | Remove field |
| `toolButtonLoadDebugData` | Import field names (and optionally values) from window.debugData in the HTML template |
| `checkBoxImportValues` | When checked, import both keys and values. When unchecked, import only field names with empty values. |

## Overrides in code (`InspectorTemplateWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
68: apLayout->addWidget(this->checkBoxAutoPlay);
74: grid->addWidget(labelAutoPlay, newRow, 0);
75: grid->addLayout(apLayout, newRow, 1);
92: alLayout->addWidget(this->checkBoxAutoLoop);
93: alLayout->addWidget(this->spinBoxAutoLoopDelay, 1);
95: grid->addWidget(labelAutoLoop, newRow + 1, 0);
96: grid->addLayout(alLayout, newRow + 1, 1);
116: updateButton->setFixedHeight(20);
117: updateButton->setFocusPolicy(Qt::NoFocus);
118: updateButton->setToolTip("Send the template data below to the on-air template");
130: rowLayout->insertWidget(0, updateButton);
148: this->treeWidgetTemplateData->setColumnWidth(1, 44);
176: settingsGrid->setContentsMargins(this->gridLayout->contentsMargins());
205: settingsGrid->addLayout(item->layout(), row, cols.at(i), rowSpans.at(i), colSpans.at(i));
209: settingsGrid->addWidget(item->widget(), row, cols.at(i), rowSpans.at(i), colSpans.at(i));
268: tree->setFixedHeight(header + (rows * rowHeight) + (2 * tree->frameWidth()));
853: treeItem->setToolTip(0, field.label);
880: this->expectedBox->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
882: boxLayout->setContentsMargins(0, 4, 0, 0);
883: boxLayout->setSpacing(3);
889: headerRow->setSpacing(6);
893: headerRow->addWidget(this->expectedHeading, 0);
897: headerRow->addWidget(this->expectedStatus, 1);
903: headerRow->addWidget(this->expectedFreshness, 0);
906: this->buttonRefreshExpected->setFixedHeight(20);
907: this->buttonRefreshExpected->setFocusPolicy(Qt::NoFocus);
908: this->buttonRefreshExpected->setToolTip("Read the tab again now");
921: headerRow->addWidget(this->buttonRefreshExpected, 0);
923: boxLayout->addLayout(headerRow);
931: this->treeExpected->setFocusPolicy(Qt::NoFocus);
932: this->treeExpected->header()->setStretchLastSection(true);
933: boxLayout->addWidget(this->treeExpected);
937: this->gridLayout->addWidget(this->expectedBox, 8, 0, 1, 2, Qt::AlignTop);
986: this->expectedHeading->setToolTip(this->sheetConnection.countsSets()
1283: this->treeExpected->setFixedHeight(this->treeExpected->header()->sizeHint().height()
1306: this->expectedBox->setFixedHeight(layout->sizeHint().height());
1323: this->expectedFreshness->setToolTip(this->expectedOrigin.isCached()
1353: this->expectedFreshness->setToolTip(QString("Stored %1")
```

## Designer connections

- spinBoxFlashlayer.valueChanged(int) -> InspectorTemplateWidget.flashlayerChanged(int)
- toolButtonAddTemplateData.clicked() -> InspectorTemplateWidget.addRow()
- toolButtonRemoveTemplateData.clicked() -> InspectorTemplateWidget.removeRow()
- checkBoxUseStoredData.stateChanged(int) -> InspectorTemplateWidget.useStoredDataChanged(int)
- treeWidgetTemplateData.itemDoubleClicked(QTreeWidgetItem*,int) -> InspectorTemplateWidget.itemDoubleClicked(QTreeWidgetItem*,int)
- treeWidgetTemplateData.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*) -> InspectorTemplateWidget.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*)
- checkBoxUseUppercaseData.stateChanged(int) -> InspectorTemplateWidget.useUppercaseDataChanged(int)
- checkBoxTriggerOnNext.stateChanged(int) -> InspectorTemplateWidget.triggerOnNextChanged(int)
- toolButtonLoadDebugData.clicked() -> InspectorTemplateWidget.loadDebugData()
- checkBoxSendAsJson.stateChanged(int) -> InspectorTemplateWidget.sendAsJsonChanged(int)
- comboBoxNewlineBehavior.currentIndexChanged(int) -> InspectorTemplateWidget.newlineBehaviorChanged(int)
