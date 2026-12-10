# NdiPanelWidget

Source: `src/Widgets/NdiPanelWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 396x228

## Layout tree

- `QWidget` **NdiPanelWidget**: geom 0,0 396x228
  - `QVBoxLayout` **verticalLayoutOuter**: leftMargin 0, topMargin 1, rightMargin 0, bottomMargin 0, spacing 0, stretch 0
    - `QTabWidget` **tabWidgetNdi**: focusPolicy NoFocus, currentIndex 0
      - `QWidget` **tabNdi**: title "NDI"
        - `QVBoxLayout` **verticalLayoutTab**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `QWidget` **gridContainer**: policy Ignored/Ignored

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`NdiPanelWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
32: this->setSizePolicy(QSizePolicy::Ignored, this->sizePolicy().verticalPolicy());
34: this->setFixedHeight(Panel::DEFAULT_LIVE_HEIGHT);
43: this->gridLayout->setSpacing(2);
44: this->gridLayout->setContentsMargins(0, 0, 0, 0);
48: this->gridContainer->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
72: this->gridLayout->addWidget(errorLabel, 0, 0);
91: this->gridLayout->addWidget(errorLabel, 0, 0);
239: toolButton->setFixedSize(22, 22);
242: this->tabWidgetNdi->setCornerWidget(toolButton);
290: this->gridLayout->removeWidget(v);
375: gridLayout->addWidget(viewers[idx], r, c);
611: this->gridContainer->setFixedSize(qMax(gridW, 1), qMax(gridH, 1));
635: this->setFixedHeight(Panel::COMPACT_LIVE_HEIGHT);
```
