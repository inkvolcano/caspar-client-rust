//! The menu bar and its menus as the C++ client draws them under each theme.
//!
//! The numbers come from the C++ window itself (`tests/visual/window-chrome`,
//! Qt 6.4 on Linux, the three themes), not only from the stylesheets: Qt
//! leaves parts of the menu bar to the Fusion style, and those parts do not
//! follow the sheet. Light is the clearest case: its sheet asks for a pale blue
//! open title and a 248 grey menu, but Qt draws Fusion's highlight (#308cc6)
//! with white text and a white menu with a Fusion frame. Each value below says
//! where it was read.

use eframe::egui::{
    self, containers::menu::MenuButton, Color32, CornerRadius, InnerResponse, Margin, Rect,
    Response, RichText, Sense, Shape, Stroke, Style, Ui,
};

use super::{Palette, Theme};
use crate::color::ToColor32;

/// How the menu bar and the menus it opens look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuChrome {
    /// `QMenuBar { background-color }`.
    pub bar: Color32,
    /// The bar's height, its bottom line included: 22 px at the 12 px font
    /// in every theme (`min-height: 17px` plus the item's margins).
    pub bar_height: f32,
    /// The line in the bar's bottom row, if the theme draws one.
    pub bar_line: Option<Color32>,
    /// Left edge of the first title's highlight.
    pub bar_left: f32,
    /// Space either side of a title's text inside its highlight.
    pub title_padding: f32,
    /// Space between two titles' highlights.
    pub title_gap: f32,
    /// `QMenuBar::item { color }`.
    pub title: Color32,
    /// The open (or hovered) title: fill, text, a line under it (Flat's blue)
    /// and lines either side of it (Curve, Light).
    pub open_fill: Color32,
    /// Text of the open title.
    pub open_text: Color32,
    /// Flat's 1 px blue line under the open title.
    pub open_underline: Option<Color32>,
    /// The 1 px lines either side of the open title.
    pub open_sides: Option<Color32>,
    /// `QMenu { background-color }` as drawn.
    pub menu_fill: Color32,
    /// The menu's frame, if any.
    pub menu_border: Option<Color32>,
    /// `QMenu::item { color }`.
    pub menu_text: Color32,
    /// The highlighted entry (`QMenu::item:selected`).
    pub menu_selection: Color32,
    /// Text of the highlighted entry.
    pub menu_hover_text: Color32,
    /// An entry's height: `padding-top: 3px` + `padding-bottom: 4px` + the
    /// line, 24 px at the 12 px font.
    pub item_height: f32,
    /// `QMenu::item { padding-left }`: where an entry's text starts.
    pub item_padding: f32,
    /// Separator lines, top to bottom (one per pixel row).
    pub separator: &'static [Color32],
    /// Light draws an empty check box for every checkable entry (Fusion's
    /// indicator); Flat and Curve show only the tick of a checked one.
    pub indicator_box: bool,
}

const FLAT_SEPARATOR: [Color32; 1] = [Color32::from_rgb(45, 45, 45)];
// A sunken 2 px line: 40 over 69, read from the Curve File menu.
const CURVE_SEPARATOR: [Color32; 2] =
    [Color32::from_rgb(40, 40, 40), Color32::from_rgb(69, 69, 69)];
// A 195 line and a white row under it.
const LIGHT_SEPARATOR: [Color32; 2] = [Color32::from_rgb(195, 195, 195), Color32::WHITE];

