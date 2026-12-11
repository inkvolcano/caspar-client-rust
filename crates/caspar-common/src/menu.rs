//! Menus drawn as the C++ client's `QMenu` draws them, for every menu of the
//! client: the menu bar's menus, the panels' ≡ menus and every right-click
//! menu (item 382).
//!
//! Two parts:
//!
//! - [`MenuLook`]: the theme's `QMenu` stylesheet (fill, frame, highlight,
//!   item padding, separators). The window [`provide`]s it once per frame;
//!   [`context_menu`], [`menu_button`] and [`config`] open popups in it, so a
//!   right-click menu in any panel crate looks like the menu bar's menus.
//!   Submenus inherit it.
//! - [`Item`]: one `QAction` laid out as `QStyleSheetStyle` lays out a menu
//!   item. Measured on the C++ client (`tests/visual/menus`):
//!   - the text starts at the item's `padding-left`, plus a 26 px check
//!     column (`QMenu::indicator`: 7 + 12 + 7) when any action of the menu is
//!     checkable; the column is kept for every entry of that menu;
//!   - a check mark sits at 7..19 px from the menu's left edge whatever the
//!     padding;
//!   - shortcut texts are left aligned in one column, `padding-right` plus the
//!     widest shortcut from the right edge; an entry with a shortcut is 12 px
//!     wider than its text (`QCommonStyle`'s tab gap), and the menu is as wide
//!     as its widest entry plus that column;
//!   - a submenu's arrow is a small chevron at the right edge.
//!
//! The menu-wide facts (check column, shortcut column width) are gathered as
//! the entries are drawn and used from the next pass on; egui's first,
//! invisible sizing pass of a new popup collects them.

use egui::containers::menu::{find_menu_root, MenuButton, MenuConfig, SubMenu};
use egui::{
    Color32, Context, CornerRadius, Id, InnerResponse, Margin, Rect, Response, Role, Sense, Stroke,
    Style, TextStyle, TextWrapMode, Ui, Vec2, WidgetInfo, WidgetText,
};

/// Width of the check column (`QMenu::indicator`: `padding-left: 7px`,
/// `width: 12px`, `padding-right: 7px`).
pub const CHECK_COLUMN: f32 = 26.0;
/// Left edge of a check mark, from the menu's edge.
pub const CHECK_LEFT: f32 = 7.0;
/// Where an action's 16 px icon sits, from the menu's left edge, and how far
/// a menu with icons moves every entry's text (measured: the Tools submenus
/// of the rundown's right-click menu, text 39 px in, icon at 8 px).
pub const ICON_LEFT: f32 = 8.0;
/// See [`ICON_LEFT`].
pub const ICON_COLUMN: f32 = 19.0;
/// `QCommonStyle` adds this to an entry whose text holds a `\t` shortcut.
pub const SHORTCUT_GAP: f32 = 12.0;

/// How the theme's `QMenu` looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuLook {
    /// `QMenu { background-color }` as drawn.
    pub fill: Color32,
    /// The menu's 1 px frame, if any.
    pub border: Option<Color32>,
    /// `QMenu::item { color }`.
    pub text: Color32,
    /// `QMenu::item:disabled { color }`.
    pub disabled_text: Color32,
    /// `QMenu::item:selected { background-color }`.
    pub selection: Color32,
    /// Text of the highlighted entry.
    pub hover_text: Color32,
    /// An entry's height (`padding-top` + `padding-bottom` + the line).
    pub item_height: f32,
    /// `QMenu::item { padding-left }`.
    pub padding_left: f32,
    /// `QMenu::item { padding-right }`.
    pub padding_right: f32,
    /// Separator rows, top to bottom; `None` ends the list.
    pub separator: [Option<Color32>; 2],
    /// Fusion's empty box beside every checkable entry (Light).
    pub indicator_box: bool,
}

impl Default for MenuLook {
    /// The Flat theme's (`Widgets/Stylesheets/Flat/Default.css`).
    fn default() -> Self {
        MenuLook {
            fill: Color32::from_rgb(35, 35, 35),
            border: None,
            text: Color32::from_rgb(190, 190, 190),
            disabled_text: Color32::from_rgb(128, 128, 128),
            selection: Color32::from_rgb(70, 115, 195).gamma_multiply(64.0 / 255.0),
            hover_text: Color32::WHITE,
            item_height: 24.0,
            padding_left: 20.0,
            padding_right: 19.0,
            separator: [Some(Color32::from_rgb(45, 45, 45)), None],
            indicator_box: false,
        }
    }
}

impl MenuLook {
    /// The same look with another `padding-left` (the stylesheets set 0 on
    /// `#menuView`, `#menuRundown` and `#menuOther`).
    pub fn with_padding_left(self, padding_left: f32) -> MenuLook {
        MenuLook {
            padding_left,
            ..self
        }
    }

    /// The style of a menu popup in this look.
    pub fn apply(&self, style: &mut Style) {
        egui::containers::menu::menu_style(style);
        let v = &mut style.visuals;
        v.override_text_color = None;
        v.window_fill = self.fill;
        v.panel_fill = self.fill;
        v.window_stroke = self.border.map_or(Stroke::NONE, |c| Stroke::new(1.0, c));
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.popup_shadow = egui::epaint::Shadow::NONE;
        v.widgets.noninteractive.fg_stroke.color = self.text;
        v.widgets.inactive.fg_stroke.color = self.text;
        for state in [
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            state.bg_fill = self.selection;
            state.weak_bg_fill = self.selection;
            state.bg_stroke = Stroke::NONE;
            state.corner_radius = CornerRadius::ZERO;
            state.expansion = 0.0;
            state.fg_stroke.color = self.hover_text;
        }
        let sp = &mut style.spacing;
        sp.menu_margin = Margin::ZERO;
        sp.item_spacing.y = 0.0;
        sp.button_padding = egui::vec2(self.padding_left, 0.0);
        sp.interact_size.y = self.item_height;
    }

    fn separator_rows(&self) -> usize {
        self.separator.iter().take_while(|c| c.is_some()).count()
    }
}

