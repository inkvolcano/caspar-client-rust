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
    self, Color32, CornerRadius, InnerResponse, Margin, Rect, RichText, Shape, Stroke, Style, Ui,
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
    /// `QMenu::item:disabled { color }`.
    pub menu_disabled_text: Color32,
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
            menu_disabled_text: c(palette.text).gamma_multiply(0.5),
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
                menu_disabled_text: Color32::from_rgb(128, 128, 128),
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
                // The lit entry is Fusion's highlight with white text too
                // (right-click menus measured in tests/visual/menus).
                menu_selection: Color32::from_rgb(48, 140, 198),
                menu_hover_text: Color32::WHITE,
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
        if ratio(rgb(self.menu_hover_text), rgb(self.menu_selection)) < AA_TEXT {
            let [r, g, b, _] =
                adjusted(rgb(self.menu_selection), rgb(self.menu_hover_text), AA_TEXT);
            self.menu_selection = Color32::from_rgb(r, g, b);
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
        // The title's popup is driven here rather than by egui's
        // MenuButton, which toggles on the click: QMenuBar::mousePressEvent
        // opens the menu on the press (and a press on the open title shuts
        // it), the release on the title leaves it as it is, and letting go
        // over an entry triggers that entry (menu::Item).
        let response = ui.add(button);
        let ctx = ui.ctx().clone();
        let popup = egui::Popup::default_response_id(&response);
        let was_open = egui::Popup::is_id_open(&ctx, popup);
        let pressed = response.is_pointer_button_down_on()
            && ctx.input(|i| i.pointer.any_pressed() && i.pointer.primary_pressed());
        // The bar's open menu, so hovering another title switches to it.
        let bar_open = ui.scope_id().with("caspar_ui::menu_chrome::open_menu");
        // The press acted already: its release on the title leaves the menu
        // as the press left it.
        let by_press = response.id.with("caspar_ui::menu_chrome::by_press");
        let released = ctx.input(|i| i.pointer.any_released());
        let command = if pressed {
            if !was_open {
                caspar_common::menu::opened_by_press(&ctx);
            }
            ui.data_mut(|d| d.insert_temp(by_press, true));
            Some(egui::SetOpenCommand::Bool(!was_open))
        } else if response.clicked() {
            if ui.data_mut(|d| d.remove_temp::<bool>(by_press)) == Some(true) {
                None
            } else {
                // Enter, Space, an accessibility click, or a press and
                // release that came in one frame.
                Some(egui::SetOpenCommand::Toggle)
            }
        } else if !was_open
            && response.hovered()
            && ui
                .data(|d| d.get_temp::<egui::Id>(bar_open))
                .is_some_and(|open| open != popup && egui::Popup::is_id_open(&ctx, open))
        {
            Some(egui::SetOpenCommand::Bool(true))
        } else {
            None
        };
        if released && !response.clicked() {
            ui.data_mut(|d| d.remove::<bool>(by_press));
        }
        let config = caspar_common::menu::config(&ctx);
        let inner = egui::Popup::menu(&response)
            .open_memory(command)
            .close_behavior(config.close_behavior)
            .style(config.style.clone())
            .info(
                egui::UiStackInfo::new(egui::UiKind::Menu)
                    .with_tag_value(egui::containers::menu::MenuConfig::MENU_CONFIG_TAG, config),
            )
            .show(|ui| {
                // The open menu reads as "File menu", not a bare "menu".
                crate::a11y::name_menu(ui, text);
                content(ui)
            });
        if inner.is_some() {
            ui.data_mut(|d| d.insert_temp(bar_open, popup));
        }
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

    /// The `QMenu` look of this theme, for every menu of the window: the
    /// bar's, the panels' ≡ menus and the right-click menus
    /// (`caspar_common::menu`).
    pub fn look(&self) -> caspar_common::menu::MenuLook {
        let mut separator = [None, None];
        for (slot, colour) in separator.iter_mut().zip(self.separator) {
            *slot = Some(*colour);
        }
        caspar_common::menu::MenuLook {
            fill: self.menu_fill,
            border: self.menu_border,
            text: self.menu_text,
            disabled_text: self.menu_disabled_text,
            selection: self.menu_selection,
            hover_text: self.menu_hover_text,
            item_height: self.item_height,
            padding_left: self.item_padding,
            padding_right: 19.0,
            separator,
            indicator_box: self.indicator_box,
        }
    }

    /// The style of the menus the bar opens and their submenus.
    pub fn apply_menu(&self, style: &mut Style) {
        self.look().apply(style);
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
                (chrome.menu_hover_text, chrome.menu_selection),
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
