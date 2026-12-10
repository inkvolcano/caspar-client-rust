//! The tab bar at the top of a side panel: the `QTabWidget` that Live,
//! Preview, Audio Levels and NDI put their content in (`tabWidgetLive`,
//! `tabWidgetPreview`, `tabWidgetAudioLevels`, `tabWidgetNdi`), with the
//! 22 by 22 "≡" corner button that opens the panel's menu.
//!
//! Drawn the way the theme's style sheet draws it (`QTabBar::tab`,
//! `QTabWidget::pane`): tabs padded 10 px left and right, the selected one
//! filled with the theme's tab colour where the panel's own rule does not
//! make it transparent, unselected tabs in the dim text colour, and the
//! pane's 1 px top border under the whole bar. The corner button is the
//! style sheet's `QToolButton`: a square with a 1 px border.
//!
//! The colours come from the window's theme, which stores them in the egui
//! context with [`set_colors`]; without one, Flat's are used.
//!
//! Under a dock tab (`caspar_widgets::in_tab`) a bar with one tab is not
//! drawn: the dock's tab carries the title and the ≡ goes in its corner.
//! Audio Levels' channel tabs are content and stay.

use egui::{Color32, Rect, Role, Sense, Stroke, Ui, Vec2, WidgetInfo};

use crate::accessible::Accessible;

/// The colours a panel's tab bar is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabBarColors {
    /// `QWidget { background-color }`: behind the tabs.
    pub window: Color32,
    /// `QTabBar::tab:selected { background-color }`.
    pub tab_selected: Color32,
    /// `QTabWidget::pane { border-top-color }`: the line under the bar.
    pub pane_line: Color32,
    /// `#tabWidgetLive::pane { background-color }`: the tab page.
    pub pane: Color32,
    /// `#tabWidgetLive::pane { border-bottom-color }`.
    pub pane_bottom: Color32,
    /// Text on the selected tab.
    pub selected_text: Color32,
    /// `QTabBar::tab:!selected { color }`.
    pub text_dim: Color32,
    /// The corner button's border (`QToolButton { border-color }`).
    pub button_border: Color32,
    /// The corner button's border under the mouse (`QToolButton:hover`).
    pub button_hover_border: Color32,
    /// The corner button's fill (`QToolButton { background-color }`).
    pub button_fill: Color32,
    /// The corner button's "≡".
    pub button_text: Color32,
}

impl Default for TabBarColors {
    /// Flat's, as `Stylesheets/Flat/Default.css` sets them.
    fn default() -> Self {
        Self {
            window: Color32::from_rgb(45, 45, 45),
            tab_selected: Color32::from_rgb(70, 115, 195),
            pane_line: Color32::from_rgb(70, 115, 195),
            pane: Color32::from_rgb(35, 35, 35),
            pane_bottom: Color32::from_rgb(45, 45, 45),
            selected_text: Color32::from_rgb(220, 220, 220),
            text_dim: Color32::from_rgb(190, 190, 190),
            button_border: Color32::from_rgb(65, 65, 65),
            button_hover_border: Color32::from_rgb(70, 115, 195),
            button_fill: Color32::from_rgb(35, 35, 35),
            button_text: Color32::from_rgb(160, 160, 160),
        }
    }
}

fn colors_id() -> egui::Id {
    egui::Id::unique("caspar_common::panel_tabs::colors")
}

/// Stores the theme's tab bar colours for every panel to draw with.
pub fn set_colors(ctx: &egui::Context, colors: TabBarColors) {
    ctx.data_mut(|d| d.insert_temp(colors_id(), colors));
}

/// The tab bar colours the theme stored, or Flat's.
pub fn colors(ctx: &egui::Context) -> TabBarColors {
    ctx.data(|d| d.get_temp(colors_id())).unwrap_or_default()
}

/// One panel's tab bar.
pub struct TabBar<'a> {
    labels: &'a [String],
    current: usize,
    highlight_selected: bool,
    height: f32,
}

/// What happened on the bar this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabBarResponse {
    /// The tab clicked, if any.
    pub clicked: Option<usize>,
}

/// A tab's padding left and right (`QTabBar::tab { padding-left: 10px }`).
pub const TAB_PADDING: f32 = 10.0;
/// The corner button's side (`setFixedSize(22, 22)`).
pub const BUTTON_SIZE: f32 = 22.0;

impl<'a> TabBar<'a> {
    /// A bar with these tabs, `current` selected. The selected tab is filled
    /// (`QTabBar::tab:selected`); use [`TabBar::plain_selected`] where the
    /// panel's rule makes it transparent.
    pub fn new(labels: &'a [String], current: usize) -> Self {
        Self {
            labels,
            current,
            highlight_selected: true,
            height: 23.0,
        }
    }

    /// The selected tab is not filled: `#tabWidgetLive QTabBar::tab`,
    /// `#tabWidgetPreview QTabBar::tab` set `background-color: transparent`
    /// and their `:selected` rule sets none.
    pub fn plain_selected(mut self) -> Self {
        self.highlight_selected = false;
        self
    }

