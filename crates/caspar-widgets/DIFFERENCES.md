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
- **Combo boxes do not change their entry with the wheel or the arrow keys**
  while closed, as `QComboBox` does; the list opens on a click and on
  Space/Enter. Spin boxes do take the wheel and the keys, as `QSpinBox` does. <!-- difference: widgets/combo-boxes-do-not-change-their -->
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