impl MenuChrome {
    /// The menu chrome of `theme`, or one built from the high-contrast
    /// palette when that is in use.
    pub fn of(theme: Theme, palette: &Palette) -> MenuChrome {
        let c = |c: crate::color::Rgba| c.to_color32();
        let base = MenuChrome {
            bar: c(palette.window),
            bar_height: 22.0,
            bar_line: None,
            bar_left: 6.0,
            title_padding: 5.0,
            title_gap: 6.0,
            title: c(palette.text),
            open_fill: c(palette.menu_selection),
            open_text: c(palette.selected_text),
            open_underline: None,
            open_sides: None,
            menu_fill: c(palette.menu),
            menu_border: Some(c(palette.border)),
            menu_text: c(palette.text),
            menu_selection: c(palette.menu_selection),
            menu_hover_text: c(palette.text),
            item_height: 24.0,
            item_padding: 20.0,
            separator: &FLAT_SEPARATOR,
            indicator_box: false,
        };
        if palette.high_contrast {
            return MenuChrome {
                open_fill: c(palette.accent),
                ..base
            };
        }
        let chrome = match theme {
            // QMenuBar 45, items 190 and white when open on 35 with a blue
            // underline; QMenu 35 with no frame, 1 px separators in 45.
            Theme::Flat => MenuChrome {
                bar: Color32::from_rgb(45, 45, 45),
                title: Color32::from_rgb(190, 190, 190),
                open_fill: Color32::from_rgb(35, 35, 35),
                open_text: Color32::WHITE,
                open_underline: Some(Color32::from_rgb(70, 115, 195)),
                menu_fill: Color32::from_rgb(35, 35, 35),
                menu_border: None,
                menu_text: Color32::from_rgb(190, 190, 190),
                menu_selection: Color32::from_rgb(70, 115, 195).gamma_multiply(64.0 / 255.0),
                menu_hover_text: Color32::WHITE,
                separator: &FLAT_SEPARATOR,
                ..base
            },
            // QMenuBar 64 over a 42 line; the open title 60 between 42
            // lines; QMenu 60 framed in 42, 2 px sunken separators.
            Theme::Curve => MenuChrome {
                bar: Color32::from_rgb(64, 64, 64),
                bar_line: Some(Color32::from_rgb(42, 42, 42)),
                title: Color32::WHITE,
                open_fill: Color32::from_rgb(60, 60, 60),
                open_text: Color32::WHITE,
                open_sides: Some(Color32::from_rgb(42, 42, 42)),
                menu_fill: Color32::from_rgb(60, 60, 60),
                menu_border: Some(Color32::from_rgb(42, 42, 42)),
                menu_text: Color32::WHITE,
                menu_selection: Color32::from_rgb(80, 80, 80),
                menu_hover_text: Color32::WHITE,
                separator: &CURVE_SEPARATOR,
                ..base
            },
            // Fusion's: bar 239 over a 214 line, the open title in its
            // highlight with white text, a white menu framed in 171 with
            // 195 separators and a box beside every checkable entry.
            Theme::Light => MenuChrome {
                bar: Color32::from_rgb(239, 239, 239),
                bar_line: Some(Color32::from_rgb(214, 214, 214)),
                title: Color32::from_rgb(34, 34, 34),
                open_fill: Color32::from_rgb(48, 140, 198),
                open_text: Color32::WHITE,
                open_sides: None,
                menu_fill: Color32::WHITE,
                menu_border: Some(Color32::from_rgb(171, 171, 171)),
                menu_text: Color32::from_rgb(34, 34, 34),
                menu_selection: Color32::from_rgb(200, 220, 255),
                menu_hover_text: Color32::from_rgb(34, 34, 34),
                separator: &LIGHT_SEPARATOR,
                // Fusion's entries are a pixel taller.
                item_height: 25.0,
                indicator_box: true,
                ..base
            },
        };
        chrome.readable()
    }

    /// Fusion's highlight under Light's white title text is 3.6:1. As
    /// elsewhere since item 121, a fill that is too light for its text is
    /// darkened, keeping its hue, until the text meets WCAG AA (4.5:1).
    fn readable(mut self) -> MenuChrome {
        use caspar_common::contrast::{adjusted, ratio, AA_TEXT};
        let rgb = |c: Color32| [c.r(), c.g(), c.b(), 255u8];
        if ratio(rgb(self.open_text), rgb(self.open_fill)) < AA_TEXT {
            let [r, g, b, _] = adjusted(rgb(self.open_fill), rgb(self.open_text), AA_TEXT);
            self.open_fill = Color32::from_rgb(r, g, b);
        }
        self
    }
}

impl MenuChrome {
    /// The frame of the menu bar's panel: its fill, and the first title's
    /// highlight `bar_left` from the window's edge.
    pub fn bar_frame(&self) -> egui::Frame {
        egui::Frame::NONE.fill(self.bar).inner_margin(Margin {
            left: self.bar_left as i8,
            ..Margin::ZERO
        })
    }

