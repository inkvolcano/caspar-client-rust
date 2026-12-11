//! The controls every panel draws the way the original's style sheets draw
//! them, ported from the Qt widgets the C++ client styles in
//! `src/Widgets/Stylesheets/<Theme>/Default.css`:
//!
//! * [`SpinBox`]: `QSpinBox`/`QDoubleSpinBox`, with up/down arrow buttons,
//!   typing, the arrow and page keys and the wheel as Qt handles them.
//! * [`ComboBox`]: `QComboBox`, with the style sheet's chevron image, and
//!   its keys, type-ahead, wheel and list ([`combo_keys`]).
//! * [`Slider`]: `QSlider`, pressed, dragged, paged, keyed and wheeled as Qt
//!   moves it.
//! * [`CheckBox`]: `QCheckBox`, its 13 px indicator, tick image and the 22 px
//!   row pitch of the original's forms, and its keys ([`check_box`]).
//! * [`button`]: `QPushButton`, with the theme's gradient and padding.
//! * [`Slider`]: a horizontal `QSlider`: groove, filled sub-page and handle.
//! * [`tab_menu`]: a panel's ≡ menu at the right end of its dock tab bar,
//!   where the original's `QTabWidget::setCornerWidget` puts it.
//!
//! The look comes from a [`ControlStyle`] the shell builds from the theme's
//! style sheet and installs with [`set_style`]; a panel drawn on its own
//! (tests, examples) gets [`ControlStyle::flat`], the default theme.
//!
//! The crate depends on egui only, so every panel crate can use it; the shell
//! re-exports it as `caspar_ui::widgets`.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod button;
pub mod check_box;
mod combo_box;
pub mod combo_keys;
mod elide;
#[rustfmt::skip]
mod image_data;
mod images;
mod slider;
mod spin_box;
pub mod spin_menu;
mod style;
pub mod tab_menu;
mod wheel;

pub use button::{button, Button};
pub use check_box::{checkbox, CheckBox};
pub use combo_box::{
    combo_list_open, drops_below, editable_combo, install_scroll_bars, note_combo_list_open,
    set_combo_lists_drop_below, set_combo_wheel_steps, wheel_steps_combos, ComboBox, EditableCombo,
    ScrollBars,
};
pub use elide::{elide_right, elide_right_with, ELLIPSIS};
pub use slider::{Slider, SliderResponse};
pub use spin_box::{
    format_value, line_edit, line_edit_rect, number_locale, set_number_locale, spin_config, SpinBox,
};
pub use style::{
    control_text, set_style, style, Brush, ButtonStyle, ControlStyle, FieldStyle, IndicatorStyle,
    SliderStyle, SubButtonStyle,
};
pub use tab_menu::{
    corner_menu, in_tab, install_menu_config, menu_button, panel_header, MenuConfig,
};
pub use wheel::{set_frame_notches, take_wheel_claim, Notch, TOUCHPAD_POINTS_PER_NOTCH};

/// The height of a spin box or combo box: the style sheets' `min-height:
/// 20px` plus the 1 px border above and below.
pub const FIELD_HEIGHT: f32 = 22.0;

/// The distance from one check box row to the next in the original's forms.
pub const CHECK_PITCH: f32 = 22.0;

/// Runs one frame of `ctx` for a test, dropping the textures it made.
#[cfg(test)]
pub(crate) fn test_frame(ctx: &egui::Context, input: egui::RawInput, f: impl FnMut(&mut egui::Ui)) {
    let mut out = ctx.run_ui(input, f);
    out.textures_delta.clear();
}
