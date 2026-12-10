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
- **A spin box's typed text that is out of range is kept until the field
  loses focus**, then the value is shown again; Qt's validator refuses such
  keystrokes outright. The value only ever changes to a number in range. <!-- difference: widgets/spin-box-s-typed-text-out -->
- **Gradient fills have square corners** (Curve and Light buttons, 2 px
  radius in the sheet). <!-- difference: widgets/gradient-fills-have-square-corners -->
- **Focus is a ring around the control** in the selection colour; Qt's
  Fusion draws its own focus frame. <!-- difference: widgets/focus-ring-around-control -->

## Method parity

`QAbstractSpinBox::stepBy`, `wheelEvent`, `keyPressEvent` = `spin_box.rs`
(`stepped`, the wheel and key handling in `SpinBox::ui`);
`QSpinBox::textFromValue`/`valueFromText` = `format_value`/`parse_value`;
`setSpecialValueText` = `SpinBox::special_value_text`.
