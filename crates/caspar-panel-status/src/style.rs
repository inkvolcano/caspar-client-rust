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

/// The ≡ menu button in a panel's corner.
pub fn menu_button<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    let button = egui::Button::new("").min_size(egui::vec2(22.0, 22.0));
    let response = egui::containers::menu::MenuButton::from_button(button)
        .config(caspar_common::menu::config(ui.ctx()))
        .ui(ui, add_contents)
        .0
        // The icon is painted, so the button has no text to read out.
        .accessible_name("Menu");
    let colour = ui.style().interact(&response).fg_stroke.color;
    crate::icons::paint(
        ui.painter(),
        response.rect.shrink(5.0),
        crate::icons::Icon::Menu,
        colour,
    );
    response
}

fn tab_bar_id() -> egui::Id {
    egui::Id::unique("caspar-panel-status/tab-bar")
}

/// Draws a panel that sits under a dock tab whose bar is `bar` (screen
/// rect). While `add` runs, [`panel_header`] puts the panel's ≡ in the bar's
/// right-hand corner instead of on a title row of its own, as the original's
/// `QTabWidget::setCornerWidget` does: the tab already names the panel.
pub fn in_tab<R>(ui: &mut egui::Ui, bar: egui::Rect, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let previous = ui.ctx().data(|d| d.get_temp::<egui::Rect>(tab_bar_id()));
    ui.ctx().data_mut(|d| d.insert_temp(tab_bar_id(), bar));
    let result = add(ui);
    ui.ctx().data_mut(|d| match previous {
        Some(rect) => {
            d.insert_temp(tab_bar_id(), rect);
        }
        None => d.remove::<egui::Rect>(tab_bar_id()),
    });
    result
}

/// A panel's header: under a dock tab ([`in_tab`]) only the ≡, in the tab
/// bar's corner; drawn on its own, a row with `title` and the ≡.
pub fn panel_header<R>(
    ui: &mut egui::Ui,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::Response {
    match ui.ctx().data(|d| d.get_temp::<egui::Rect>(tab_bar_id())) {
        Some(bar) => {
            // The corner widget is 22x22, right-aligned, centred on the bar
            // and a pixel lower (the C++ ≡ is at y 28 on a 27..49 bar in
            // Flat, 29 on Curve's 27..51; tools/visual/geometry, item 407).
            let rect = egui::Rect::from_min_size(
                egui::pos2(bar.right() - 22.0, bar.center().y - 10.0),
                egui::vec2(22.0, 22.0),
            );
            let mut corner = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            corner.set_clip_rect(rect);
            menu_button(&mut corner, add_contents)
        }
        None => {
            ui.horizontal(|ui| {
                ui.strong(title);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    menu_button(ui, add_contents)
                })
                .inner
            })
            .inner
        }
    }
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
