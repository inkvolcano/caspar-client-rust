//! The controls every panel draws the way the original's style sheets draw
//! them, ported from the Qt widgets the C++ client styles in
//! `src/Widgets/Stylesheets/<Theme>/Default.css`:
//!
//! * [`SpinBox`]: `QSpinBox`/`QDoubleSpinBox`, with up/down arrow buttons,
//!   typing, the arrow and page keys and the wheel as Qt handles them.
//! * [`ComboBox`]: `QComboBox`, with the style sheet's chevron image.
//! * [`CheckBox`]: `QCheckBox`, its 13 px indicator, tick image and the 22 px
//!   row pitch of the original's forms.
//! * [`button`]: `QPushButton`, with the theme's gradient and padding.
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
mod check_box;
mod combo_box;
#[rustfmt::skip]
mod image_data;
mod images;
mod spin_box;
pub mod spin_menu;
mod style;
pub mod tab_menu;

pub use button::{button, Button};
pub use check_box::{checkbox, CheckBox};
pub use combo_box::{editable_combo, ComboBox, EditableCombo};
pub use spin_box::SpinBox;
pub use style::{
    set_style, style, Brush, ButtonStyle, ControlStyle, FieldStyle, IndicatorStyle, SubButtonStyle,
};
pub use tab_menu::{corner_menu, in_tab, menu_button, panel_header};

/// How a control shows a scroll area of its own (a combo box's list): the
/// shell installs Qt's scroll bars here (`caspar_common::qt_chrome`, which
/// this crate cannot depend on). The closure must call `add` once.
pub type ScrollShow =
    dyn Fn(&mut egui::Ui, egui::ScrollArea, &mut dyn FnMut(&mut egui::Ui)) + Send + Sync;

fn scroll_show_id() -> egui::Id {
    egui::Id::unique("caspar-widgets/scroll-show")
}

/// Installs how controls show their scroll areas ([`ScrollShow`]).
pub fn set_scroll_show(ctx: &egui::Context, show: std::sync::Arc<ScrollShow>) {
    ctx.data_mut(|d| d.insert_temp(scroll_show_id(), show));
}

/// Shows `area` with the installed [`ScrollShow`], or egui's own bars.
pub(crate) fn show_scroll<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let hook = ui
        .ctx()
        .data(|d| d.get_temp::<std::sync::Arc<ScrollShow>>(scroll_show_id()));
    let mut add = Some(add);
    let mut out = None;
    let mut run = |ui: &mut egui::Ui| {
        if let Some(add) = add.take() {
            out = Some(add(ui));
        }
    };
    match hook {
        Some(show) => show(ui, area, &mut run),
        None => {
            area.show(ui, run);
        }
    }
    out
}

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