    /// The bar's height above the line, 23 by default. The NDI panel's tabs
    /// have no rule of their own and are one pixel shorter.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Draws the bar across the width of `ui`, the line under it, and the
    /// corner button, whose menu `menu` fills.
    pub fn show(self, ui: &mut Ui, menu: impl FnOnce(&mut Ui)) -> TabBarResponse {
        // In the window the dock's tab already is this one tab (it names the
        // panel), so the bar would show the title twice: only the menu is
        // drawn, in the dock tab bar's corner (`caspar_widgets::in_tab`).
        if self.labels.len() == 1 && caspar_widgets::tab_menu::tab_bar(ui).is_some() {
            let _ = caspar_widgets::corner_menu(ui, menu);
            return TabBarResponse::default();
        }
        let colors = colors(ui.ctx());
        let width = ui.available_width();
        let (bar, _) = ui.allocate_exact_size(Vec2::new(width, self.height + 1.0), Sense::hover());
        let painter = ui.painter_at(bar);
        painter.rect_filled(bar, 0.0, colors.window);
        // `QTabWidget::pane { border-top-color }`, under the tabs.
        let line_y = bar.bottom() - 0.5;
        painter.line_segment(
            [
                egui::pos2(bar.left(), line_y),
                egui::pos2(bar.right(), line_y),
            ],
            Stroke::new(1.0, colors.pane_line),
        );

        let mut response = TabBarResponse::default();
        let font = egui::TextStyle::Body.resolve(ui.style());
        let mut x = bar.left();
        for (index, label) in self.labels.iter().enumerate() {
            let selected = index == self.current;
            let text_colour = if selected {
                colors.selected_text
            } else {
                colors.text_dim
            };
            let galley = ui
                .painter()
                .layout_no_wrap(label.clone(), font.clone(), text_colour);
            let tab = Rect::from_min_size(
                egui::pos2(x, bar.top()),
                Vec2::new(galley.size().x + 2.0 * TAB_PADDING, self.height),
            );
            let tab_response = ui.interact(
                tab,
                ui.scope_id().with(("panel_tab", index)),
                Sense::click(),
            );
            let label_for_info = label.clone();
            tab_response
                .widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, &label_for_info));
            if selected && self.highlight_selected {
                painter.rect_filled(tab, 0.0, colors.tab_selected);
            }
            let colour = if !selected && tab_response.hovered() {
                colors.selected_text
            } else {
                text_colour
            };
            let pos = egui::pos2(
                (tab.left() + TAB_PADDING).round(),
                (tab.center().y - galley.size().y / 2.0).round(),
            );
            painter.galley(pos, galley, colour);
            if tab_response.clicked() {
                response.clicked = Some(index);
            }
            x = tab.right();
        }

        // The corner button: flush right, its bottom border on the line.
        let button = Rect::from_min_size(
            egui::pos2(bar.right() - BUTTON_SIZE, bar.bottom() - BUTTON_SIZE),
            Vec2::splat(BUTTON_SIZE),
        );
        let mut menu = Some(menu);
        let shown = ui
            .scope_builder(egui::UiBuilder::new().max_rect(button), |ui| {
                ui.spacing_mut().button_padding = Vec2::ZERO;
                let button_widget = egui::Button::new("")
                    .min_size(Vec2::splat(BUTTON_SIZE))
                    .fill(colors.button_fill)
                    .stroke(Stroke::new(1.0, colors.button_border))
                    .corner_radius(0.0);
                egui::containers::menu::MenuButton::from_button(button_widget)
                    .ui(ui, |ui| {
                        if let Some(menu) = menu.take() {
                            menu(ui);
                        }
                    })
                    .0
            })
            .inner
            // The "≡" is painted, so the button has no text to read out.
            .named("Menu");
        if shown.hovered() {
            ui.painter().rect_stroke(
                shown.rect.shrink(0.5),
                0.0,
                Stroke::new(1.0, colors.button_hover_border),
                egui::StrokeKind::Middle,
            );
        }
        // "≡" in Open Sans at the panel's size: three short bars, the top one
        // heavier, a little below the middle.
        let left = shown.rect.left() + 7.0;
        let right = left + 7.0;
        let top = shown.rect.top();
        for (dy, thickness) in [(9.0, 2.0), (12.0, 1.0), (14.0, 1.0)] {
            ui.painter().rect_filled(
                Rect::from_min_max(
                    egui::pos2(left, top + dy),
                    egui::pos2(right, top + dy + thickness),
                ),
                0.0,
                colors.button_text,
            );
        }
        // The tab page starts right under the line.
        ui.add_space(-ui.spacing().item_spacing.y);
        response
    }
}

/// The tab page under the bar (`QTabWidget::pane` with `#tabWidgetLive`'s
/// rule): filled with the page colour, its 1 px left and right borders
/// transparent over it and its bottom border in `pane_bottom`. Takes the
/// rest of `ui` and returns the inside, where the page's own widget goes.
pub fn pane(ui: &mut Ui) -> Rect {
    let colors = colors(ui.ctx());
    let (rect, _) =
        ui.allocate_exact_size(ui.available_size().max(Vec2::splat(3.0)), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, colors.pane);
    let bottom = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 1.0), rect.max);
    painter.rect_filled(bottom, 0.0, colors.pane_bottom);
    Rect::from_min_max(
        egui::pos2(rect.left() + 1.0, rect.top()),
        egui::pos2(rect.right() - 1.0, rect.bottom() - 1.0),
    )
}

/// The window's bold face ("OpenSans-Bold", which the theme loads) at
/// `size`, or the plain one where it is not loaded (tests, examples).
pub fn bold_font(ui: &Ui, size: f32) -> egui::FontId {
    let bold = egui::FontFamily::Name("OpenSans-Bold".into());
    if ui.fonts(|f| f.definitions().families.contains_key(&bold)) {
        egui::FontId::new(size, bold)
    } else {
        egui::FontId::proportional(size)
    }
}
