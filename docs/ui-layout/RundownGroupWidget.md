# RundownGroupWidget

Source: `src/Widgets/Rundown/RundownGroupWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 925x36

## Layout tree

- `QWidget` **RundownGroupWidget**: geom 0,0 925x36
  - `QHBoxLayout` **horizontalLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
    - `QFrame` **frameItem**: min 0x36, policy Preferred/Minimum
      - `QLabel` **labelIcon**: geom 22,2 32x32, pixmap :/Graphics/Images/Group.png, scaledContents True
      - `QLabel` **labelLabel**: geom 62,2 5000x16, text "Group"
      - `QLabel` **labelColor**: geom 0,0 18x36
      - `QLabel` **labelGroupColor**: geom 17,34 54x2
      - `QLabel` **labelNoteField**: geom 470,1 271x35, margin 0, textFormat PlainText, alignment AlignLeading|AlignLeft|AlignTop, wordWrap True
      - `QLabel` **labelRemoteTriggerId**: geom 245,19 70x16
      - `QLabel` **labelDuration**: geom 0,0 0x0
    - `QFrame` **frameStatus**: min 142x0, max 142x∞
      - `QLabel` **labelGpiConnected**: geom 1,2 32x32, min 32x32, max 32x32, lineWidth 0, pixmap :/Graphics/Images/GpiConnected.png, scaledContents True
      - `QLabel` **labelActiveColor**: geom 134,0 8x36, min 8x36, max 8x36
      - `QLabel` **labelAutoPlay**: geom 65,2 32x32, min 32x32, max 32x32, margin 0, lineWidth 0, pixmap :/Graphics/Images/AutoPlayGroup.png, scaledContents True
      - `QLabel` **labelLoop**: geom 32,2 32x32, min 32x32, max 32x32, margin 0, lineWidth 0, pixmap :/Graphics/Images/LoopIconOverlay.png, scaledContents True

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`RundownGroupWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
54: this->labelTypeList->setGeometry(80 + RundownWidgetHelper::BADGE_SHIFT, 19, 130, 16);
186: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::COMPACT_ITEM_HEIGHT);
188: this->labelIcon->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
189: this->labelGpiConnected->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
190: this->labelAutoPlay->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
191: this->labelLoop->setFixedSize(Rundown::COMPACT_ICON_WIDTH, Rundown::COMPACT_ICON_HEIGHT);
195: this->labelColor->setFixedSize(RundownWidgetHelper::BADGE_WIDTH, Rundown::DEFAULT_ITEM_HEIGHT);
197: this->labelIcon->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
198: this->labelGpiConnected->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
199: this->labelAutoPlay->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
200: this->labelLoop->setFixedSize(Rundown::DEFAULT_ICON_WIDTH, Rundown::DEFAULT_ICON_HEIGHT);
476: this->labelLength->setGeometry(this->labelRemoteTriggerId->x() + this->labelRemoteTriggerId->width() + 8,
479: this->labelLength->setToolTip("How long this group runs: the items in it, or its own Duration when one is typed.");
804: this->setFixedHeight(neededHeight);
805: this->labelColor->setFixedHeight(neededHeight);
806: this->labelActiveColor->setFixedSize(this->labelActiveColor->width(), neededHeight);
812: this->labelTypeList->setGeometry(this->labelTypeList->x(), this->labelTypeList->y(),
```
