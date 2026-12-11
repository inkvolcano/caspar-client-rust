# caspar-widgets: differences from the C++ client

The controls follow the style sheets of `src/Widgets/Stylesheets/<Theme>/`
(read by `caspar-ui::theme::controls`) and the Qt widgets' behaviour. Where
they differ:

- **Light draws the arrows, chevrons and tick in its text colour.** The
  original's images (`ArrowUp.png`, `ArrowDown.png`, `CheckboxChecked.png`)
  are near white, and Light's fields and indicators are white, so as the
  sheet says they would not show. No C++ build has ever shown this: the
  CMake builds leave Light's style sheets out (known issue 51), so Light is
  unstyled Fusion there. <!-- difference: widgets/light-draws-arrows-chevrons-tick-text -->
- **Disabled controls are faded by egui** (the whole control drawn at reduced
  opacity) rather than drawn in `QWidget:disabled`'s text colour. The
  indicator, field and button backgrounds do go transparent, as the sheets'
  `:disabled` rules say. <!-- difference: widgets/disabled-controls-faded-egui -->
- **Combo boxes with lists of their own content** (`ComboBox::show_ui`: the
  clock time zones, the stream presets, layout presets, the Sheets template
  and placeholder pickers) open like `QComboBox` (on the press, Space, F4,
  Alt+Down; never Enter) but take no arrow keys, type-ahead or wheel while
  closed, and their list is egui's, below the box. Every combo box over a
  plain list of entries (`ComboBox::show_index`: Settings, Server Config,
  Inspector, Sheets, Log viewer, Presenter, As-Run, Simple Mode) does all of
  it as Qt does (`combo_keys`, replayed against Qt in `tests/behaviour.rs`). <!-- difference: widgets/combo-boxes-do-not-change-their -->
- **The combo list is drawn by the port**: its rows are the text height plus
  2 px, its scroll bar a plain track and handle, and it scrolls three rows a
  notch. Where it goes, how many rows it shows (ten below the box on
  Windows; all of them over the box, the current row on it, elsewhere) and
  how it takes keys and the mouse are Qt's. <!-- difference: widgets/combo-list-drawn-by-port -->
- **Only changes are reported** from a combo box (`currentIndexChanged`).
  Picking the current entry again is Qt's `activated` alone, which the
  original connects in a few Settings rows (loudness preset, listen address,
  the generic setting combos) and the Inspector's watch and NDI boxes; there
  it writes the value the row already has, so nothing differs. Where
  `activated` does more (Simple Mode's group chooser makes its key the
  current row), the box is drawn with `ComboBox::show_index_activated`,
  which reports it as Qt does. <!-- difference: widgets/only-changes-reported -->
- **Gradient fills have square corners** (Curve and Light buttons, 2 px
  radius in the sheet). <!-- difference: widgets/gradient-fills-have-square-corners -->
- **With macOS natural scrolling on, the wheel moves a slider the other
  way.** `QAbstractSlider::wheelEvent` undoes the system's natural-scrolling
  flip (`QWheelEvent::inverted()`), so a slider moves with the finger's
  physical direction; winit hands egui the flipped delta without saying it
  was flipped. Other systems have no such setting. <!-- difference: widgets/slider-wheel-natural-scrolling-macos -->
- **Focus is a ring around the control** in the selection colour; Qt's
  Fusion draws its own focus frame. <!-- difference: widgets/focus-ring-around-control -->

## Method parity

Combo and check boxes: `QComboBox::keyPressEvent`, `wheelEvent`, `showPopup`
(placement) and `QComboBoxPrivateContainer::eventFilter` (Enter, Esc, F4,
Alt+Down, the mouse release rules) = `combo_keys::{closed_key, open_key,
wheel, ComboModel}`; `QAbstractItemView::keyboardSearch` =
`combo_keys::KeyboardSearch`; `QAbstractButton::keyPressEvent`/
`keyReleaseEvent` and `QCheckBox::nextCheckState` = `check_box::{CheckModel,
CheckState::next}`. `tests/behaviour.rs` replays every combo and check box
session of oracle/widget_behaviour/build.sh (real Qt 6.4 widgets in the
Windows and Fusion styles with the Flat style sheets).


Spin boxes edit through `qtcompat::spin` (`SpinConfig`, `SpinEdit`), a port
of `QAbstractSpinBox`/`QSpinBox`/`QDoubleSpinBox` and their validator:
`validateAndInterpret` = `SpinConfig::validate`, `fixup` = `SpinConfig::fixup`,
`stepBy` = `SpinEdit::step_by`, `wheelEvent` = `SpinEdit::wheel`,
`keyPressEvent` (Up/Down/Page Up/Page Down, Ctrl) = `SpinEdit::key_step`,
`interpretText`/`editingFinished` = `SpinEdit::interpret`/`enter`/`focus_out`,
`textFromValue` = `SpinConfig::text_from_value`, `setSpecialValueText` =
`SpinBox::special_value_text`. Numbers are shown and read in the system
locale (`set_number_locale`, `qtcompat::locale`), as `QLocale()` does.
`tests/spin_oracle.rs` replays real `QSpinBox` sessions under nine locales
(oracle/number_fields/build.sh); they match keystroke for keystroke.
