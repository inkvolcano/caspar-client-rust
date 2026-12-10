# LibraryWidget

Source: `src/Widgets/Library/LibraryWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x600
- Minimum size: 290x0

## Layout tree

- `QWidget` **LibraryWidget**: geom 0,0 300x600, min 290x0, contextMenuPolicy CustomContextMenu
  - `QGridLayout` **gridLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 10
    - `DeviceFilterWidget` **widgetDeviceFilter**: r1c1, min 139x0, policy Fixed/Preferred
    - spacer **horizontalSpacerRight**: r1c2, hint 0x20, orientation Horizontal
    - `QLineEdit` **lineEditFilter**: r1c0, min 139x0, policy Fixed/Fixed, placeholderText "Filter the Library", clearButtonEnabled True
    - `QToolBox` **toolBoxLibrary**: r0c0 span 1x3, contextMenuPolicy CustomContextMenu, tabSpacing 0
      - `QWidget` **pageTools**: geom 0,0 300x390, label "Tools"
        - `QVBoxLayout` **verticalLayout_8**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `ToolTreeBaseWidget` **treeWidgetTool**: contextMenuPolicy CustomContextMenu, showDropIndicator False, dragEnabled True, dragDropMode QAbstractItemView::DragOnly, defaultDropAction CopyAction, selectionMode QAbstractItemView::ExtendedSelection, verticalScrollMode QAbstractItemView::ScrollPerPixel, uniformRowHeights True, animated True, expandsOnDoubleClick False, headerVisible False, columns ["Name", "Id", "Label", "DeviceName", "Type", "ThumbnailId"]
      - `QWidget` **pageAudio**: geom 0,0 300x390, label "Audio"
        - `QVBoxLayout` **verticalLayout_4**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0
          - `AudioTreeBaseWidget` **treeWidgetAudio**: contextMenuPolicy CustomContextMenu, showDropIndicator False, dragEnabled True, dragDropMode QAbstractItemView::DragOnly, selectionMode QAbstractItemView::ExtendedSelection, rootIsDecorated False, uniformRowHeights True, headerVisible False, columns ["Name", "Id", "Label", "DeviceName", "Type", "ThumbnailId", "Timecode"]
      - `QWidget` **pageStill**: geom 0,0 300x390, label "Images"
        - `QVBoxLayout` **verticalLayout_2**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0
          - `ImageTreeBaseWidget` **treeWidgetImage**: contextMenuPolicy CustomContextMenu, showDropIndicator False, dragEnabled True, dragDropMode QAbstractItemView::DragOnly, selectionMode QAbstractItemView::ExtendedSelection, rootIsDecorated False, uniformRowHeights True, headerVisible False, columns ["Name", "Id", "Label", "DeviceName", "Type", "ThumbnailId", "Timecode"]
      - `QWidget` **pageTemplate**: geom 0,0 300x390, label "Templates"
        - `QVBoxLayout` **verticalLayout_3**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `TemplateTreeBaseWidget` **treeWidgetTemplate**: contextMenuPolicy CustomContextMenu, showDropIndicator False, dragEnabled True, dragDropMode QAbstractItemView::DragOnly, selectionMode QAbstractItemView::ExtendedSelection, selectionBehavior QAbstractItemView::SelectItems, rootIsDecorated False, uniformRowHeights True, headerVisible False, columns ["Name", "Id", "Label", "DeviceName", "Type", "ThumbnailId", "Timecode"]
      - `QWidget` **pageMovie**: geom 0,0 300x390, label "Videos"
        - `QVBoxLayout` **verticalLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0
          - `VideoTreeBaseWidget` **treeWidgetVideo**: contextMenuPolicy CustomContextMenu, showDropIndicator False, dragEnabled True, dragDropMode QAbstractItemView::DragOnly, selectionMode QAbstractItemView::ExtendedSelection, rootIsDecorated False, uniformRowHeights True, headerVisible False, headerStretchLastSection False, columns ["Name", "Id", "Label", "DeviceName", "Type", "ThumbnailId", "Timecode"]
      - `QWidget` **pageData**: geom 0,0 300x390, label "Stored Data"
        - `QVBoxLayout` **verticalLayout_6**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0
          - `DataTreeBaseWidget` **treeWidgetData**: contextMenuPolicy CustomContextMenu, showDropIndicator False, dragEnabled True, dragDropMode QAbstractItemView::DragOnly, rootIsDecorated False, uniformRowHeights True, headerVisible False, columns ["Name", "Id", "Label", "DeviceName", "Type", "ThumbnailId", "Timecode"]
      - `QWidget` **pagePreset**: geom 0,0 300x390, label "Presets"
        - `QVBoxLayout` **verticalLayout_7**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `PresetTreeBaseWidget` **treeWidgetPreset**: contextMenuPolicy CustomContextMenu, showDropIndicator False, rootIsDecorated False, uniformRowHeights True, headerVisible False, columns ["Name", "Id", "Value"]

## Tab order (explicit)

1. `treeWidgetTool`
2. `lineEditFilter`
3. `treeWidgetAudio`
4. `treeWidgetImage`
5. `treeWidgetTemplate`
6. `treeWidgetVideo`
7. `treeWidgetData`
8. `treeWidgetPreset`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`LibraryWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
59: this->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
66: page->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
70: this->gridLayout->removeWidget(this->toolBoxLibrary);
71: this->gridLayout->removeWidget(this->lineEditFilter);
72: this->gridLayout->removeWidget(this->widgetDeviceFilter);
76: this->gridLayout->removeItem(spacer);
81: this->tabWidgetLibrary->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
83: this->toolBoxLibrary->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
86: tabPage->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
88: tabLayout->setContentsMargins(0, 0, 0, 0);
89: tabLayout->setSpacing(0);
92: channelRow->setContentsMargins(2, 2, 2, 2);
93: channelRow->setSpacing(4);
96: channelRow->addWidget(labelDefault);
101: spinCh->setFixedSize(45, 22);
103: channelRow->addWidget(labelCh);
104: channelRow->addWidget(spinCh);
109: spinLayer->setFixedSize(50, 22);
111: channelRow->addWidget(labelLayer);
112: channelRow->addWidget(spinLayer);
113: channelRow->addStretch();
114: tabLayout->addLayout(channelRow);
116: tabLayout->addWidget(this->toolBoxLibrary, 1);
120: filterRow->setContentsMargins(0, 0, 0, 0);
121: filterRow->setSpacing(4);
122: this->lineEditFilter->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
123: filterRow->addWidget(this->lineEditFilter);
125: this->widgetDeviceFilter->setFixedSize(DEVICE_FILTER_WIDTH, 22);
129: deviceCombo->setGeometry(0, 0, DEVICE_FILTER_WIDTH, 22);
131: deviceLineEdit->setGeometry(4, 2, DEVICE_FILTER_WIDTH - 24, 19);
132: filterRow->addWidget(this->widgetDeviceFilter);
133: tabLayout->addLayout(filterRow);
135: this->tabWidgetLibrary->addTab(tabPage, "Library");
141: outerLayout->setContentsMargins(0, 0, 0, 0);
142: outerLayout->setSpacing(0);
143: outerLayout->addWidget(this->tabWidgetLibrary, 1);
154: this->menuButton->setFixedSize(22, 22);
157: this->tabWidgetLibrary->setCornerWidget(this->menuButton);
166: this->treeWidgetTool->setIndentation(10);
167: this->treeWidgetTool->setColumnHidden(1, true);
168: this->treeWidgetTool->setColumnHidden(2, true);
169: this->treeWidgetTool->setColumnHidden(3, true);
170: this->treeWidgetTool->setColumnHidden(4, true);
171: this->treeWidgetTool->setColumnHidden(5, true);
172: this->treeWidgetTool->setColumnHidden(6, true);
174: this->treeWidgetAudio->setColumnHidden(1, true);
175: this->treeWidgetAudio->setColumnHidden(2, true);
176: this->treeWidgetAudio->setColumnHidden(3, true);
177: this->treeWidgetAudio->setColumnHidden(4, true);
178: this->treeWidgetAudio->setColumnHidden(5, true);
179: this->treeWidgetAudio->setColumnHidden(6, true);
181: this->treeWidgetImage->setColumnHidden(1, true);
182: this->treeWidgetImage->setColumnHidden(2, true);
183: this->treeWidgetImage->setColumnHidden(3, true);
184: this->treeWidgetImage->setColumnHidden(4, true);
185: this->treeWidgetImage->setColumnHidden(5, true);
186: this->treeWidgetImage->setColumnHidden(6, true);
188: this->treeWidgetTemplate->setColumnHidden(1, true);
189: this->treeWidgetTemplate->setColumnHidden(2, true);
190: this->treeWidgetTemplate->setColumnHidden(3, true);
191: this->treeWidgetTemplate->setColumnHidden(4, true);
192: this->treeWidgetTemplate->setColumnHidden(5, true);
193: this->treeWidgetTemplate->setColumnHidden(6, true);
196: this->treeWidgetVideo->setColumnHidden(1, true);
197: this->treeWidgetVideo->setColumnHidden(2, true);
198: this->treeWidgetVideo->setColumnHidden(3, true);
199: this->treeWidgetVideo->setColumnHidden(4, true);
200: this->treeWidgetVideo->setColumnHidden(5, true);
201: this->treeWidgetVideo->setColumnWidth(6, 75);
203: this->treeWidgetData->setColumnHidden(1, true);
204: this->treeWidgetData->setColumnHidden(2, true);
205: this->treeWidgetData->setColumnHidden(3, true);
206: this->treeWidgetData->setColumnHidden(4, true);
207: this->treeWidgetData->setColumnHidden(5, true);
208: this->treeWidgetData->setColumnHidden(6, true);
210: this->treeWidgetPreset->setColumnHidden(1, true);
211: this->treeWidgetPreset->setColumnHidden(2, true);
696: this->comboBoxSort->setFocusPolicy(Qt::NoFocus);
697: this->comboBoxSort->setToolTip(
718: grid->addWidget(this->comboBoxSort, 1, 3);
948: widget->setToolTip(0, manifest.description.isEmpty()
1316: this->setFixedHeight(Panel::COMPACT_AUDIOLEVELS_HEIGHT);
```

## Designer connections

- treeWidgetTemplate.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*) -> LibraryWidget.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*)
- treeWidgetVideo.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*) -> LibraryWidget.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*)
- treeWidgetImage.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*) -> LibraryWidget.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*)
- treeWidgetAudio.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*) -> LibraryWidget.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*)
- treeWidgetData.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*) -> LibraryWidget.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*)
- treeWidgetTemplate.itemDoubleClicked(QTreeWidgetItem*,int) -> LibraryWidget.itemDoubleClicked(QTreeWidgetItem*,int)
- treeWidgetImage.itemDoubleClicked(QTreeWidgetItem*,int) -> LibraryWidget.itemDoubleClicked(QTreeWidgetItem*,int)
- treeWidgetAudio.itemDoubleClicked(QTreeWidgetItem*,int) -> LibraryWidget.itemDoubleClicked(QTreeWidgetItem*,int)
- treeWidgetVideo.itemDoubleClicked(QTreeWidgetItem*,int) -> LibraryWidget.itemDoubleClicked(QTreeWidgetItem*,int)
- treeWidgetPreset.itemDoubleClicked(QTreeWidgetItem*,int) -> LibraryWidget.itemDoubleClicked(QTreeWidgetItem*,int)
- treeWidgetTool.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*) -> LibraryWidget.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*)
- treeWidgetTool.itemDoubleClicked(QTreeWidgetItem*,int) -> LibraryWidget.itemDoubleClicked(QTreeWidgetItem*,int)
- treeWidgetTool.itemClicked(QTreeWidgetItem*,int) -> LibraryWidget.toggleExpandItem(QTreeWidgetItem*,int)
- treeWidgetData.itemDoubleClicked(QTreeWidgetItem*,int) -> LibraryWidget.itemDoubleClicked(QTreeWidgetItem*,int)
- treeWidgetPreset.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*) -> LibraryWidget.currentItemChanged(QTreeWidgetItem*,QTreeWidgetItem*)
- lineEditFilter.returnPressed() -> LibraryWidget.filterLibrary()