fn look_id() -> Id {
    Id::unique("caspar_common::menu::look")
}

/// Sets the look every menu opened through this module uses. The window
/// calls it once per frame, before the panels draw.
pub fn provide(ctx: &Context, look: MenuLook) {
    // Stored only when it changes: a frame with no change allocates nothing.
    if ctx.data(|d| d.get_temp::<MenuLook>(look_id())) != Some(look) {
        ctx.data_mut(|d| d.insert_temp(look_id(), look));
    }
}

/// The provided look, or Flat's.
pub fn look(ctx: &Context) -> MenuLook {
    ctx.data(|d| d.get_temp(look_id())).unwrap_or_default()
}

fn menu_look_id(menu: Id) -> Id {
    menu.with("caspar_common::menu::menu_look")
}

/// The look of the menu `ui` is in: its own (a menu bar menu with another
/// padding) or the provided one.
fn look_in(ui: &Ui) -> MenuLook {
    let root = find_menu_root(ui).unique_id;
    ui.data(|d| d.get_temp(menu_look_id(root)))
        .unwrap_or_else(|| look(ui.ctx()))
}

/// Gives the menu `ui` is in its own look (call it first thing in the
/// menu's contents).
pub fn set_menu_look(ui: &mut Ui, look: MenuLook) {
    let root = find_menu_root(ui).unique_id;
    ui.data_mut(|d| d.insert_temp(menu_look_id(root), look));
    look.apply(ui.style_mut());
}

/// A menu config in `look`: its style, submenus flush with their menu.
pub fn config_with(look: MenuLook) -> MenuConfig {
    MenuConfig::new()
        .style(move |style: &mut Style| look.apply(style))
        .submenu_gap(0.0)
}

/// A menu config in the provided look. Built once per look and kept, so a
/// ≡ button drawn every frame clones two `Arc`s and allocates nothing.
pub fn config(ctx: &Context) -> MenuConfig {
    cached_config(ctx, look(ctx))
}

#[derive(Clone)]
struct CachedConfig(MenuLook, MenuConfig);

fn cached_config(ctx: &Context, look: MenuLook) -> MenuConfig {
    let id = look_id().with("config");
    if let Some(CachedConfig(kept, config)) = ctx.data(|d| d.get_temp::<CachedConfig>(id)) {
        if kept == look {
            return config;
        }
    }
    let config = config_with(look);
    ctx.data_mut(|d| d.insert_temp(id, CachedConfig(look, config.clone())));
    config
}

/// `response`'s right-click menu, in the provided look.
pub fn context_menu(
    response: &Response,
    add_contents: impl FnOnce(&mut Ui),
) -> Option<InnerResponse<()>> {
    // Nothing is built for the many rows whose menu is shut (a rundown row,
    // a Library row, a Shotbox cell, each frame).
    let popup_id = egui::Popup::default_response_id(response);
    if !response.secondary_clicked() && !egui::Popup::is_id_open(&response.ctx, popup_id) {
        return None;
    }
    let look = look(&response.ctx);
    egui::Popup::context_menu(response)
        // QMenu::popup lands one pixel above the pointer (measured on the
        // rundown tree's right-click menu).
        .gap(-1.0)
        .style(move |style: &mut Style| look.apply(style))
        .info(egui::UiStackInfo::new(egui::UiKind::Menu).with_tag_value(
            MenuConfig::MENU_CONFIG_TAG,
            cached_config(&response.ctx, look),
        ))
        .show(add_contents)
}

/// `ui.menu_button`, in the provided look: a submenu entry inside a menu, a
/// button that opens a menu elsewhere (the panels' ≡ buttons).
pub fn menu_button<R>(
    ui: &mut Ui,
    text: impl Into<WidgetText>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<Option<R>> {
    if egui::containers::menu::is_in_menu(ui) {
        let text: WidgetText = text.into();
        return submenu(ui, text.text(), add_contents);
    }
    button_menu(ui, egui::Button::new(text), add_contents)
}

/// `button` opening a menu in the provided look.
pub fn button_menu<'a, R>(
    ui: &mut Ui,
    button: egui::Button<'a>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<Option<R>> {
    let (response, inner) = MenuButton::from_button(button)
        .config(config(ui.ctx()))
        .ui(ui, add_contents);
    InnerResponse::new(inner.map(|i| i.inner), response)
}

/// What a menu learnt about its entries: whether any is checkable and the
/// widest shortcut.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Columns {
    checkable: bool,
    icon: bool,
    shortcut: f32,
}

