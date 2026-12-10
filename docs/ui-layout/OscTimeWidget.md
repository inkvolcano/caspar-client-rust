# OscTimeWidget

Source: `src/Widgets/OscTimeWidget.ui`

## Window

- Root class: `QWidget`
- Default size (Designer geometry): 220x31

## Layout tree

- `QWidget` **OscTimeWidget**: geom 0,0 220x31, policy Expanding/Preferred
  - `QProgressBar` **progressBarOscTime**: geom 64,3 89x24, policy Expanding/Preferred, maximum 999999999, textVisible False, format %p%
  - `QLabel` **labelOscTime**: geom 68,5 81x20, alignment AlignCenter
  - `QLabel` **labelOscInTime**: geom 2,8 67x16, alignment AlignLeading|AlignLeft|AlignVCenter
  - `QLabel` **labelOscOutTime**: geom 151,8 67x16, alignment AlignRight|AlignTrailing|AlignVCenter

## Tab order (document order)

No focusable widgets.

## Tooltips

None in the .ui file (any tooltips are set in code).

## Overrides in code (`OscTimeWidget.cpp`)

Lines in the form's own .cpp that set sizes, margins, tooltips, tab order or
move widgets. Where they disagree with the tree above, the code wins at run time.

```cpp
31: this->labelOscTime->setGeometry(this->labelOscTime->geometry().x() + 2, this->labelOscTime->geometry().y() + 1,
33: this->labelOscInTime->setGeometry(this->labelOscInTime->geometry().x() - 2, this->labelOscInTime->geometry().y(),
35: this->labelOscOutTime->setGeometry(this->labelOscOutTime->geometry().x() + 2, this->labelOscOutTime->geometry().y(),
37: this->progressBarOscTime->setGeometry(this->progressBarOscTime->geometry().x(), this->progressBarOscTime->geometry().y(),
181: this->progressBarOscTime->setFixedHeight(Osc::COMPACT_PROGRESSBAR_HEIGHT);
202: this->progressBarOscTime->setFixedHeight(Osc::DEFAULT_PROGRESSBAR_HEIGHT);
```
