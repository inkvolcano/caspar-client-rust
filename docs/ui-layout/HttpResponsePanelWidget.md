# HttpResponsePanelWidget

Source: `src/Widgets/HttpResponsePanelWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 300x200

## Layout tree

- `QWidget` **HttpResponsePanelWidget**: geom 0,0 300x200
  - `QVBoxLayout` **verticalLayoutOuter**: leftMargin 0, topMargin 1, rightMargin 0, bottomMargin 0, spacing 0, stretch 0
    - `QTabWidget` **tabWidgetHttpLog**: focusPolicy NoFocus, currentIndex 0
      - `QWidget` **tabHttpLog**: title "Http Log"
        - `QVBoxLayout` **verticalLayoutTab**: leftMargin 0, topMargin 0, rightMargin 0, bottomMargin 0, spacing 0
          - `QPlainTextEdit` **plainTextEditLog**: readOnly True, maximumBlockCount 1000

## Tab order (document order)

1. `plainTextEditLog`

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`HttpResponsePanelWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
24: this->setFixedHeight(Panel::DEFAULT_HTTPLOG_HEIGHT);
61: this->menuButton->setFixedSize(22, 22);
64: this->tabWidgetHttpLog->setCornerWidget(this->menuButton);
131: this->setFixedHeight(Panel::COMPACT_HTTPLOG_HEIGHT);
133: this->setFixedHeight(Panel::DEFAULT_HTTPLOG_HEIGHT);
```
