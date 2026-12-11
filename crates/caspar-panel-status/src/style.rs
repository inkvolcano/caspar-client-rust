//! Colours and sizes the original sets in style sheets, as egui values.

use egui::Color32;

/// A style sheet's `rgba(r, g, b, a)`: alpha is 0-255 and not premultiplied.
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

/// A green light.
pub const GREEN: Color32 = Color32::from_rgb(76, 175, 80);
/// An amber light.
pub const AMBER: Color32 = Color32::from_rgb(230, 160, 30);
/// A red light.
pub const RED: Color32 = Color32::from_rgb(198, 40, 40);
/// A grey light.
pub const GREY: Color32 = Color32::from_rgb(90, 90, 90);

/// A row's text colour.
pub const ROW_TEXT: Color32 = rgba(200, 200, 200, 200);
/// Dimmed text.
pub const DIM_TEXT: Color32 = rgba(150, 150, 150, 180);

/// The ≡ that opens every panel's menu.
pub const MENU_GLYPH: &str = "\u{2261}";

/// `Panel::` heights from Global.h.
pub mod panel {
    /// A collapsed panel's height.
    pub const COMPACT_HEIGHT: f32 = 25.0;
    /// The Clock panel's default height.
    pub const DEFAULT_CLOCK_HEIGHT: f32 = 58.0;
    /// The Performance panel's default height.
    pub const DEFAULT_PERFORMANCE_HEIGHT: f32 = 110.0;
    /// The HTTP log panel's default height.
    pub const DEFAULT_HTTPLOG_HEIGHT: f32 = 200.0;
}

/// A status light: a 12 px dot.
pub fn dot(ui: &mut egui::Ui, colour: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 6.0, colour);
    response
}

/// A small flat button like the original's 9-10 px style-sheet buttons.
pub fn small_button(
    text: impl Into<String>,
    fill: Color32,
    text_colour: Color32,
    size: f32,
) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(text.into())
            .size(size)
            .color(text_colour),
    )
    .fill(fill)
}

/// The ≡ menu button in a panel's corner ([`caspar_widgets::menu_button`]).
pub fn menu_button<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    caspar_widgets::menu_button(ui, add_contents)
}

/// Draws a panel under a dock tab whose bar is `bar`
/// ([`caspar_widgets::in_tab`]): [`panel_header`] then puts the ≡ in the
/// bar's corner, as the original's `QTabWidget::setCornerWidget` does.
pub fn in_tab<R>(ui: &mut egui::Ui, bar: egui::Rect, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    caspar_widgets::in_tab(ui, bar, add)
}

/// A panel's header ([`caspar_widgets::panel_header`]): under a dock tab
/// only the ≡, in the tab bar's corner; drawn on its own, a row with `title`
/// and the ≡.
pub fn panel_header<R>(
    ui: &mut egui::Ui,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    caspar_widgets::panel_header(ui, title, add_contents)
}

/// The family for a style sheet's `font-weight: bold`: the shell loads
/// Open Sans Bold as "OpenSans-Bold"; without it (a panel drawn on its own),
/// the plain face. egui's `RichText::strong` only brightens the colour.
pub fn bold_family(ctx: &egui::Context) -> egui::FontFamily {
    let bold = egui::FontFamily::Name("OpenSans-Bold".into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&bold)) {
        bold
    } else {
        egui::FontFamily::Proportional
    }
}