impl Columns {
    fn union(self, other: Columns) -> Columns {
        Columns {
            checkable: self.checkable || other.checkable,
            icon: self.icon || other.icon,
            shortcut: self.shortcut.max(other.shortcut),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Gathered {
    pass: u64,
    current: Columns,
    previous: Columns,
    /// The pointer moved since the menu opened. `QMenu` lights the entry
    /// under the pointer only once the pointer moves, so a right-click menu,
    /// which opens under the pointer, opens with nothing lit and no submenu
    /// open.
    moved: bool,
}

/// Records `entry` for the menu `ui` is in and returns the columns to lay
/// it out with (last pass's, widened by what this pass has seen so far) and
/// whether the pointer has moved since the menu opened.
fn columns(ui: &Ui, entry: Columns) -> (Columns, bool) {
    let id = find_menu_root(ui)
        .unique_id
        .with("caspar_common::menu::columns");
    let pass = ui.ctx().cumulative_pass_nr();
    let moved_now = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
    ui.data_mut(|d| {
        let g = d.get_temp_mut_or_default::<Gathered>(id);
        if g.pass != pass {
            if g.pass + 1 < pass {
                // Not shown on the last pass: the menu opened again.
                g.moved = false;
            }
            g.previous = g.current;
            g.current = Columns::default();
            g.pass = pass;
        }
        g.moved |= moved_now;
        g.current = g.current.union(entry);
        (g.previous.union(g.current), g.moved)
    })
}

/// One menu entry (`QAction`).
#[derive(Clone, Debug)]
pub struct Item<'a> {
    icon: Option<egui::Image<'a>>,
    text: &'a str,
    shortcut: Option<&'a str>,
    enabled: bool,
    checked: Option<bool>,
    submenu: bool,
}

impl<'a> Item<'a> {
    /// A plain entry.
    pub fn new(text: &'a str) -> Self {
        Item {
            icon: None,
            text,
            shortcut: None,
            enabled: true,
            checked: None,
            submenu: false,
        }
    }

    /// The shortcut text shown in the shortcut column.
    pub fn shortcut(mut self, shortcut: Option<&'a str>) -> Self {
        self.shortcut = shortcut.filter(|s| !s.is_empty());
        self
    }

    /// The action's icon (`addAction(QIcon(..), text)`), drawn 16 px.
    pub fn icon(mut self, icon: Option<egui::Image<'a>>) -> Self {
        self.icon = icon;
        self
    }

    /// Greyed out and inert when `false`.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// A checkable action (`setCheckable(true)`), checked or not.
    pub fn checkable(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// Draws the entry. A click closes the menu (as `QMenu` does).
    ///
    /// Like `QMenu::mouseReleaseEvent`, a button let go over the entry
    /// triggers it even when it went down elsewhere: press on a menu bar
    /// title, drag down to Save and let go saves; and any button's release
    /// counts (QMenu triggers the current action for every button). The
    /// pointer must have moved since the menu opened, as QMenu ignores the
    /// release of the press that opened it.
    pub fn ui(self, ui: &mut Ui) -> Response {
        let enabled = self.enabled && ui.is_enabled();
        let mut response = self.draw(ui, false);
        let (pressed, released) = ui.input(|i| (i.pointer.any_pressed(), i.pointer.any_released()));
        if pressed {
            // Whether this press is the menu's: on an open menu (they all
            // sit on the popup order), or on the title that opened it.
            let inside = ui
                .input(|i| i.pointer.interact_pos())
                .and_then(|pos| ui.ctx().layer_id_at(pos))
                .is_some_and(|layer| layer.order == ui.layer_id().order);
            note_press(ui.ctx(), inside);
        }
        if enabled && !response.clicked() && response.contains_pointer() {
            // QMenu::mouseReleaseEvent triggers only when the press was the
            // menu's (`QMenuPrivate::mouseDown`): a drag that began on a
            // rundown row and ends over an open menu triggers nothing.
            let ours = ui
                .data(|d| d.get_temp::<(u64, bool)>(press_id()))
                .is_some_and(|(_, b)| b);
            if released && ours && columns(ui, Columns::default()).1 {
                response
                    .flags
                    .insert(egui::response::Flags::FAKE_PRIMARY_CLICKED);
            }
        }
        if response.clicked() {
            ui.close();
        }
        response
    }

    fn draw(mut self, ui: &mut Ui, open: bool) -> Response {
        // `add_enabled_ui` around an entry greys it as `setEnabled(false)` does.
        self.enabled &= ui.is_enabled();
        let look = look_in(ui);
        let galley = |ui: &Ui, text: &str| {
            WidgetText::from(text).into_galley(
                ui,
                Some(TextWrapMode::Extend),
                f32::INFINITY,
                TextStyle::Button,
            )
        };
        // A QAction text: `&x` is a mnemonic, drawn underlined only where
        // the platform shows them (SH_UnderlineShortcut; none on macOS).
        let drawn = crate::mnemonic::drawn(self.text);
        let underlined = if crate::mnemonic::shown(ui, crate::mnemonic::Place::Menu) {
            drawn.underlined.clone()
        } else {
            Vec::new()
        };
        let shown = drawn.text;
        let text = galley(ui, &shown);
        let shortcut = self.shortcut.map(|s| galley(ui, s));
        let (cols, moved) = columns(
            ui,
            Columns {
                checkable: self.checked.is_some(),
                icon: self.icon.is_some(),
                shortcut: shortcut.as_ref().map_or(0.0, |g| g.size().x),
            },
        );
        let check = if cols.checkable { CHECK_COLUMN } else { 0.0 }
            + if cols.icon { ICON_COLUMN } else { 0.0 };
        let gap = if shortcut.is_some() {
            SHORTCUT_GAP
        } else {
            0.0
        };
        let width =
            look.padding_left + check + text.size().x + gap + cols.shortcut + look.padding_right;
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.allocate_response(Vec2::new(width, look.item_height), sense);
        let kind = if self.checked.is_some() {
            Role::CheckBox
        } else {
            Role::Button
        };
        response.widget_info(|| match self.checked {
            Some(checked) => WidgetInfo::selected(kind, self.enabled, checked, &shown),
            None => WidgetInfo::labeled(kind, self.enabled, &shown),
        });
        // Qt's roles: every QAction is a menu item, a checkable one a check
        // menu item; its name is the text without `&`, the shortcut is its
        // key binding (read apart from the name).
        let shortcut_text = self.shortcut;
        let checked = self.checked;
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(if checked.is_some() {
                egui::accesskit::Role::MenuItemCheckBox
            } else {
                egui::accesskit::Role::MenuItem
            });
            match checked {
                Some(on) => node.set_toggled(if on {
                    egui::accesskit::Toggled::True
                } else {
                    egui::accesskit::Toggled::False
                }),
                None => node.clear_toggled(),
            }
            node.set_label(shown.as_str());
            match shortcut_text {
                Some(keys) => node.set_keyboard_shortcut(keys),
                None => node.clear_keyboard_shortcut(),
            }
        });
        if !ui.is_rect_visible(response.rect) {
            return response;
        }
        let rect = response.rect;
        let lit = self.enabled && (open || (moved && response.hovered()) || response.has_focus());
        let painter = ui.painter();
        if lit {
            painter.rect_filled(rect, CornerRadius::ZERO, look.selection);
        }
        let ink = if !self.enabled {
            look.disabled_text
        } else if lit {
            look.hover_text
        } else {
            look.text
        };
        let cy = rect.center().y;
        let left = rect.left() + look.padding_left + check;
        let text_pos = egui::pos2(left, (cy - text.size().y / 2.0).floor());
        for index in underlined {
            // Qt underlines every mnemonic character (qt_format_text).
            let a = text.pos_from_cursor(egui::text::CCursor::new(index));
            let b = text.pos_from_cursor(egui::text::CCursor::new(index + 1));
            let y = (text_pos.y + a.bottom() - 2.0).round() + 0.5;
            painter.line_segment(
                [
                    egui::pos2(text_pos.x + a.left(), y),
                    egui::pos2(text_pos.x + b.left(), y),
                ],
                Stroke::new(1.0, ink),
            );
        }
        painter.galley(text_pos, text, ink);
        if let Some(sc) = shortcut {
            let x = rect.right() - look.padding_right - cols.shortcut;
            painter.galley(egui::pos2(x, (cy - sc.size().y / 2.0).floor()), sc, ink);
        }
        if let Some(icon) = self.icon.take() {
            let r = Rect::from_min_size(
                egui::pos2(rect.left() + ICON_LEFT, (cy - 8.0).round()),
                Vec2::splat(16.0),
            );
            let tint = if self.enabled {
                Color32::WHITE
            } else {
                Color32::from_white_alpha(128)
            };
            icon.tint(tint).paint_at(ui, r);
        }
        if let Some(checked) = self.checked {
            paint_check(ui, &look, rect, checked, ink);
        }
        if self.submenu {
            paint_arrow(ui, rect, ink);
        }
        response
    }
}

fn paint_check(ui: &Ui, look: &MenuLook, entry: Rect, checked: bool, ink: Color32) {
    let painter = ui.painter();
    let cy = entry.center().y.round();
    let left = entry.left() + CHECK_LEFT;
    if look.indicator_box {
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
        // The tick Qt draws in the 12 px indicator: a short stroke down to
        // the bottom left third, a long one up to the top right.
        let p = |x: f32, y: f32| egui::pos2(left + x, cy + y);
        painter.line(
            vec![p(1.0, 0.0), p(4.5, 3.5), p(11.0, -4.0)],
            Stroke::new(2.0, ink),
        );
    }
}

fn paint_arrow(ui: &Ui, entry: Rect, ink: Color32) {
    // Qt's submenu arrow: a chevron at the entry's right edge.
    let cy = entry.center().y.round() + 0.5;
    let r = entry.right() - 3.0;
    ui.painter().line(
        vec![
            egui::pos2(r - 4.0, cy - 4.0),
            egui::pos2(r, cy),
            egui::pos2(r - 4.0, cy + 4.0),
        ],
        Stroke::new(1.5, ink),
    );
}

/// A submenu entry: the QMenu entry with its arrow, opening `add_contents`
/// as Qt does. It opens once the pointer has moved since the menu opened
/// and then rested on it for the style's `SH_Menu_SubMenuPopupDelay`
/// (225 ms with Fusion on Linux, the system's menu show delay on Windows,
/// 100 ms on macOS); a click, Enter or Right opens it at once. An open
/// sibling stays up until that delay is over (QMenuPrivate::setCurrentAction).
/// Esc in the deepest open submenu closes that one only (QMenu::keyPressEvent
/// `hideMenu(this)`) and leaves its entry highlighted.
///
/// Every menu and context menu uses this through [`menu_button`]
/// (caspar-ui's `tests/qt_menu_timing.rs` fails on a direct
/// `ui.menu_button(` elsewhere).
pub fn submenu<R>(
    ui: &mut Ui,
    text: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<Option<R>> {
    use egui::containers::menu::MenuState;
    let my_id = ui.next_auto_id();
    let sub_id = SubMenu::id_from_widget_id(my_id);
    let (mut open, menu) = MenuState::from_ui(ui, |state, stack| {
        (state.open_item == Some(sub_id), stack.unique_id)
    });
    let shut_id = sub_id.with("caspar_common::menu::esc_shut");
    let keys_id = sub_id.with("caspar_common::menu::had_keys");
    if open && is_deepest(ui.ctx(), sub_id) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        MenuState::from_id(ui.ctx(), menu, |state| state.open_item = None);
        let columns_id = menu.with("caspar_common::menu::columns");
        let had_keys = ui.data_mut(|d| {
            d.insert_temp(shut_id, true);
            d.get_temp_mut_or_default::<Gathered>(columns_id).moved = false;
            d.remove::<Option<f64>>(my_id.with("qt-submenu-hover-since"));
            d.remove_temp::<bool>(keys_id).unwrap_or(false)
        });
        // Only the keys that were in the submenu come back to its entry; a
        // widget outside the menu (the rundown tree) keeps them, as a QMenu
        // never takes the focus widget.
        if had_keys {
            ui.memory_mut(|m| m.request_focus(my_id));
        }
        open = false;
    }
    let (_, moved) = columns(ui, Columns::default());
    let shut = ui.data(|d| d.get_temp::<bool>(shut_id)).unwrap_or(false);
    if shut && moved {
        ui.data_mut(|d| d.remove::<bool>(shut_id));
    }
    let item = Item {
        submenu: true,
        ..Item::new(text)
    };
    let response = item.draw(ui, open || (shut && !moved));
    // A submenu opens on hover only once the pointer has moved (see `Gathered::moved`).
    if !moved && !open && !response.has_focus() {
        return InnerResponse::new(None, response);
    }

    let rest = rested_for(ui, &response);
    let rested = rest.map(|(t, _)| t);
    let delay = submenu_popup_delay(ui.ctx());
    let held_back =
        !open && rested.is_some_and(|s| s < delay) && !response.clicked() && !response.has_focus();
    // Every submenu entry of this menu, so an open sibling can tell that
    // the pointer went onto one of us (QMenuPrivate::setCurrentAction
    // leaves it up until our delay is over and we take its place).
    let entries_key = menu.with("qt-submenu-entries");
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| {
        let entries = d.get_temp_mut_or_default::<Vec<SubmenuEntry>>(entries_key);
        // Entries not drawn last pass are gone (another menu, other rows).
        entries.retain(|e| e.pass + 1 >= pass && e.id != response.id);
        entries.push(SubmenuEntry {
            id: response.id,
            rect: response.rect,
            pass,
        });
    });
    if held_back {
        if rest.is_some_and(|(_, counting)| counting) {
            let left = delay - rested.unwrap_or(0.0);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.0)));
        }
        return InnerResponse::new(None, response);
    }
    // Our delay is over (or we were clicked): we replace the sibling's
    // submenu, which egui would otherwise keep while it is open.
    if !open && rest.is_some_and(|(_, counting)| counting) {
        MenuState::from_id(ui.ctx(), menu, |state| {
            if state.open_item.is_some_and(|o| o != sub_id) {
                state.open_item = None;
            }
        });
    }
    let inner = SubMenu::new().show(ui, &response, |ui| {
        let r = add_contents(ui);
        // Whether the keys are in this submenu, for Esc next pass.
        let layer = ui.layer_id();
        let ctx = ui.ctx().clone();
        let has = ctx
            .memory(|m| m.focused())
            .and_then(|f| ctx.read_response(f))
            .is_some_and(|f| f.layer_id == layer);
        ctx.data_mut(|d| d.insert_temp(keys_id, has));
        r
    });
    if open {
        keep_open_for_sibling_entry(ui, menu, sub_id, entries_key, response.id);
    }
    InnerResponse::new(inner.map(|i| i.inner), response)
}

