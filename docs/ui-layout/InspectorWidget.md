# InspectorWidget

Source: `src/Widgets/Inspector/InspectorWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x600
- Minimum size: 290x0

## Layout tree

- `QWidget` **InspectorWidget**: geom 0,0 300x600, min 290x0, policy Preferred/Expanding
  - `QGridLayout` **gridLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
    - `QToolBox` **toolBox**: r0c0, policy Expanding/Preferred, tabSpacing 0
      - `QWidget` **pageInspector**: geom 0,0 300x533, policy Expanding/Preferred, label "Inspector"
        - `QVBoxLayout` **verticalLayout_2**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `QScrollArea` **scrollArea**: font {"weight": "50", "bold": "false"}, widgetResizable True
            - `QWidget` **scrollAreaWidgetContents**: geom 0,0 298x531
              - `QVBoxLayout` **verticalLayout_3**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
                - `QTreeWidget` **treeWidgetInspector**: focusPolicy NoFocus, selectionMode QAbstractItemView::NoSelection, verticalScrollMode QAbstractItemView::ScrollPerPixel, animated True, expandsOnDoubleClick False, headerVisible False, items ["Metadata", "Output", "Invoke", "Template", "Video", "Blend Mode", "Brightness", "Contrast", "Clipping", "Transform", "Grid", "Levels", "Opacity", "Saturation", "Volume", "DeckLink Input", "GPI Output", "Image Scroller", "File Recorder", "Mask", "Channel Snapshot", "Clear Output", "Group", "Solid Color", "Audio", "Image", "Custom Command", "Chroma Key", "OSC Output", "Playout Command", "Fade Out", "Free Transform", "Rotation", "Anchor Point", "Crop", "HTTP GET Request", "HTTP POST Request", "HTML Page", "Route Channel", "Route Video Layer", "Gateway"], columns [""]

## Tab order (explicit)

1. `scrollArea`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`InspectorWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
116: this->gridLayout->removeWidget(this->toolBox);
121: this->tabWidgetInspector->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
124: tabPage->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
126: tabLayout->setContentsMargins(0, 0, 0, 0);
127: tabLayout->setSpacing(0);
140: tabLayout->addWidget(multiBanner);
141: tabLayout->addWidget(this->scrollArea, 1);
142: this->tabWidgetInspector->addTab(tabPage, "Inspector");
148: outerLayout->setContentsMargins(0, 0, 0, 0);
149: outerLayout->setSpacing(0);
150: outerLayout->addWidget(this->tabWidgetInspector, 1);
161: this->menuButton->setFixedSize(22, 22);
164: this->tabWidgetInspector->setCornerWidget(this->menuButton);
169: this->treeWidgetInspector->setIndentation(0);
532: this->setFixedHeight(Panel::COMPACT_AUDIOLEVELS_HEIGHT);
```

## Designer connections

- treeWidgetInspector.itemClicked(QTreeWidgetItem*,int) -> InspectorWidget.toggleExpandItem(QTreeWidgetItem*,int)
