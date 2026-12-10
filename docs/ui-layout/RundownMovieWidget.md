# RundownMovieWidget

Source: `src/Widgets/Rundown/RundownMovieWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 1125x36

## Layout tree

- `QWidget` **RundownMovieWidget**: geom 0,0 1125x36
  - `QHBoxLayout` **horizontalLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
    - `QFrame` **frameItem**: min 0x36, policy Preferred/Fixed
      - `QLabel` **labelIcon**: geom 22,2 32x32, pixmap :/Graphics/Images/Movie.png, scaledContents True
      - `QLabel` **labelLabel**: geom 62,2 5000x16, text "Video"
      - `QLabel` **labelChannel**: geom 0,0 0x0
      - `QLabel` **labelVideolayer**: geom 140,19 40x16
      - `QLabel` **labelColor**: geom 0,0 18x36
      - `QLabel` **labelGroupColor**: geom 0,0 6x36
      - `QLabel` **labelDevice**: geom 62,19 75x16
      - `QLabel` **labelDelay**: geom 185,19 55x16
      - `QLabel` **labelLoopOverlay**: geom 22,1 32x32, pixmap :/Graphics/Images/LoopIconOverlay.png, scaledContents False, alignment AlignCenter
      - `QLabel` **labelDuration**: geom 245,19 70x16, alignment AlignRight|AlignTrailing|AlignVCenter
      - `QLabel` **labelRemoteTriggerId**: geom 320,19 70x16
    - `QFrame` **frameStatus**: min 399x0, max 399x∞
      - `QLabel` **labelGpiConnected**: geom 291,2 32x32, min 32x32, max 32x32, lineWidth 0, pixmap :/Graphics/Images/GpiConnected.png, scaledContents True
      - `QLabel` **labelDisconnected**: geom 355,2 32x32, min 32x32, max 32x32, pixmap :/Graphics/Images/Disconnected.png, scaledContents True
      - `QLabel` **labelActiveColor**: geom 391,0 8x36, min 8x36, max 8x36
      - `QLabel` **labelThumbnail**: geom 229,2 57x32, min 57x32, max 57x32, lineWidth 0, scaledContents True
      - `OscTimeWidget` **widgetOscTime**: geom 3,3 220x31
      - `QLabel` **labelAutoPlay**: geom 323,2 32x32, min 32x32, max 32x32, margin 0, lineWidth 0, pixmap :/Graphics/Images/AutoPlayItem.png, scaledContents True

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`RundownMovieWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
264: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::COMPACT_ITEM_HEIGHT);
265: this->labelIcon->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
266: this->labelLoopOverlay->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
267: this->labelGpiConnected->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
268: this->labelDisconnected->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
269: this->labelThumbnail->setFixedSize(Rundown::COMPACT_THUMBNAIL_WIDTH, Rundown::COMPACT_THUMBNAIL_HEIGHT);
270: this->labelAutoPlay->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
274: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::DEFAULT_ITEM_HEIGHT);
275: this->labelIcon->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
276: this->labelLoopOverlay->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
277: this->labelGpiConnected->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
278: this->labelDisconnected->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
279: this->labelThumbnail->setFixedSize(Rundown::DEFAULT_THUMBNAIL_WIDTH, Rundown::DEFAULT_THUMBNAIL_HEIGHT);
280: this->labelAutoPlay->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
351: this->labelThumbnail->setToolTip(QString("<img src=\"data:image/png;base64,%1 \"/>").arg(data));
1240: this->frozenBadge->setToolTip("The server's time for this clip has not moved for three seconds while it plays.");
```