/// A submenu entry of a menu as last drawn.
#[derive(Clone, Copy, Debug)]
struct SubmenuEntry {
    id: egui::Id,
    rect: egui::Rect,
    pass: u64,
}

/// egui closes an open submenu as soon as the pointer is on another entry
/// of its menu. When that entry is another submenu entry, Qt keeps the open
/// one up until the other's delay is over (it then closes this one itself):
/// put it back.
fn keep_open_for_sibling_entry(
    ui: &Ui,
    menu: egui::Id,
    mine: egui::Id,
    entries_key: egui::Id,
    my_entry: egui::Id,
) {
    use egui::containers::menu::MenuState;
    let Some(pos) = ui.ctx().pointer_hover_pos() else {
        return;
    };
    let pad = ui.spacing().item_spacing / 2.0;
    let pass = ui.ctx().cumulative_pass_nr();
    let on_sibling = ui.data(|d| {
        d.get_temp::<Vec<SubmenuEntry>>(entries_key)
            .is_some_and(|entries| {
                entries.iter().any(|e| {
                    e.id != my_entry && e.pass + 1 >= pass && e.rect.expand2(pad).contains(pos)
                })
            })
    });
    if !on_sibling || ui.input(|i| i.pointer.any_click()) {
        return;
    }
    MenuState::from_id(ui.ctx(), menu, |state| {
        if state.open_item.is_none() {
            state.open_item = Some(mine);
        }
    });
}