    /// Draws the line under the bar, if any, in `rect`'s bottom row. Call it
    /// before the titles: an open title covers it, as in the original.
    pub fn paint_bar_line(&self, ui: &Ui, rect: Rect) {
        if let Some(line) = self.bar_line {
            let row = Rect::from_min_max(
                egui::pos2(rect.left(), rect.bottom() - 1.0),
                rect.right_bottom(),
            );
            ui.painter().rect_filled(row, CornerRadius::ZERO, line);
        }
    }

    /// The spacing of the bar's titles.
    pub fn apply_bar(&self, style: &mut Style) {
        style.spacing.item_spacing.x = self.title_gap;
        style.spacing.button_padding = egui::vec2(self.title_padding, 0.0);
        style.spacing.interact_size.y = self.bar_height;
    }

    /// One title of the bar and the menu it opens. `lit` is whether the
    /// title was open or hovered on the last frame (the text colour has to be
    /// chosen before the title is drawn); the returned flag is this frame's.
    /// The id is the title button's ([`crate::menu_keys`] focuses it).
    pub fn title<R>(
        &self,
        ui: &mut Ui,
        text: &str,
        lit: bool,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> (bool, Option<InnerResponse<R>>, egui::Id) {
        let behind = ui.painter().add(Shape::Noop);
        let colour = if lit { self.open_text } else { self.title };
        // A frame keeps `button_padding` either side of the text; its fill
        // and stroke are this chrome's, painted behind.
        // QMenuBar sizes a title by its text rounded up to whole pixels
        // (`QFontMetrics::size`), so the titles after it do not drift left
        // by the fractions (tools/visual/geometry, item 407).
        let font = egui::TextStyle::Button.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font, colour);
        // egui's frame keeps a 1 px stroke inside `button_padding` (even with
        // no stroke), so the text has `title_padding - 1` each side: 8 px in
        // all, as Qt's 4 px item margins.
        let width = crate::theme::qt_text_width(&galley) + 2.0 * (self.title_padding - 1.0);
        let button = egui::Button::new(RichText::new(text).color(colour))
            .frame(true)
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .min_size(egui::vec2(width, self.bar_height));
        let (response, inner): (Response, _) = MenuButton::from_button(button).ui(ui, |ui| {
            // The open menu reads as "File menu", not a bare "menu".
            crate::a11y::name_menu(ui, text);
            content(ui)
        });
        // A QMenuBar entry reads as a menu item ("File"), not a push button.
        crate::a11y::menu_role(ui.ctx(), response.id, egui::accesskit::Role::MenuItem, None);
        let now = inner.is_some() || response.hovered() || (lit && response.has_focus());
        if now {
            let r = response.rect;
            let mut shapes = vec![Shape::rect_filled(r, CornerRadius::ZERO, self.open_fill)];
            if let Some(line) = self.open_underline {
                let row =
                    Rect::from_min_max(egui::pos2(r.left(), r.bottom() - 1.0), r.right_bottom());
                shapes.push(Shape::rect_filled(row, CornerRadius::ZERO, line));
            }
            if let Some(side) = self.open_sides {
                for x in [r.left(), r.right() - 1.0] {
                    let col =
                        Rect::from_min_max(egui::pos2(x, r.top()), egui::pos2(x + 1.0, r.bottom()));
                    shapes.push(Shape::rect_filled(col, CornerRadius::ZERO, side));
                }
            }
            ui.painter().set(behind, Shape::Vec(shapes));
        }
        (now, inner, response.id)
    }

    /// The style of the menus the bar opens and their submenus.
    pub fn apply_menu(&self, style: &mut Style) {
        egui::containers::menu::menu_style(style);
        let v = &mut style.visuals;
        v.override_text_color = None;
        v.window_fill = self.menu_fill;
        v.window_stroke = self
            .menu_border
            .map_or(Stroke::NONE, |c| Stroke::new(1.0, c));
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.popup_shadow = egui::epaint::Shadow::NONE;
        v.widgets.noninteractive.fg_stroke.color = self.menu_text;
        v.widgets.inactive.fg_stroke.color = self.menu_text;
        for state in [
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            state.bg_fill = self.menu_selection;
            state.weak_bg_fill = self.menu_selection;
            state.bg_stroke = Stroke::NONE;
            state.corner_radius = CornerRadius::ZERO;
            state.expansion = 0.0;
            state.fg_stroke.color = self.menu_hover_text;
        }
        let sp = &mut style.spacing;
        sp.menu_margin = Margin::ZERO;
        sp.item_spacing.y = 0.0;
        sp.button_padding = egui::vec2(self.item_padding, 0.0);
        sp.interact_size.y = self.item_height;
    }

