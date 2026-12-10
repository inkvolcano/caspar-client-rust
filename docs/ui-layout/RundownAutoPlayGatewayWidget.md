# RundownAutoPlayGatewayWidget

Source: `src/Widgets/Rundown/RundownAutoPlayGatewayWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 678x36

## Layout tree

- `QWidget` **RundownAutoPlayGatewayWidget**: geom 0,0 678x36
  - `QHBoxLayout` **horizontalLayout**: margin 0, spacing 0
    - `QFrame` **frameItem**: min 0x36, policy Preferred/Fixed
      - `QLabel` **labelIcon**: geom 22,2 32x32, scaledContents True
      - `QLabel` **labelLabel**: geom 62,2 5000x16
      - `QLabel` **labelColor**: geom 0,0 18x36
      - `QLabel` **labelGroupColor**: geom 0,0 6x36
    - `QFrame` **frameStatus**: min 8x0, max 8x∞
      - `QLabel` **labelActiveColor**: geom 0,0 8x36, min 8x36, max 8x36

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`RundownAutoPlayGatewayWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
53: this->buttonLayout->setContentsMargins(0, 0, 0, 2);
54: this->buttonLayout->setSpacing(2);
160: returnBtn->setFixedHeight(BUTTON_HEIGHT);
166: this->buttonLayout->addWidget(returnBtn);
181: btn->setFixedHeight(BUTTON_HEIGHT);
188: this->buttonLayout->addWidget(btn);
194: this->buttonContainer->setGeometry(62, BASE_HEIGHT, this->frameItem->width() - 70, buttonCount * (BUTTON_HEIGHT + BUTTON_SPACING));
197: this->setFixedHeight(newHeight);
198: this->frameItem->setMinimumHeight(newHeight);
199: this->labelActiveColor->setFixedHeight(newHeight);
200: this->labelColor->setFixedHeight(newHeight);
267: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::COMPACT_ITEM_HEIGHT);
268: this->labelIcon->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
272: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::DEFAULT_ITEM_HEIGHT);
273: this->labelIcon->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
```