/// How long the pointer has rested on `response` since it moved onto it
/// (and whether that clock has started), or `None` if it is elsewhere. A
/// pointer that is over the entry but has not moved since it got there (a
/// menu or submenu opened from the keyboard under a resting pointer) has
/// rested for no time at all, however long it stays: QMenu acts on the mouse
/// only once it moves (`hasMouseMoved`, and the delayed popup is started by
/// `mouseMoveEvent` only). A key press (keyboard navigation) stops the clock
/// until the pointer moves again.
fn rested_for(ui: &Ui, response: &Response) -> Option<(f64, bool)> {
    let key = response.id.with("qt-submenu-hover-since");
    let (now, moved, key_pressed) = ui.input(|i| {
        (
            i.time,
            i.pointer.delta() != Vec2::ZERO,
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Key { pressed: true, .. })),
        )
    });
    if response.hovered() {
        let since = ui.data_mut(|d| {
            let since = d.get_temp_mut_or_default::<Option<f64>>(key);
            if key_pressed {
                *since = None;
            }
            if since.is_none() && moved {
                *since = Some(now);
            }
            *since
        });
        Some(since.map_or((0.0, false), |since| (now - since, true)))
    } else {
        ui.data_mut(|d| d.remove::<Option<f64>>(key));
        None
    }
}

fn delay_id() -> egui::Id {
    egui::Id::unique("caspar_common::menu::submenu_popup_delay")
}

/// Sets the submenu delay for every menu of `ctx`, in milliseconds (the
/// window reads the OS once: [`crate::qt_timing::submenu_popup_delay_ms`]).
pub fn set_submenu_popup_delay(ctx: &egui::Context, ms: u32) {
    ctx.data_mut(|d| d.insert_temp(delay_id(), f64::from(ms) / 1000.0));
}

/// The submenu delay in seconds; this OS's Qt default when none was set.
pub fn submenu_popup_delay(ctx: &egui::Context) -> f64 {
    ctx.data(|d| d.get_temp::<f64>(delay_id()))
        .unwrap_or_else(|| f64::from(crate::qt_timing::submenu_popup_delay_ms(None)) / 1000.0)
}

fn press_id() -> Id {
    Id::unique("caspar_common::menu::press")
}

/// Notes whether the press of this pass belongs to a menu (any writer of
/// the pass saying so counts).
fn note_press(ctx: &Context, ours: bool) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let entry = d.get_temp_mut_or_insert_with(press_id(), || (pass, false));
        if entry.0 != pass {
            *entry = (pass, false);
        }
        entry.1 |= ours;
    });
}

/// Tells the menus that a menu was opened by this pass's press (a menu bar
/// title opens on the press, `QMenuBar::mousePressEvent`), so letting go
/// over one of its entries triggers it.
pub fn opened_by_press(ctx: &Context) {
    note_press(ctx, true);
}

/// Whether the open submenu `id` has no open submenu of its own (the one
/// that has the keys).
fn is_deepest(ctx: &Context, id: Id) -> bool {
    egui::containers::menu::MenuState::from_id(ctx, id, |state| state.open_item).is_none()
}

