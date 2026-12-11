//! A panel's ≡ menu in its dock tab bar.
//!
//! In the original every panel is a `QTabWidget` whose one tab carries the
//! title, with the ≡ button at the right end of the tab row
//! (`setCornerWidget`). In the Rust window the dock draws the title tab, so a
//! panel must not draw a title of its own. The contract:
//!
//! * the shell draws each tab body inside [`in_tab`], naming the tab bar
//!   above it;
//! * a panel draws its header with [`panel_header`] (title and ≡), or, where
//!   its header row holds more than the title, asks [`corner_menu`] first and
//!   draws its own row only when that returns `None`.
//!
//! Under a dock tab only the ≡ is drawn, in the bar's corner; drawn on its
//! own (examples, tests, a dialog), the panel keeps a title row.

use egui::{Rect, Response, Ui};

fn tab_bar_id() -> egui::Id {
    egui::Id::unique("caspar-widgets/tab-bar")
}

/// The size of the corner button (`toolButton...Dropdown`, 22 x 22).
pub const MENU_BUTTON: f32 = 22.0;

/// Draws a panel that sits under a dock tab whose bar is `bar` (screen
/// rect). While `add` runs, [`panel_header`] and [`corner_menu`] put the
/// panel's ≡ in the bar's right-hand corner. An empty `bar` (a panel the
/// dock gives a bare box, such as one with a tab widget of its own) is no
/// tab: the panel draws its own header.
pub fn in_tab<R>(ui: &mut Ui, bar: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    let previous = ui.ctx().data(|d| d.get_temp::<Rect>(tab_bar_id()));
    ui.ctx().data_mut(|d| {
        if bar.height() > 0.0 && bar.width() > 0.0 {
            d.insert_temp(tab_bar_id(), bar);
        } else {
            d.remove::<Rect>(tab_bar_id());
        }
    });
    let result = add(ui);
    ui.ctx().data_mut(|d| match previous {
        Some(rect) => {
            d.insert_temp(tab_bar_id(), rect);
        }
        None => d.remove::<Rect>(tab_bar_id()),
    });
    result
}

/// The tab bar the panel being drawn sits under, if it is in one.
pub fn tab_bar(ui: &Ui) -> Option<Rect> {
    ui.ctx().data(|d| d.get_temp::<Rect>(tab_bar_id()))
}

/// Gives a menu's popup its look. caspar-common's `qt_chrome::install` sets
/// it to `menu::config` (QMenu's look; this crate sits below caspar-common);
/// without it the ≡ menus keep egui's popup.
pub type MenuConfig = fn(&egui::Context) -> egui::containers::menu::MenuConfig;

fn menu_config_id() -> egui::Id {
    egui::Id::unique("caspar_widgets::tab_menu::menu_config")
}

/// Has every ≡ menu drawn by [`menu_button`] take its look from `config`.
pub fn install_menu_config(ctx: &egui::Context, config: MenuConfig) {
    ctx.data_mut(|d| d.insert_temp(menu_config_id(), config));
}

/// The ≡ menu button: a 22 px button with the three bars painted (egui's
/// fonts have no U+2261), named "Menu" for screen readers.
pub fn menu_button<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> Response {
    let button = egui::Button::new("").min_size(egui::vec2(MENU_BUTTON, MENU_BUTTON));
    let mut menu = egui::containers::menu::MenuButton::from_button(button);
    if let Some(config) = ui.ctx().data(|d| d.get_temp::<MenuConfig>(menu_config_id())) {
        menu = menu.config(config(ui.ctx()));
    }
    let response = menu
        .ui(ui, add_contents)
        .0
        .accessible_name("Menu");
    let colour = ui.style().interact(&response).fg_stroke.color;
    let r = response.rect.shrink(5.0);
    let (c, u) = (r.center(), r.width().min(r.height()) / 2.0);
    let stroke = egui::Stroke::new((u * 0.22).max(1.0), colour);
    for dy in [-0.45, 0.0, 0.45] {
        ui.painter().line_segment(
            [
                egui::pos2(c.x - u * 0.7, c.y + dy * u),
                egui::pos2(c.x + u * 0.7, c.y + dy * u),
            ],
            stroke,
        );
    }
    response
}

/// Under a dock tab, draws the ≡ in the tab bar's right-hand corner and
/// returns its response; otherwise draws nothing and returns `None`, and the
/// panel draws its own header row.
pub fn corner_menu<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> Option<Response> {
    let bar = tab_bar(ui)?;
    // Right-aligned, centred on the bar and a pixel lower, as the corner
    // widget is (the C++ ≡ is at y 28 on a 27..49 bar in Flat, 29 on
    // Curve's 27..51; tools/visual/geometry, item 407).
    let rect = Rect::from_min_size(
        egui::pos2(
            bar.right() - MENU_BUTTON,
            bar.center().y - MENU_BUTTON / 2.0 + 1.0,
        ),
        egui::vec2(MENU_BUTTON, MENU_BUTTON),
    );
    let mut corner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    corner.set_clip_rect(rect);
    Some(menu_button(&mut corner, add_contents))
}

/// A panel's header: under a dock tab only the ≡, in the tab bar's corner;
/// drawn on its own, a row with `title` and the ≡.
pub fn panel_header<R>(
    ui: &mut Ui,
    title: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Response {
    let mut add = Some(add_contents);
    if tab_bar(ui).is_some() {
        if let Some(response) = corner_menu(ui, |ui| add.take().map(|f| f(ui))) {
            return response;
        }
    }
    let add = add.take().expect("the menu was not drawn in the corner");
    ui.horizontal(|ui| {
        ui.strong(title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            menu_button(ui, add)
        })
        .inner
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(f: impl FnMut(&mut Ui)) {
        let ctx = egui::Context::default();
        let mut f = f;
        crate::test_frame(&ctx, egui::RawInput::default(), |ui| f(ui));
    }

    #[test]
    fn header_on_its_own_has_a_title_row() {
        run(|ui| {
            let top = ui.cursor().top();
            let r = panel_header(ui, "Clock", |_| ());
            assert!(r.rect.top() >= top);
            assert!(ui.cursor().top() > top, "a row was laid out");
        });
    }

    #[test]
    fn header_under_a_tab_sits_in_the_bar_corner_and_takes_no_row() {
        run(|ui| {
            let bar = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(300.0, 24.0));
            let top = ui.cursor().top();
            in_tab(ui, bar, |ui| {
                let r = panel_header(ui, "Clock", |_| ());
                assert_eq!(r.rect.right(), 300.0);
                assert_eq!(r.rect.center().y, 13.0, "a pixel under the bar's centre");
                assert_eq!(ui.cursor().top(), top, "no row was laid out");
            });
            assert!(tab_bar(ui).is_none(), "the bar is forgotten after the tab");
        });
    }

    #[test]
    fn an_empty_bar_is_no_tab() {
        run(|ui| {
            let bar = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::Vec2::ZERO);
            in_tab(ui, bar, |ui| assert!(tab_bar(ui).is_none()));
        });
    }

    #[test]
    fn corner_menu_is_none_outside_a_tab() {
        run(|ui| assert!(corner_menu(ui, |_| ()).is_none()));
    }
}
