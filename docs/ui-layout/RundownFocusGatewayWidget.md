# RundownFocusGatewayWidget

Source: `src/Widgets/Rundown/RundownFocusGatewayWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 678x36

## Layout tree

- `QWidget` **RundownFocusGatewayWidget**: geom 0,0 678x36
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

## Overrides in code (`RundownFocusGatewayWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
53: this->buttonLayout->setContentsMargins(0, 0, 0, 2);
54: this->buttonLayout->setSpacing(2);
159: returnBtn->setFixedHeight(BUTTON_HEIGHT);
165: this->buttonLayout->addWidget(returnBtn);
179: btn->setFixedHeight(BUTTON_HEIGHT);
186: this->buttonLayout->addWidget(btn);
192: this->buttonContainer->setGeometry(62, BASE_HEIGHT, this->frameItem->width() - 70, buttonCount * (BUTTON_HEIGHT + BUTTON_SPACING));
195: this->setFixedHeight(newHeight);
196: this->frameItem->setMinimumHeight(newHeight);
197: this->labelActiveColor->setFixedHeight(newHeight);
198: this->labelColor->setFixedHeight(newHeight);
265: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::COMPACT_ITEM_HEIGHT);
266: this->labelIcon->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
270: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::DEFAULT_ITEM_HEIGHT);
271: this->labelIcon->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
```