/// A menu separator: the look's lines across the menu (`QMenu::separator`).
/// Outside a menu it is egui's own separator.
pub fn separator(ui: &mut Ui) {
    if !egui::containers::menu::is_in_menu(ui) {
        ui.separator();
        return;
    }
    let look = look_in(ui);
    let rows = look.separator_rows().max(1);
    // As egui's own separator: no width in the sizing pass, so the line
    // does not widen the menu.
    let width = if ui.is_sizing_pass() {
        0.0
    } else {
        ui.available_width()
    };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, rows as f32), Sense::hover());
    for (i, colour) in look.separator.iter().flatten().enumerate() {
        let y = rect.top() + i as f32;
        let row = Rect::from_min_max(
            egui::pos2(rect.left(), y),
            egui::pos2(rect.right(), y + 1.0),
        );
        ui.painter().rect_filled(row, CornerRadius::ZERO, *colour);
    }
}

/// A checkable menu action: a check mark in the check column when
/// `checked`, then `text`. Returns the click response; the caller toggles or
/// sets what it stands for.
pub fn check_entry(ui: &mut Ui, enabled: bool, checked: bool, text: impl AsRef<str>) -> Response {
    Item::new(text.as_ref())
        .enabled(enabled)
        .checkable(checked)
        .ui(ui)
}

/// An action of an exclusive `QActionGroup` (one of a set of choices),
/// checked when it is the current one. The stylesheets draw it with the same
/// tick as any checkable action.
pub fn radio_entry(ui: &mut Ui, checked: bool, text: impl AsRef<str>) -> Response {
    check_entry(ui, true, checked, text)
}

/// A checkable action bound to `value`: flips it when picked and returns
/// whether it did (`ui.checkbox(..).changed()` drawn the `QMenu` way).
pub fn toggle_entry(ui: &mut Ui, value: &mut bool, text: impl AsRef<str>) -> bool {
    let picked = check_entry(ui, true, *value, text).clicked();
    if picked {
        *value = !*value;
    }
    picked
}

/// A plain menu action. In a menu with checkable actions its text lines up
/// with theirs, as Qt keeps the check column for every action of such a menu.
pub fn entry_in_checked_menu(ui: &mut Ui, enabled: bool, text: impl AsRef<str>) -> Response {
    Item::new(text.as_ref()).enabled(enabled).ui(ui)
}

/// A plain menu action (`ui.button` in a menu, drawn the Qt way).
pub fn entry(ui: &mut Ui, text: impl AsRef<str>) -> Response {
    Item::new(text.as_ref()).ui(ui)
}

