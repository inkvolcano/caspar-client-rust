# RundownRouteChannelWidget

Source: `src/Widgets/Rundown/RundownRouteChannelWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 825x36

## Layout tree

- `QWidget` **RundownRouteChannelWidget**: geom 0,0 825x36
  - `QHBoxLayout` **horizontalLayout**: margin 0, spacing 0
    - `QFrame` **frameItem**: min 0x36, policy Preferred/Fixed
      - `QLabel` **labelIcon**: geom 22,2 32x32, pixmap :/Graphics/Images/RouteChannel.png, scaledContents True
      - `QLabel` **labelLabel**: geom 62,2 5000x16, text "Route Channel"
      - `QLabel` **labelChannel**: geom 0,0 0x0
      - `QLabel` **labelVideolayer**: geom 140,19 40x16
      - `QLabel` **labelColor**: geom 0,0 18x36
      - `QLabel` **labelGroupColor**: geom 0,0 6x36
      - `QLabel` **labelDevice**: geom 62,19 75x16
      - `QLabel` **labelDelay**: geom 185,19 55x16
      - `QLabel` **labelRemoteTriggerId**: geom 245,19 70x16
    - `QFrame` **frameStatus**: min 77x0, max 77x∞
      - `QLabel` **labelGpiConnected**: geom 1,2 32x32, min 32x32, max 32x32, lineWidth 0, pixmap :/Graphics/Images/GpiConnected.png, scaledContents True
      - `QLabel` **labelDisconnected**: geom 32,2 32x32, min 32x32, max 32x32, pixmap :/Graphics/Images/Disconnected.png, scaledContents True
      - `QLabel` **labelActiveColor**: geom 69,0 8x36, min 8x36, max 8x36

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`RundownRouteChannelWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
142: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::COMPACT_ITEM_HEIGHT);
143: this->labelIcon->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
144: this->labelGpiConnected->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
145: this->labelDisconnected->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
149: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::DEFAULT_ITEM_HEIGHT);
150: this->labelIcon->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
151: this->labelGpiConnected->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
152: this->labelDisconnected->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
```
