# LiveWidget

Source: `src/Widgets/LiveWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 396x228

## Layout tree

- `QWidget` **LiveWidget**: geom 0,0 396x228
  - `QVBoxLayout` **verticalLayout_2**: leftMargin 0, topMargin 1, rightMargin 0, bottomMargin 0, spacing 0, stretch 0
    - `QTabWidget` **tabWidgetLive**: focusPolicy NoFocus, currentIndex 0
      - `QWidget` **tabLive**: title "Live"
        - `QVBoxLayout` **verticalLayout**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `QLabel` **labelLiveSmall**: policy Expanding/Expanding, alignment AlignCenter

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`LiveWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
28: this->setFixedHeight(Panel::DEFAULT_LIVE_HEIGHT);
105: toolButtonLiveDropdown->setFixedSize(22, 22);
108: this->tabWidgetLive->setCornerWidget(toolButtonLiveDropdown);
325: this->setFixedHeight(Panel::COMPACT_LIVE_HEIGHT);
```