/// A context menu opened by the Menu key, as Qt opens one: a keyboard
/// `QContextMenuEvent` on the focused widget shows the menu a right click
/// would, beside the widget's `response` (the current row of a tree), with
/// no entry highlighted; Down then highlights the first one. Draw the same
/// entries as the right-click menu (`response.context_menu`). `open`: the
/// Menu key was pressed this frame on this row. `focused` is the widget
/// that has the keyboard (a tree whose rows are not Tab stops); it lets go,
/// because egui's menus take the arrows only while nothing outside them has
/// the focus. Found by the keyboard-only show (work item 358).
pub fn key_context_menu<R>(
    ui: &Ui,
    response: &Response,
    open: bool,
    focused: egui::Id,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    let id = response.id.with("key-context-menu");
    let back = id.with("return-focus");
    if open {
        ui.ctx().memory_mut(|m| {
            m.surrender_focus(focused);
            m.data.insert_temp(back, Some(focused));
        });
        egui::Popup::open_id(ui.ctx(), id);
    }
    let waiting = ui
        .ctx()
        .data(|d| d.get_temp::<Option<egui::Id>>(back))
        .is_some();
    if !waiting && !egui::Popup::is_id_open(ui.ctx(), id) {
        return None;
    }
    let look = look(ui.ctx());
    let shown = egui::Popup::menu(response)
        .id(id)
        .open_memory(None)
        .align(egui::RectAlign::BOTTOM_START)
        .style(move |style: &mut Style| look.apply(style))
        .info(
            egui::UiStackInfo::new(egui::UiKind::Menu)
                .with_tag_value(MenuConfig::MENU_CONFIG_TAG, cached_config(ui.ctx(), look)),
        )
        .show(add_contents);
    // The menu closed (Esc, an entry chosen, a click away): the widget that
    // had the keyboard gets it back, as QApplication::closePopup does.
    if shown.is_none() && !egui::Popup::is_id_open(ui.ctx(), id) {
        ui.ctx().memory_mut(|m| {
            if let Some(Some(widget)) = m.data.remove_temp::<Option<egui::Id>>(back) {
                m.request_focus(widget);
            }
        });
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(look: MenuLook, f: impl Fn(&mut Ui) + 'static) -> Vec<Rect> {
        let ctx = Context::default();
        let rects = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        for _ in 0..3 {
            let r = rects.clone();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                provide(ui.ctx(), look);
                let resp = ui.button("open");
                egui::Popup::menu(&resp)
                    .open(true)
                    .style(move |s: &mut Style| look.apply(s))
                    .show(|ui| {
                        f(ui);
                        r.lock().unwrap().clear();
                        r.lock().unwrap().push(ui.min_rect());
                    });
            });
            out.textures_delta.clear();
        }
        let out = rects.lock().unwrap().clone();
        out
    }

    #[test]
    fn a_checkable_entry_adds_the_check_column_to_the_whole_menu() {
        let plain = run(MenuLook::default(), |ui| {
            entry(ui, "Remove");
        });
        let checked = run(MenuLook::default(), |ui| {
            entry(ui, "Remove");
            check_entry(ui, true, true, "Remove");
        });
        let w = |r: &[Rect]| r[0].width();
        assert_eq!(w(&checked) - w(&plain), CHECK_COLUMN);
    }

    #[test]
    fn shortcuts_widen_the_menu_by_the_gap_and_the_widest_shortcut() {
        let look = MenuLook::default();
        let ctx = Context::default();
        let mut width = 0.0;
        let mut out = ctx.run_ui(Default::default(), |ui| {
            width = WidgetText::from("Ctrl+Shift+S")
                .into_galley(
                    ui,
                    Some(TextWrapMode::Extend),
                    f32::INFINITY,
                    TextStyle::Button,
                )
                .size()
                .x;
        });
        out.textures_delta.clear();
        let without = run(look, |ui| {
            entry(ui, "Save As...");
        });
        let with = run(look, |ui| {
            Item::new("Save As...")
                .shortcut(Some("Ctrl+Shift+S"))
                .ui(ui);
        });
        let diff = with[0].width() - without[0].width();
        assert!(
            (diff - (SHORTCUT_GAP + width)).abs() < 0.01,
            "{diff} vs {width}"
        );
    }

    #[test]
    fn padding_left_zero_moves_the_text_not_the_check_column() {
        let a = run(MenuLook::default().with_padding_left(0.0), |ui| {
            check_entry(ui, true, true, "Lock Rundown");
        });
        let b = run(MenuLook::default(), |ui| {
            check_entry(ui, true, true, "Lock Rundown");
        });
        assert_eq!(b[0].width() - a[0].width(), 20.0);
    }

    #[test]
    fn esc_in_a_submenu_closes_that_submenu_only() {
        use std::sync::{Arc, Mutex};
        let ctx = Context::default();
        // The Qt submenu delay is timing_tests' business.
        set_submenu_popup_delay(&ctx, 0);
        let entry_rect = Arc::new(Mutex::new(Rect::NOTHING));
        let root = Arc::new(Mutex::new(false));
        let row_id = Arc::new(Mutex::new(egui::Id::NULL));
        let inside = Arc::new(Mutex::new(false));
        let pass = |events: Vec<egui::Event>| {
            let (entry_rect, inside, root, row) = (
                entry_rect.clone(),
                inside.clone(),
                root.clone(),
                row_id.clone(),
            );
            *inside.lock().unwrap() = false;
            *root.lock().unwrap() = false;
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let resp = ui.button("row");
                // The rundown tree keeps the keys through Esc (its focus
                // lock filter takes Esc), as a Qt tree keeps them while a
                // menu is up.
                if ui.ctx().cumulative_pass_nr() == 0 {
                    resp.request_focus();
                }
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        resp.id,
                        egui::EventFilter {
                            escape: true,
                            ..Default::default()
                        },
                    )
                });
                *row.lock().unwrap() = resp.id;
                context_menu(&resp, |ui| {
                    *root.lock().unwrap() = true;
                    entry(ui, "Remove");
                    let r = submenu(ui, "Colorize Item", |ui| {
                        *inside.lock().unwrap() = true;
                        entry(ui, "Red");
                    });
                    *entry_rect.lock().unwrap() = r.response.rect;
                });
            });
            out.textures_delta.clear();
        };
        let row = egui::pos2(20.0, 15.0);
        pass(vec![egui::Event::PointerMoved(row)]);
        for pressed in [true, false] {
            pass(vec![egui::Event::PointerButton {
                pos: row,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        pass(vec![]);
        pass(vec![]);
        let at = entry_rect.lock().unwrap().center();
        pass(vec![egui::Event::PointerMoved(at - Vec2::new(3.0, 0.0))]);
        pass(vec![egui::Event::PointerMoved(at)]);
        pass(vec![]);
        assert!(*inside.lock().unwrap(), "the submenu opened on hover");
        let esc = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        pass(vec![esc]);
        pass(vec![]);
        pass(vec![]);
        assert!(!*inside.lock().unwrap(), "Esc closed the submenu");
        assert!(*root.lock().unwrap(), "the right-click menu stays open");
        let row = *row_id.lock().unwrap();
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(row),
            "the row keeps the keys"
        );
    }

    #[test]
    fn letting_go_over_an_entry_triggers_it_when_the_press_was_the_menus() {
        use std::sync::{Arc, Mutex};
        let ctx = Context::default();
        let rects = Arc::new(Mutex::new([Rect::NOTHING; 2]));
        let fired = Arc::new(Mutex::new(Vec::new()));
        let pass = |events: Vec<egui::Event>| {
            let (rects, fired) = (rects.clone(), fired.clone());
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let resp = ui.button("row");
                context_menu(&resp, |ui| {
                    for (i, text) in ["Remove", "Group"].into_iter().enumerate() {
                        let r = entry(ui, text);
                        rects.lock().unwrap()[i] = r.rect;
                        if r.clicked() {
                            fired.lock().unwrap().push(text);
                        }
                    }
                });
            });
            out.textures_delta.clear();
        };
        let button = |pos, button, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let row = egui::pos2(20.0, 15.0);
        pass(vec![egui::Event::PointerMoved(row)]);
        pass(vec![button(row, egui::PointerButton::Secondary, true)]);
        pass(vec![button(row, egui::PointerButton::Secondary, false)]);
        pass(vec![]);
        pass(vec![]);
        let [remove, group] = *rects.lock().unwrap();
        pass(vec![egui::Event::PointerMoved(remove.center())]);
        pass(vec![button(
            remove.center(),
            egui::PointerButton::Primary,
            true,
        )]);
        pass(vec![egui::Event::PointerMoved(group.center())]);
        pass(vec![button(
            group.center(),
            egui::PointerButton::Primary,
            false,
        )]);
        assert_eq!(*fired.lock().unwrap(), ["Group"]);
        // A drag that starts outside the menu (a rundown row) and ends over
        // an entry triggers nothing (QMenuPrivate::mouseDown is not the menu).
        pass(vec![egui::Event::PointerMoved(row)]);
        pass(vec![button(row, egui::PointerButton::Secondary, true)]);
        pass(vec![button(row, egui::PointerButton::Secondary, false)]);
        pass(vec![]);
        pass(vec![]);
        let [_, group] = *rects.lock().unwrap();
        // On the row, left of the menu (which opened at the pointer).
        let other = egui::pos2(10.0, 15.0);
        pass(vec![egui::Event::PointerMoved(other)]);
        pass(vec![button(other, egui::PointerButton::Primary, true)]);
        pass(vec![egui::Event::PointerMoved(
            other + Vec2::new(0.0, 20.0),
        )]);
        pass(vec![egui::Event::PointerMoved(group.center())]);
        pass(vec![button(
            group.center(),
            egui::PointerButton::Primary,
            false,
        )]);
        assert_eq!(*fired.lock().unwrap(), ["Group"], "the drop fired nothing");
    }
}

#[cfg(test)]
mod timing_tests {
    use super::*;
    use egui::{Event, Pos2, RawInput};

