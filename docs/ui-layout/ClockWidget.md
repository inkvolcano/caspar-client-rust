# ClockWidget

Source: `src/Widgets/ClockWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 200x58

## Layout tree

- `QWidget` **ClockWidget**: geom 0,0 200x58
  - `QVBoxLayout` **verticalLayoutOuter**: leftMargin 0, topMargin 1, rightMargin 0, bottomMargin 0, spacing 0
    - `QTabWidget` **tabWidgetClock**: currentIndex 0
      - `QWidget` **tabClock**: title "Clock"
        - `QVBoxLayout` **verticalLayoutTab**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `QWidget` **widgetClockContent**

## Tab order (document order)

1. `tabWidgetClock`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`ClockWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
31: lcd->setGeometry(x, y, w, h);
42: colon->setGeometry(x, y, w, h);
70: frame->setFixedSize(FRAME_W, FRAME_H);
145: card1->setSpacing(0);
146: card1->setContentsMargins(0, 0, 0, 0);
151: card1->addWidget(this->zoneLabel1);
157: card1->addWidget(this->clockFrame1, 0, Qt::AlignCenter);
163: this->divider->setFixedWidth(1);
168: card2->setSpacing(0);
169: card2->setContentsMargins(0, 0, 0, 0);
174: card2->addWidget(this->zoneLabel2);
180: card2->addWidget(this->clockFrame2, 0, Qt::AlignCenter);
212: layout->setContentsMargins(1, 0, 1, 0);
213: layout->setSpacing(0);
214: layout->addWidget(this->card1Widget, 0, Qt::AlignCenter);
215: layout->addWidget(this->card2Widget, 0, Qt::AlignCenter);
222: layout->setContentsMargins(1, 0, 1, 0);
223: layout->setSpacing(0);
224: layout->addWidget(this->card1Widget, 1);
225: layout->addWidget(this->divider);
226: layout->addWidget(this->card2Widget, 1);
239: this->setFixedHeight(expandedHeight());
306: this->menuButton->setFixedSize(22, 22);
309: this->tabWidgetClock->setCornerWidget(this->menuButton);
351: this->setFixedHeight(Panel::COMPACT_CLOCK_HEIGHT);
```
