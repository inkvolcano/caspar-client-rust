# PerformancePanelWidget

Source: `src/Widgets/PerformancePanelWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x130

## Layout tree

- `QWidget` **PerformancePanelWidget**: geom 0,0 300x130
  - `QVBoxLayout` **verticalLayoutOuter**: leftMargin 0, topMargin 1, rightMargin 0, bottomMargin 0, spacing 0, stretch 0
    - `QTabWidget` **tabWidgetPerformance**: focusPolicy NoFocus, currentIndex 0
      - `QWidget` **tabPerformance**: title "Performance"
        - `QVBoxLayout` **verticalLayoutTab**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `QWidget` **contentWidget**: policy Expanding/Expanding

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`PerformancePanelWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
39: this->setFixedHeight(Panel::DEFAULT_PERFORMANCE_HEIGHT);
43: this->gridLayout->setContentsMargins(8, 4, 8, 4);
54: this->gridLayout->addWidget(headerCpu, 0, 1);
59: this->gridLayout->addWidget(headerMem, 0, 2);
65: this->gridLayout->addWidget(nameLabel, row, 0);
69: this->gridLayout->addWidget(cpuLabel, row, 1);
73: this->gridLayout->addWidget(memLabel, row, 2);
95: this->sheetsBoxLayout->setContentsMargins(0, 2, 0, 0);
96: this->sheetsBoxLayout->setSpacing(2);
98: this->gridLayout->addWidget(this->sheetsBox, 4, 0, 1, 3);
141: this->menuButton->setFixedSize(22, 22);
144: this->tabWidgetPerformance->setCornerWidget(this->menuButton);
174: rowLayout->setContentsMargins(0, 0, 0, 0);
175: rowLayout->setSpacing(6);
179: entry.nameLabel->setMinimumWidth(52);
180: rowLayout->addWidget(entry.nameLabel, 0);
186: entry.meter->setFixedHeight(6);
187: rowLayout->addWidget(entry.meter, 1);
191: rowLayout->addWidget(entry.valueLabel, 0);
193: this->sheetsBoxLayout->addWidget(entry.row);
249: entry.row->setToolTip(tooltip);
500: this->setFixedHeight(Panel::COMPACT_PERFORMANCE_HEIGHT);
502: this->setFixedHeight(Panel::DEFAULT_PERFORMANCE_HEIGHT);
```