    /// A context-menu-like popup with one submenu entry; returns whether the
    /// submenu was open on each frame and the entry's rect.
    struct Harness {
        ctx: egui::Context,
        time: f64,
        entry: Option<egui::Rect>,
        /// A second submenu entry below the first, when `Some`: its rect.
        second: Option<egui::Rect>,
        two: bool,
        second_open: bool,
    }

    impl Harness {
        fn frame(&mut self, events: Vec<Event>) -> bool {
            let input = RawInput {
                time: Some(self.time),
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..RawInput::default()
            };
            let mut sub_open = false;
            let mut entry = None;
            let mut second = None;
            let two = self.two;
            let mut out = self.ctx.run_ui(input, |ui| {
                egui::containers::menu::MenuButton::new("Menu").ui(ui, |ui| {
                    let r = menu_button(ui, "Sub", |ui| {
                        ui.label("inside");
                    });
                    sub_open = r.inner.is_some();
                    entry = Some(r.response.rect);
                    if two {
                        let r = menu_button(ui, "Other", |ui| {
                            ui.label("other inside");
                        });
                        second = Some((r.inner.is_some(), r.response.rect));
                    }
                });
            });
            out.textures_delta.clear();
            if entry.is_some() {
                self.entry = entry;
            }
            if let Some((open, rect)) = second {
                self.second = Some(rect);
                self.second_open = open;
            }
            sub_open
        }
    }

    fn harness() -> Harness {
        harness_with(false)
    }

    fn harness_with(two: bool) -> Harness {
        let ctx = egui::Context::default();
        set_submenu_popup_delay(&ctx, 225);
        let mut h = Harness {
            ctx,
            time: 0.0,
            entry: None,
            second: None,
            two,
            second_open: false,
        };
        // Open the menu with a click on its button at (10, 10).
        let at = Pos2::new(15.0, 8.0);
        h.frame(vec![Event::PointerMoved(at)]);
        h.time += 0.05;
        h.frame(vec![click(at, true)]);
        h.time += 0.05;
        h.frame(vec![click(at, false)]);
        h.time += 0.05;
        h.frame(vec![]);
        h
    }

    fn click(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    // Qt: Qt's SH_Menu_SubMenuPopupDelay, item 388
    #[test]
    fn a_submenu_opens_after_the_qt_delay_not_on_the_first_hovered_frame() {
        let mut h = harness();
        let entry = h.entry.expect("the menu is open");
        let at = entry.center();
        h.time += 0.05;
        let start = h.time;
        assert!(!h.frame(vec![Event::PointerMoved(at)]));
        let mut opened = None;
        for _ in 0..60 {
            h.time += 1.0 / 120.0;
            if h.frame(vec![]) {
                opened = Some(h.time - start);
                break;
            }
        }
        let opened = opened.expect("the submenu opens");
        assert!(
            (0.225..0.225 + 1.0 / 120.0 + 1e-9).contains(&opened),
            "opened after {opened} s"
        );
    }

    #[test]
    fn a_click_on_the_entry_opens_it_at_once() {
        let mut h = harness();
        let at = h.entry.expect("open").center();
        h.time += 0.01;
        h.frame(vec![Event::PointerMoved(at), click(at, true)]);
        h.time += 0.01;
        assert!(h.frame(vec![click(at, false)]));
    }

    // Qt: QMenuPrivate::setCurrentAction keeps the open submenu until the
    // next one's delay is over (QMenu::internalDelayedPopup swaps them).
    #[test]
    fn moving_to_another_submenu_entry_keeps_the_open_one_until_the_swap() {
        let mut h = harness_with(true);
        let a = h.entry.expect("open").center();
        h.time += 0.01;
        h.frame(vec![Event::PointerMoved(a), click(a, true)]);
        h.time += 0.01;
        assert!(h.frame(vec![click(a, false)]), "A opens on a click");
        let b = h.second.expect("two entries").center();
        h.time += 0.01;
        let start = h.time;
        h.frame(vec![Event::PointerMoved(b)]);
        let mut swapped = None;
        for _ in 0..60 {
            h.time += 1.0 / 120.0;
            let a_open = h.frame(vec![]);
            if h.second_open {
                swapped = Some(h.time - start);
                break;
            }
            assert!(a_open, "A stays up while B waits ({} s)", h.time - start);
        }
        let swapped = swapped.expect("B opens");
        assert!(
            (0.225..0.225 + 2.0 / 120.0 + 1e-9).contains(&swapped),
            "after {swapped} s"
        );
        h.time += 1.0 / 120.0;
        assert!(!h.frame(vec![]), "B replaced A");
        assert!(h.second_open);
    }

    fn key(key: egui::Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    // Qt: QMenu::mouseMoveEvent starts the delayed popup; a pointer that
    // rests (after keyboard navigation, or under a menu that opened beneath
    // it) does nothing until it moves (hasMouseMoved).
    #[test]
    fn a_resting_pointer_opens_nothing_until_it_moves() {
        let mut h = harness_with(true);
        let b = h.second.expect("two entries").center();
        h.time += 0.01;
        h.frame(vec![Event::PointerMoved(b)]);
        // Keyboard navigation before B's delay is over stops its clock.
        h.time += 0.05;
        h.frame(vec![key(egui::Key::ArrowLeft)]);
        for _ in 0..120 {
            h.time += 1.0 / 120.0;
            h.frame(vec![]);
            assert!(!h.second_open, "a still pointer opened B");
        }
        // A move starts it again: B opens after the delay.
        h.time += 1.0 / 120.0;
        let start = h.time;
        h.frame(vec![Event::PointerMoved(b + egui::vec2(1.0, 0.0))]);
        let mut opened = None;
        for _ in 0..60 {
            h.time += 1.0 / 120.0;
            h.frame(vec![]);
            if h.second_open {
                opened = Some(h.time - start);
                break;
            }
        }
        let opened = opened.expect("B opens after a move");
        assert!(
            (0.225..0.225 + 2.0 / 120.0 + 1e-9).contains(&opened),
            "after {opened} s"
        );
    }
}
