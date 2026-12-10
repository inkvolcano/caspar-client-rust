# RundownFileRecorderWidget

Source: `src/Widgets/Rundown/RundownFileRecorderWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 1125x36

## Layout tree

- `QWidget` **RundownFileRecorderWidget**: geom 0,0 1125x36
  - `QHBoxLayout` **horizontalLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
    - `QFrame` **frameItem**: min 0x36, policy Preferred/Fixed
      - `QLabel` **labelIcon**: geom 22,2 32x32, pixmap :/Graphics/Images/FileRecorder.png, scaledContents True
      - `QLabel` **labelLabel**: geom 62,2 5000x16, text "File Recorder"
      - `QLabel` **labelColor**: geom 0,0 18x36
      - `QLabel` **labelGroupColor**: geom 0,0 6x36
      - `QLabel` **labelDevice**: geom 62,19 75x16
      - `QLabel` **labelChannel**: geom 0,0 0x0
      - `QLabel` **labelDelay**: geom 185,19 55x16
      - `QLabel` **labelRemoteTriggerId**: geom 245,19 70x16
    - `QFrame` **frameStatus**: min 305x0, max 109x∞
      - `QLabel` **labelGpiConnected**: geom 229,2 32x32, min 32x32, max 32x32, lineWidth 0, pixmap :/Graphics/Images/GpiConnected.png, scaledContents True
      - `QLabel` **labelDisconnected**: geom 261,2 32x32, min 32x32, max 32x32, pixmap :/Graphics/Images/Disconnected.png, scaledContents True
      - `QLabel` **labelActiveColor**: geom 297,0 8x36, min 8x36, max 8x36
      - `OscTimeWidget` **widgetOscTime**: geom 3,3 220x31

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`RundownFileRecorderWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
172: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::COMPACT_ITEM_HEIGHT);
173: this->labelIcon->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
174: this->labelGpiConnected->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
175: this->labelDisconnected->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
179: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::DEFAULT_ITEM_HEIGHT);
180: this->labelIcon->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
181: this->labelGpiConnected->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
182: this->labelDisconnected->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
```
