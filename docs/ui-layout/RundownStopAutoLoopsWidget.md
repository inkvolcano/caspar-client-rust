# RundownStopAutoLoopsWidget

Source: `src/Widgets/Rundown/RundownStopAutoLoopsWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 678x36

## Layout tree

- `QWidget` **RundownStopAutoLoopsWidget**: geom 0,0 678x36
  - `QHBoxLayout` **horizontalLayout**: margin 0, spacing 0
    - `QFrame` **frameItem**: min 0x36, policy Preferred/Fixed
      - `QLabel` **labelIcon**: geom 22,2 32x32, pixmap :/Graphics/Images/Clear.png, scaledContents True
      - `QLabel` **labelLabel**: geom 62,2 5000x16
      - `QLabel` **labelColor**: geom 0,0 18x36
      - `QLabel` **labelGroupColor**: geom 0,0 6x36
    - `QFrame` **frameStatus**: min 8x0, max 8x∞
      - `QLabel` **labelActiveColor**: geom 0,0 8x36, min 8x36, max 8x36

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`RundownStopAutoLoopsWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
86: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::COMPACT_ITEM_HEIGHT);
87: this->labelIcon->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
91: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::DEFAULT_ITEM_HEIGHT);
92: this->labelIcon->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
```
