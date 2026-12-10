# RundownWidget

Source: `src/Widgets/Rundown/RundownWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 1000x500

## Layout tree

- `QWidget` **RundownWidget**: geom 0,0 1000x500
  - `QVBoxLayout` **verticalLayout**: leftMargin 0, topMargin 1, rightMargin 0, bottomMargin 0, spacing 0
    - `QTabWidget` **tabWidgetRundown**: tabsClosable True

## Tab order (document order)

1. `tabWidgetRundown`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`RundownWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
53: this->verticalLayout->removeWidget(this->tabWidgetRundown);
54: this->splitterRundown->addWidget(this->tabWidgetRundown);
55: this->verticalLayout->addWidget(this->splitterRundown, 1); // stretch=1: splitter takes all remaining space
67: int index = this->tabWidgetRundown->addTab(widget, Rundown::DEFAULT_NAME);
335: cornerButton->setFixedSize(22, 22);
338: tabWidget->setCornerWidget(cornerButton);
635: this->splitterRundown->addWidget(this->tabWidgetRundownSecondary);
650: int newIndex = this->tabWidgetRundownSecondary->addTab(widget, icon, text);
659: int index = this->tabWidgetRundownSecondary->addTab(newWidget, Rundown::DEFAULT_NAME);
692: int newIndex = this->tabWidgetRundown->addTab(widget, icon, text);
738: box.setWindowTitle("Close Rundown");
744: box.buttons().at(0)->setFocusPolicy(Qt::NoFocus);
746: box.buttons().at(1)->setFocusPolicy(Qt::NoFocus);
748: box.buttons().at(2)->setFocusPolicy(Qt::NoFocus);
844: int newIndex = targetPane->addTab(widget, icon, text);
968: box.setWindowTitle("Quit Application");
974: box.buttons().at(0)->setFocusPolicy(Qt::NoFocus);
976: box.buttons().at(1)->setFocusPolicy(Qt::NoFocus);
978: box.buttons().at(2)->setFocusPolicy(Qt::NoFocus);
1023: int index = this->focusedTabWidget->addTab(widget, Rundown::DEFAULT_NAME);
1143: int index = this->focusedTabWidget->addTab(widget, Rundown::DEFAULT_NAME);
1176: int index = this->focusedTabWidget->addTab(widget, Rundown::DEFAULT_NAME);
1482: this->searchBar->setFixedHeight(26);
1483: this->searchBar->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
1486: layout->setContentsMargins(4, 2, 4, 2);
1487: layout->setSpacing(4);
1490: this->searchLineEdit->setPlaceholderText("Find in all rundowns...");
1491: this->searchLineEdit->setClearButtonEnabled(true);
1492: this->searchLineEdit->setFixedHeight(20);
1495: this->searchPrevButton->setFixedSize(28, 20);
1497: this->searchNextButton->setFixedSize(28, 20);
1500: this->searchCountLabel->setFixedSize(70, 20);
1503: layout->addWidget(this->searchLineEdit, 1);
1504: layout->addWidget(this->searchPrevButton);
1505: layout->addWidget(this->searchNextButton);
1506: layout->addWidget(this->searchCountLabel);
1509: this->verticalLayout->insertWidget(0, this->searchBar, 0);
```
