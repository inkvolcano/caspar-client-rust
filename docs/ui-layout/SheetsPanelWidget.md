# SheetsPanelWidget

Source: `src/Widgets/SheetsPanelWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 400x300

## Layout tree

- `QWidget` **SheetsPanelWidget**: geom 0,0 400x300
  - `QVBoxLayout` **verticalLayoutOuter**: leftMargin 0, topMargin 1, rightMargin 0, bottomMargin 0, spacing 0, stretch 0
    - `QTabWidget` **tabWidgetSheets**: focusPolicy NoFocus, currentIndex 0
      - `QWidget` **tabSheets**: title "Google Sheets"
        - `QVBoxLayout` **verticalLayoutTab**: leftMargin 2, topMargin 2, rightMargin 2, bottomMargin 2, spacing 2
          - `QHBoxLayout` **horizontalLayoutToolbar**: spacing 4
            - `QComboBox` **comboBoxProject**
            - `QComboBox` **comboBoxTab**
            - `QPushButton` **pushButtonRefresh**: max 28x22, text "↻", focusPolicy NoFocus
            - `QComboBox` **comboBoxPoll**: focusPolicy NoFocus
            - `QLabel` **labelStatus**: styleSheet "color: rgba(180, 180, 180, 180); font-size: 10px;"
            - spacer **horizontalSpacerToolbar**: hint 10x10, orientation Horizontal
          - `QWidget` **widgetStandalone**
            - `QHBoxLayout` **horizontalLayoutStandalone**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 4
          - `QTreeWidget` **treeWidgetData**: rootIsDecorated False, uniformRowHeights False, selectionMode QAbstractItemView::NoSelection, focusPolicy NoFocus

## Tab order (document order)

1. `comboBoxProject`
2. `comboBoxTab`

## Tooltips

| Widget | Tooltip |
|---|---|
| `comboBoxProject` | Project (folder with project.js in a device template path) |
| `comboBoxTab` | Sheet tab |
| `pushButtonRefresh` | Refresh sheet data |
| `comboBoxPoll` | Auto-refresh interval |

## Overrides in code (`SheetsPanelWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
95: this->setFixedHeight(Panel::DEFAULT_SHEETS_HEIGHT);
98: this->treeWidgetData->header()->setStretchLastSection(true);
149: this->menuButton->setFixedSize(22, 22);
152: this->tabWidgetSheets->setCornerWidget(this->menuButton);
581: this->treeWidgetData->setColumnHidden(col, hidden.contains(this->headers[col]));
596: layout->setContentsMargins(2, 1, 2, 1);
597: layout->setSpacing(3);
624: button->setFocusPolicy(Qt::NoFocus);
630: layout->addWidget(button);
633: layout->addStretch();
662: button->setFocusPolicy(Qt::NoFocus);
668: this->horizontalLayoutStandalone->addWidget(button);
670: this->horizontalLayoutStandalone->addStretch();
839: this->labelStatus->setToolTip(text); // full message hoverable when truncated
851: this->setFixedHeight(Panel::COMPACT_SHEETS_HEIGHT);
853: this->setFixedHeight(Panel::DEFAULT_SHEETS_HEIGHT);
```