    /// A menu separator: the theme's lines across the menu, nothing more.
    pub fn separator(&self, ui: &mut Ui) {
        let rows = self.separator.len() as f32;
        // As egui's own separator: no width in the sizing pass, so the line
        // does not widen the menu.
        let width = if ui.is_sizing_pass() {
            0.0
        } else {
            ui.available_width()
        };
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, rows), Sense::hover());
        for (i, colour) in self.separator.iter().enumerate() {
            let y = rect.top() + i as f32;
            let row = Rect::from_min_max(
                egui::pos2(rect.left(), y),
                egui::pos2(rect.right(), y + 1.0),
            );
            ui.painter().rect_filled(row, CornerRadius::ZERO, *colour);
        }
    }

    /// The check indicator in the left padding of a checkable entry.
    pub fn paint_indicator(&self, ui: &Ui, entry: Rect, checked: bool, enabled: bool) {
        let painter = ui.painter();
        let mut ink = self.menu_text;
        if !enabled {
            ink = ink.gamma_multiply(0.5);
        }
        let cy = entry.center().y.round();
        let left = entry.left() + 4.0;
        if self.indicator_box {
            let b = Rect::from_min_size(egui::pos2(left, cy - 6.0), egui::vec2(12.0, 12.0));
            painter.rect_filled(b, CornerRadius::ZERO, Color32::WHITE);
            painter.rect_stroke(
                b,
                CornerRadius::ZERO,
                Stroke::new(1.0, Color32::from_rgb(171, 171, 171)),
                egui::StrokeKind::Inside,
            );
        }
        if checked {
            let p = |x: f32, y: f32| egui::pos2(left + x, cy + y);
            painter.line(
                vec![p(2.5, 0.0), p(5.0, 3.0), p(10.0, -3.5)],
                Stroke::new(1.6, ink),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: ui/light-open-menu-title-darker-blue
    #[test]
    fn every_theme_keeps_menu_text_readable() {
        for theme in Theme::ALL {
            let chrome = MenuChrome::of(theme, &theme.palette());
            let rgb = |c: Color32| [c.r(), c.g(), c.b(), 255u8];
            for (text, fill) in [
                (chrome.title, chrome.bar),
                (chrome.open_text, chrome.open_fill),
                (chrome.menu_text, chrome.menu_fill),
            ] {
                let ratio = caspar_common::contrast::ratio(rgb(text), rgb(fill));
                assert!(
                    ratio >= 4.5,
                    "{theme:?}: {text:?} on {fill:?} is {ratio:.2}"
                );
            }
        }
    }

    // difference: ui/light-open-menu-title-darker-blue
    #[test]
    fn lights_open_title_is_fusions_blue_darkened_to_aa() {
        let chrome = MenuChrome::of(Theme::Light, &Theme::Light.palette());
        let fusion = [0x30, 0x8c, 0xc6, 255u8];
        let fill = chrome.open_fill;
        let rgb = |c: Color32| [c.r(), c.g(), c.b(), 255u8];
        assert_ne!(rgb(fill), fusion, "Qt's 3.6:1 highlight is not kept");
        let ratio = caspar_common::contrast::ratio(rgb(chrome.open_text), rgb(fill));
        assert!(ratio >= 4.5, "{ratio:.2}");
        // Darker, still blue.
        assert!(
            fill.r() <= 0x30 && fill.g() < 0x8c && fill.b() < 0xc6,
            "{fill:?}"
        );
        assert!(fill.b() > fill.g() && fill.g() > fill.r(), "{fill:?}");
    }

    #[test]
    fn only_flat_has_no_line_under_the_bar() {
        for theme in Theme::ALL {
            let chrome = MenuChrome::of(theme, &theme.palette());
            assert_eq!(chrome.bar_line.is_none(), theme == Theme::Flat, "{theme:?}");
            assert_eq!(chrome.bar_height, 22.0);
        }
    }
}
