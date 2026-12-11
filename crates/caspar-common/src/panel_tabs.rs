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

use egui::{Color32, Rect, Role, Sense, Stroke, Ui, Vec2, WidgetInfo};

use crate::accessible::Accessible;

/// The colours a panel's tab bar is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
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
    /// Curve's and Light's boxed tabs and framed pane; `None` for Flat.
    pub boxed: Option<BoxedTabs>,
    /// The panels' `QSlider` (the Preview's seek bar).
    pub slider: SliderColors,
    /// Text on a `QToolButton` (the Preview's ▶ and ■).
    pub button_glyph: Color32,
}

/// `QSlider::groove`, `::sub-page` and `::handle` as the theme draws a
/// horizontal slider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderColors {
    /// `QSlider::groove { background-color }`.
    pub groove: Color32,
    /// `QSlider::groove { border-color }`.
    pub groove_border: Color32,
    /// `QSlider::sub-page { background-color }`: left of the handle.
    pub sub_page: Color32,
    /// `QSlider::groove { border-radius }`.
    pub radius: f32,
    /// `QSlider::handle { background-color }`.
    pub handle: Gradient,
    /// `QSlider::handle:hover { background-color }`.
    pub handle_hover: Gradient,
    /// `QSlider::handle { border-color }`.
    pub handle_border: Color32,
    /// `QSlider::handle:hover { border-color }`.
    pub handle_hover_border: Color32,
}

impl Default for SliderColors {
    /// Flat's.
    fn default() -> Self {
        Self {
            groove: Color32::from_rgb(28, 28, 28),
            groove_border: Color32::from_rgb(65, 65, 65),
            sub_page: Color32::from_rgb(70, 115, 195),
            radius: 0.0,
            handle: Gradient::solid(Color32::from_rgb(45, 45, 45)),
            handle_hover: Gradient::solid(Color32::from_rgb(45, 45, 45)),
            handle_border: Color32::from_rgb(65, 65, 65),
            handle_hover_border: Color32::from_rgb(70, 115, 195),
        }
    }
}

/// A two-stop vertical gradient, `qlineargradient(x1:0, y1:1, x2:0, y2:0,
/// stop:0 bottom, stop:1 top)` as the style sheets write their tabs and
/// buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gradient {
    /// The colour at the top edge.
    pub top: Color32,
    /// The colour at the bottom edge.
    pub bottom: Color32,
}

impl Gradient {
    /// One colour all the way down.
    pub const fn solid(c: Color32) -> Self {
        Self { top: c, bottom: c }
    }

    /// Fills `rect` a row at a time, each row the colour at its middle, as
    /// `QLinearGradient` paints over the widget's bounding box.
    pub fn paint(&self, painter: &egui::Painter, rect: Rect) {
        self.paint_part(painter, rect, rect);
    }

    /// Fills the rows of `part` with the gradient laid over `over`: a widget
    /// whose border covers some of its bounding box (a `QToolBox` page
    /// button) still has its brush spread over the whole box.
    pub fn paint_part(&self, painter: &egui::Painter, over: Rect, part: Rect) {
        if self.top == self.bottom {
            painter.rect_filled(part, 0.0, self.top);
            return;
        }
        let rows = over.height().round().max(1.0) as usize;
        let mut mesh = egui::Mesh::default();
        for row in 0..rows {
            let t = (row as f32 + 0.5) / rows as f32;
            let y0 = over.top() + row as f32;
            let y1 = (y0 + 1.0).min(over.bottom());
            if y1 <= part.top() || y0 >= part.bottom() {
                continue;
            }
            mesh.add_colored_rect(
                Rect::from_min_max(
                    egui::pos2(part.left(), y0.max(part.top())),
                    egui::pos2(part.right(), y1.min(part.bottom())),
                ),
                lerp(self.top, self.bottom, t),
            );
        }
        painter.add(mesh);
    }
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

/// Curve's and Light's `QTabBar::tab` and `QTabWidget::pane`: tabs boxed in a
/// 1 px border with rounded top corners, 20 px padding, a gradient fill,
/// overlapping their neighbours by a pixel (`margin-left: -1px`); the
/// selected one open at the bottom; the pane a 1 px box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxedTabs {
    /// `QTabBar::tab { border-color }`.
    pub border: Color32,
    /// `QTabBar::tab { border-top-left-radius }`.
    pub radius: f32,
    /// `padding-left` / `padding-right`.
    pub pad_x: f32,
    /// A tab's top: `border-width + padding-top + min-height`.
    pub head: f32,
    /// Below an unselected tab's title: `padding-bottom` of
    /// `QTabBar::tab:!selected` and its bottom border.
    pub below: f32,
    /// Below the selected title with the default rule
    /// (`QTabBar::tab:selected { padding-bottom }`, no bottom border).
    pub below_selected: f32,
    /// Below the selected title where the panel's own rule sets it
    /// (`#tabWidgetLive QTabBar::tab:selected { padding-bottom: 3px }`).
    pub below_selected_own: f32,
    /// `QTabBar::tab { background-color }`.
    pub tab: Gradient,
    /// `QTabBar::tab:selected { background-color }`.
    pub selected: Gradient,
    /// `QTabBar::tab:!selected:hover { background-color }`.
    pub hover: Gradient,
    /// `#tabWidgetAudioLevels QTabBar::tab:selected { background-color }`.
    pub own_selected: Color32,
    /// `QTabWidget::pane { border-color }`.
    pub pane_border: Color32,
    /// `QToolButton { background-color }`: the corner button.
    pub button: Gradient,
    /// `QToolButton:hover { background-color }`.
    pub button_hover: Gradient,
    /// `#toolButtonLiveDropdown { image }`: the Live panel's corner button is
    /// a bare picture in these themes.
    pub live_button_image: bool,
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
            boxed: None,
            slider: SliderColors::default(),
            button_glyph: Color32::from_rgb(255, 255, 255),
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

/// Settings > Appearance header colours for the tab bar being drawn
/// (`WidgetHeaderCSS::generate`: `QTabWidget::pane { border-top-color }`
/// and `QTabBar::tab:selected { background-color; color }`). `None` keeps
/// the theme's colour. A host sets them round a panel with [`with_header`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeaderColors {
    /// The line under the bar.
    pub line: Option<Color32>,
    /// The selected tab's fill.
    pub block: Option<Color32>,
    /// The selected tab's text.
    pub text: Option<Color32>,
    /// `block` comes from the panel's own `#tabWidget… QTabBar::tab:selected`
    /// rule, which beats a transparent tab rule of the panel's style sheet
    /// ([`TabBar::plain_selected`]); the master colour does not.
    pub own_block: bool,
}

fn header_id() -> egui::Id {
    egui::Id::unique("caspar_common::panel_tabs::header")
}

/// Runs `add` with `header` as the colours of any [`TabBar`] it draws, then
/// puts back what was set before.
pub fn with_header<R>(ctx: &egui::Context, header: HeaderColors, add: impl FnOnce() -> R) -> R {
    let previous = ctx.data(|d| d.get_temp::<HeaderColors>(header_id()));
    ctx.data_mut(|d| d.insert_temp(header_id(), header));
    let result = add();
    ctx.data_mut(|d| match previous {
        Some(h) => {
            d.insert_temp(header_id(), h);
        }
        None => d.remove::<HeaderColors>(header_id()),
    });
    result
}

/// The header colours set by [`with_header`], if any.
pub fn header(ctx: &egui::Context) -> HeaderColors {
    ctx.data(|d| d.get_temp(header_id())).unwrap_or_default()
}

/// One panel's tab bar.
pub struct TabBar<'a> {
    labels: &'a [String],
    current: usize,
    highlight_selected: bool,
    height: f32,
    live_button: bool,
    /// Rows over the tabs: 1 where the panel's layout leaves one (Live,
    /// Preview, Audio Levels, NDI), 0 for a tab widget at its widget's top.
    gap: f32,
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
            live_button: false,
            gap: 1.0,
        }
    }

    /// The Live panel's corner button (`#toolButtonLiveDropdown`), which
    /// Curve and Light draw as a bare `Dropdown.png`.
    pub fn live_button(mut self) -> Self {
        self.live_button = true;
        self
    }

    /// The selected tab is not filled: `#tabWidgetLive QTabBar::tab`,
    /// `#tabWidgetPreview QTabBar::tab` set `background-color: transparent`
    /// and their `:selected` rule sets none.
    pub fn plain_selected(mut self) -> Self {
        self.highlight_selected = false;
        self
    }

    /// No free row over the tabs: the tab widget is at the very top of its
    /// panel (`LibraryWidget`'s `tabWidgetLibrary`, in a layout without
    /// margins), so the bar is a row shorter than the media panels'.
    pub fn flush_top(mut self) -> Self {
        self.gap = 0.0;
        self
    }

    /// The bar's height above the line, 23 by default. The NDI panel's tabs
    /// have no rule of their own and are one pixel shorter.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// How tall [`TabBar::show`] draws the bar in `ui`'s theme, the pane's
    /// line included: for a panel that reserves the bar's room first and
    /// draws it last (so its corner button is last in the Tab order, as the
    /// constructor adds it).
    pub fn total_height(&self, ui: &Ui) -> f32 {
        let Some(boxed) = colors(ui.ctx()).boxed else {
            return self.flat_height() + 1.0;
        };
        let overlap = self.height < 23.0;
        let below_selected = if overlap {
            boxed.below_selected
        } else {
            boxed.below_selected_own
        };
        let tab_h = boxed.head
            + if self.labels.len() > 1 {
                boxed.below.max(below_selected)
            } else {
                below_selected
            };
        self.gap + tab_h + if overlap { 0.0 } else { 1.0 }
    }

    /// Flat: the bar's height above the line, the free row over the tabs
    /// included (the tabs fill the rest).
    fn flat_height(&self) -> f32 {
        self.height - 1.0 + self.gap
    }

    /// Draws the bar across the width of `ui`, the line under it, and the
    /// corner button, whose menu `menu` fills.
    pub fn show(self, ui: &mut Ui, menu: impl FnOnce(&mut Ui)) -> TabBarResponse {
        let colors = colors(ui.ctx());
        if let Some(boxed) = colors.boxed {
            return self.show_boxed(ui, &colors, &boxed, menu);
        }
        let header = header(ui.ctx());
        let width = ui.available_width();
        let height = self.flat_height();
        let (bar, _) = ui.allocate_exact_size(Vec2::new(width, height + 1.0), Sense::hover());
        let painter = ui.painter_at(bar);
        painter.rect_filled(bar, 0.0, colors.window);
        // `QTabWidget::pane { border-top-color }`, under the tabs.
        let line_y = bar.bottom() - 0.5;
        painter.line_segment(
            [
                egui::pos2(bar.left(), line_y),
                egui::pos2(bar.right(), line_y),
            ],
            Stroke::new(1.0, header.line.unwrap_or(colors.pane_line)),
        );
        let selected_text = header.text.unwrap_or(colors.selected_text);
        // The selected tab's fill: the theme's (or the header colour) unless
        // the panel's own rule makes its tabs transparent, which only the
        // panel's own header colour beats.
        let selected_fill = if self.highlight_selected {
            Some(header.block.unwrap_or(colors.tab_selected))
        } else {
            header.block.filter(|_| header.own_block)
        };

        let mut response = TabBarResponse::default();
        let font = egui::TextStyle::Body.resolve(ui.style());
        let widths: Vec<f32> = self
            .labels
            .iter()
            .map(|label| {
                ui.painter()
                    .layout_no_wrap(label.clone(), font.clone(), Color32::PLACEHOLDER)
                    .size()
                    .x
                    + 2.0 * TAB_PADDING
            })
            .collect();
        let scroll = Scroll::new(ui, &widths, 0.0, bar.width() - BUTTON_SIZE, self.current);
        let tabs_clip = Rect::from_min_max(
            bar.min,
            egui::pos2(bar.left() + scroll.visible, bar.bottom()),
        );
        let painter = painter.with_clip_rect(tabs_clip);
        let mut x = bar.left() - scroll.offset;
        for (index, label) in self.labels.iter().enumerate() {
            if index < scroll.first {
                x += widths[index];
                continue;
            }
            let selected = index == self.current;
            let text_colour = if selected {
                selected_text
            } else {
                colors.text_dim
            };
            let galley = ui
                .painter()
                .layout_no_wrap(label.clone(), font.clone(), text_colour);
            let tab = Rect::from_min_size(
                egui::pos2(x, bar.top()),
                Vec2::new(galley.size().x + 2.0 * TAB_PADDING, height),
            );
            let tab_response = ui.interact(
                tab.intersect(tabs_clip),
                ui.scope_id().with(("panel_tab", index)),
                Sense::click(),
            );
            let label_for_info = label.clone();
            tab_response
                .widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, &label_for_info));
            if let Some(fill) = selected_fill.filter(|_| selected) {
                painter.rect_filled(tab, 0.0, fill);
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
        scroll.buttons(ui, &colors, bar.left(), bar.top(), height - 1.0);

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
                    .config(crate::menu::config(ui.ctx()))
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
        menu_glyph(ui.painter(), shown.rect, colors.button_text);
        // The tab page starts right under the line.
        ui.add_space(-ui.spacing().item_spacing.y);
        response
    }
}

impl TabBar<'_> {
    /// Curve and Light: boxed tabs over a framed pane.
    fn show_boxed(
        self,
        ui: &mut Ui,
        colors: &TabBarColors,
        boxed: &BoxedTabs,
        menu: impl FnOnce(&mut Ui),
    ) -> TabBarResponse {
        // A panel with its own `::pane` rule (`top: 0px`) has the pane's top
        // border under the tabs; the NDI panel has none, so the default
        // `top: -1px` puts it on the tabs' last row, under the selected one.
        let overlap = self.height < 23.0;
        // Every tab stretches to the tallest: the selected one is shorter
        // or taller than the others by its own bottom padding.
        let below_selected = if overlap {
            boxed.below_selected
        } else {
            boxed.below_selected_own
        };
        let tab_h = boxed.head
            + if self.labels.len() > 1 {
                boxed.below.max(below_selected)
            } else {
                below_selected
            };
        // With its own rule (`top: 0px`) the pane's top border is a row of
        // its own under the tabs.
        let mut total = self.gap + tab_h + if overlap { 0.0 } else { 1.0 };
        // A collapsed panel is one row shorter than the bar: Qt then keeps
        // the pane's line on the last row, under the selected tab.
        let squeezed = ui.available_height() < total && ui.available_height() >= total - 1.0;
        if squeezed {
            total -= 1.0;
        }
        let width = ui.available_width();
        let (bar, _) = ui.allocate_exact_size(Vec2::new(width, total), Sense::hover());
        let painter = ui.painter_at(bar);
        painter.rect_filled(bar, 0.0, colors.window);
        let line = Rect::from_min_size(
            egui::pos2(
                bar.left(),
                bar.top() + self.gap + tab_h
                    - if overlap { 1.0 } else { 0.0 }
                    - if squeezed { 1.0 } else { 0.0 },
            ),
            Vec2::new(bar.width(), 1.0),
        );
        let header = header(ui.ctx());
        painter.rect_filled(line, 0.0, header.line.unwrap_or(boxed.pane_border));

        let mut response = TabBarResponse::default();
        let font = egui::TextStyle::Body.resolve(ui.style());
        let top = bar.top() + self.gap;
        let galleys: Vec<_> = self
            .labels
            .iter()
            .map(|label| {
                ui.painter()
                    .layout_no_wrap(label.clone(), font.clone(), Color32::PLACEHOLDER)
            })
            .collect();
        let widths: Vec<f32> = galleys
            .iter()
            .map(|g| g.size().x.round() + 2.0 * boxed.pad_x + 2.0)
            .collect();
        let scroll = Scroll::new(ui, &widths, 1.0, bar.width() - BUTTON_SIZE, self.current);
        let tabs_clip = Rect::from_min_max(
            bar.min,
            egui::pos2(bar.left() + scroll.visible, bar.bottom()),
        );
        let full_painter = painter.clone();
        let painter = painter.with_clip_rect(tabs_clip);
        let mut x = bar.left() - scroll.offset;
        let mut tabs = Vec::new();
        for (index, galley) in galleys.into_iter().enumerate() {
            let w = widths[index];
            if index > 0 {
                x -= 1.0; // margin-left: -1px
            }
            if index < scroll.first {
                x += w;
                continue;
            }
            let tab = Rect::from_min_size(egui::pos2(x, top), Vec2::new(w, tab_h));
            x = tab.right();
            tabs.push((index, tab, galley));
        }
        // The selected tab last, over its neighbours' borders.
        tabs.sort_by_key(|(index, _, _)| *index == self.current);
        for (index, tab, galley) in tabs {
            let selected = index == self.current;
            let tab_response = ui.interact(
                tab.intersect(tabs_clip),
                ui.scope_id().with(("panel_tab", index)),
                Sense::click(),
            );
            let label_for_info = self.labels[index].clone();
            tab_response
                .widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, &label_for_info));
            let fill = if selected {
                if self.highlight_selected && !overlap {
                    // The panel's own `:selected` rule: only its own header
                    // colour beats it.
                    match header.block.filter(|_| header.own_block) {
                        Some(block) => Gradient::solid(block),
                        None => Gradient::solid(boxed.own_selected),
                    }
                } else {
                    // The theme's `QTabBar::tab:selected`; the header
                    // colours come after it in the style sheet.
                    header.block.map_or(boxed.selected, Gradient::solid)
                }
            } else if tab_response.hovered() {
                boxed.hover
            } else {
                boxed.tab
            };
            // The selected tab is open at the bottom, joining the pane.
            let body = tab;
            fill.paint(
                &painter,
                body.shrink2(Vec2::new(1.0, 0.0))
                    .with_min_y(body.top() + 1.0),
            );
            boxed_border(&painter, body, boxed.border, colors.window, !selected);
            // Qt centres the title in the tab's contents rectangle: inside
            // the borders and the padding (2 px on top; 3 below a selected
            // tab with its panel's own rule, 5 with the default one, 4 below
            // the others, which also have their bottom border).
            let below = if selected {
                below_selected
            } else {
                boxed.below
            };
            let content_top = tab.top() + 1.0 + 2.0;
            let content_bottom = body.bottom() - below;
            let text_colour = if selected {
                header.text.unwrap_or(colors.selected_text)
            } else if tab_response.hovered() {
                colors.selected_text
            } else {
                colors.text_dim
            };
            let pos = egui::pos2(
                (tab.center().x - galley.size().x / 2.0).round(),
                ((content_top + content_bottom) / 2.0 - galley.size().y / 2.0).round(),
            );
            painter.galley(pos, galley, text_colour);
            if tab_response.clicked() {
                response.clicked = Some(index);
            }
        }

        scroll.buttons(ui, colors, bar.left(), top, tab_h - 1.0);
        let painter = full_painter;

        // The corner button: flush right, its bottom on the pane's line.
        let button = Rect::from_min_size(
            egui::pos2(bar.right() - BUTTON_SIZE, line.top() - BUTTON_SIZE),
            Vec2::splat(BUTTON_SIZE),
        );
        let mut menu = Some(menu);
        let shown = ui
            .scope_builder(egui::UiBuilder::new().max_rect(button), |ui| {
                ui.spacing_mut().button_padding = Vec2::ZERO;
                let button_widget = egui::Button::new("")
                    .min_size(Vec2::splat(BUTTON_SIZE))
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(0.0);
                egui::containers::menu::MenuButton::from_button(button_widget)
                    .config(crate::menu::config(ui.ctx()))
                    .ui(ui, |ui| {
                        if let Some(menu) = menu.take() {
                            menu(ui);
                        }
                    })
                    .0
            })
            .inner
            .named("Menu");
        let hovered = shown.hovered();
        if self.live_button && boxed.live_button_image {
            // `#toolButtonLiveDropdown`: transparent and borderless; Qt draws
            // the style sheet's picture 2 px right of and below the middle,
            // and the button's "≡" over it.
            dropdown_image(ui, shown.rect.translate(Vec2::splat(2.0)), hovered);
        } else {
            let fill = if hovered {
                boxed.button_hover
            } else {
                boxed.button
            };
            fill.paint(&painter, shown.rect.shrink(1.0));
            boxed_border(&painter, shown.rect, boxed.border, colors.window, true);
        }
        menu_glyph(&painter, shown.rect, colors.button_text);
        if overlap {
            ui.add_space(-ui.spacing().item_spacing.y);
        } else {
            // The page ([`pane`]) starts right under the pane's line.
            ui.add_space(line.bottom() - ui.cursor().top());
        }
        response
    }
}

/// The corner button's "≡" as Qt draws the glyph (DejaVu Sans, the
/// fallback for U+2261, at the panel's 12 px, unhinted): three bars over six
/// rows, each row and the bars' last column partly covered. The coverage was
/// read off the C++ client's pictures (Flat and Curve agree).
fn menu_glyph(painter: &egui::Painter, button: Rect, colour: Color32) {
    const ROWS: [f32; 6] = [0.48, 0.59, 0.29, 0.79, 0.08, 1.0];
    // (x offset, width, coverage) across the glyph.
    const COLUMNS: [(f32, f32, f32); 3] = [(0.0, 1.0, 0.98), (1.0, 6.0, 1.0), (7.0, 1.0, 0.52)];
    let left = button.left() + 7.0;
    let top = button.top() + 9.0;
    for (row, cover) in ROWS.iter().enumerate() {
        for (x, width, column_cover) in COLUMNS {
            let run = Rect::from_min_size(
                egui::pos2(left + x, top + row as f32),
                Vec2::new(width, 1.0),
            );
            painter.rect_filled(run, 0.0, colour.gamma_multiply(cover * column_cover));
        }
    }
}

/// `QTabBar`'s scroll buttons: when the tabs do not fit beside the corner
/// button, the bar shows them from `first` on, cut 32 px before its end,
/// where two 16 px wide arrow buttons scroll a tab at a time. The first
/// tab shown is kept per bar; the current tab is scrolled into view as Qt's
/// `makeVisible` does.
struct Scroll {
    id: egui::Id,
    first: usize,
    /// Width of the tabs before `first`.
    offset: f32,
    /// Where the tabs are cut, from the bar's left.
    visible: f32,
    overflow: bool,
    can_right: bool,
}

const SCROLL_BUTTON: f32 = 16.0;

impl Scroll {
    fn new(ui: &Ui, widths: &[f32], overlap: f32, room: f32, current: usize) -> Self {
        let id = ui.scope_id().with("panel_tab_scroll");
        let span = |from: usize, to: usize| -> f32 {
            widths[from..to].iter().sum::<f32>() - overlap * (to - from).saturating_sub(1) as f32
        };
        let n = widths.len();
        let overflow = n > 1 && span(0, n) > room;
        if !overflow {
            return Self {
                id,
                first: 0,
                offset: 0.0,
                visible: room,
                overflow,
                can_right: false,
            };
        }
        let visible = room - 2.0 * SCROLL_BUTTON;
        let (first, shown_current): (usize, usize) =
            ui.data(|d| d.get_temp(id)).unwrap_or((0, usize::MAX));
        let mut first = first.min(n - 1);
        if current != shown_current {
            // A newly selected tab is scrolled into view.
            if current < first {
                first = current;
            }
            while first < current && span(first, current + 1) > visible {
                first += 1;
            }
        }
        ui.data_mut(|d| d.insert_temp(id, (first, current)));
        let offset = if first == 0 {
            0.0
        } else {
            span(0, first) - overlap
        };
        let can_right = span(first, n) > visible;
        Self {
            id,
            first,
            offset,
            visible,
            overflow,
            can_right,
        }
    }

    /// Draws the two buttons (rows `top`..`top + height`) and scrolls on a
    /// click.
    fn buttons(&self, ui: &Ui, colors: &TabBarColors, left: f32, top: f32, height: f32) {
        if !self.overflow {
            return;
        }
        for (k, towards_right) in [(0.0, false), (1.0, true)] {
            let rect = Rect::from_min_size(
                egui::pos2(left + self.visible + k * SCROLL_BUTTON, top),
                Vec2::new(SCROLL_BUTTON, height),
            );
            let enabled = if towards_right {
                self.can_right
            } else {
                self.first > 0
            };
            let response = ui.interact(rect, self.id.with(k as i32), Sense::click());
            let response = response.named(if towards_right {
                "Scroll right"
            } else {
                "Scroll left"
            });
            if enabled {
                tool_button_face(ui, rect, response.hovered());
            } else {
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, colors.window);
                let border = colors.boxed.map_or(colors.button_border, |b| b.border);
                boxed_border(&painter, rect, border, colors.window, true);
            }
            let colour = if enabled {
                colors.button_glyph
            } else {
                colors.text_dim.gamma_multiply(0.6)
            };
            // Qt's arrow: a chevron 4 px wide, 9 px high, in the middle.
            let c = rect.center();
            let (tip, back) = if towards_right {
                (c.x + 2.0, c.x - 2.0)
            } else {
                (c.x - 2.0, c.x + 2.0)
            };
            ui.painter().add(egui::Shape::line(
                vec![
                    egui::pos2(back, c.y - 4.5),
                    egui::pos2(tip, c.y),
                    egui::pos2(back, c.y + 4.5),
                ],
                Stroke::new(1.2, colour),
            ));
            if enabled && response.clicked() {
                let first = if towards_right {
                    self.first + 1
                } else {
                    self.first - 1
                };
                ui.data_mut(|d| {
                    let (_, current) = d.get_temp::<(usize, usize)>(self.id).unwrap_or((0, 0));
                    d.insert_temp(self.id, (first, current));
                });
                ui.ctx().request_repaint();
            }
        }
    }
}

/// One of Curve's or Light's boxed tabs in `rect` (borders included):
/// `fill` inside the 1 px border with rounded top corners, a bottom border
/// where `bottom` is drawn, the corners showing `behind`. For tab bars laid
/// out by their panel (the rundown's).
pub fn paint_boxed_tab(
    painter: &egui::Painter,
    rect: Rect,
    fill: Gradient,
    boxed: &BoxedTabs,
    behind: Color32,
    bottom: bool,
) {
    fill.paint(
        painter,
        rect.shrink2(Vec2::new(1.0, 0.0))
            .with_min_y(rect.top() + 1.0),
    );
    boxed_border(painter, rect, boxed.border, behind, bottom);
}

/// A 1 px border round `rect` with 2 px rounded top corners (and bottom
/// ones where `bottom` is drawn), the corner pixels showing `behind` as Qt's
/// rounded border leaves them.
fn boxed_border(
    painter: &egui::Painter,
    rect: Rect,
    border: Color32,
    behind: Color32,
    bottom: bool,
) {
    let px = |x: f32, y: f32, c: Color32| {
        painter.rect_filled(
            Rect::from_min_size(egui::pos2(x, y), Vec2::splat(1.0)),
            0.0,
            c,
        )
    };
    let (l, r, t, b) = (
        rect.left(),
        rect.right() - 1.0,
        rect.top(),
        rect.bottom() - 1.0,
    );
    let line =
        |a: egui::Pos2, z: egui::Pos2| painter.rect_filled(Rect::from_min_max(a, z), 0.0, border);
    line(egui::pos2(l + 2.0, t), egui::pos2(r - 1.0, t + 1.0));
    let bottom_end = if bottom { b - 1.0 } else { b + 1.0 };
    line(egui::pos2(l, t + 2.0), egui::pos2(l + 1.0, bottom_end));
    line(egui::pos2(r, t + 2.0), egui::pos2(r + 1.0, bottom_end));
    let soft = lerp(border, behind, 0.5);
    px(l, t, behind);
    px(r, t, behind);
    px(l + 1.0, t, soft);
    px(l, t + 1.0, soft);
    px(r - 1.0, t, soft);
    px(r, t + 1.0, soft);
    px(l + 1.0, t + 1.0, border);
    px(r - 1.0, t + 1.0, border);
    if bottom {
        line(egui::pos2(l + 2.0, b), egui::pos2(r - 1.0, b + 1.0));
        px(l, b, behind);
        px(r, b, behind);
        px(l + 1.0, b, soft);
        px(l, b - 1.0, soft);
        px(r - 1.0, b, soft);
        px(r, b - 1.0, soft);
        px(l + 1.0, b - 1.0, border);
        px(r - 1.0, b - 1.0, border);
    }
}

/// `Dropdown.png` (or `DropdownHover.png`), centred in `rect`.
fn dropdown_image(ui: &Ui, rect: Rect, hover: bool) {
    const PLAIN: &[u8] = include_bytes!("../assets/Dropdown.png");
    const HOVER: &[u8] = include_bytes!("../assets/DropdownHover.png");
    let (bytes, key) = if hover {
        (HOVER, "caspar_common::panel_tabs::dropdown_hover")
    } else {
        (PLAIN, "caspar_common::panel_tabs::dropdown")
    };
    let id = egui::Id::unique(key);
    let texture = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(id));
    let texture = match texture {
        Some(texture) => texture,
        None => {
            let Ok(decoded) = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            else {
                return;
            };
            let rgba = decoded.to_rgba8();
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                rgba.as_raw(),
            );
            let texture = ui
                .ctx()
                .load_texture(key, image, egui::TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        }
    };
    let size = texture.resolution_vec2();
    let target = Rect::from_min_size(
        Rect::from_center_size(rect.center(), size).min.round(),
        size,
    );
    let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    ui.painter().image(texture.id(), target, uv, Color32::WHITE);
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
    if let Some(boxed) = colors.boxed {
        return pane_border(&painter, rect, &boxed, colors.window);
    }
    let bottom = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 1.0), rect.max);
    painter.rect_filled(bottom, 0.0, colors.pane_bottom);
    Rect::from_min_max(
        egui::pos2(rect.left() + 1.0, rect.top()),
        egui::pos2(rect.right() - 1.0, rect.bottom() - 1.0),
    )
}

/// `QTabWidget::pane`'s 1 px box in Curve and Light: left, right and bottom
/// edges (the top one is the tab bar's line), the bottom corners rounded.
/// Returns the inside.
fn pane_border(painter: &egui::Painter, rect: Rect, boxed: &BoxedTabs, window: Color32) -> Rect {
    open_top_border(painter, rect, boxed.pane_border, window)
}

/// A 1 px `border` round `rect`'s left, right and bottom edges with Qt's
/// 2 px-radius bottom corners blended into `window` (the top edge is left
/// to the tab bar's line above), as a style sheet's `border-radius: 2px`
/// box under a tab row draws. Returns the inside.
pub fn open_top_border(
    painter: &egui::Painter,
    rect: Rect,
    border: Color32,
    window: Color32,
) -> Rect {
    let line =
        |a: egui::Pos2, z: egui::Pos2| painter.rect_filled(Rect::from_min_max(a, z), 0.0, border);
    line(
        rect.left_top(),
        egui::pos2(rect.left() + 1.0, rect.bottom() - 2.0),
    );
    line(
        egui::pos2(rect.right() - 1.0, rect.top()),
        egui::pos2(rect.right(), rect.bottom() - 2.0),
    );
    line(
        egui::pos2(rect.left() + 2.0, rect.bottom() - 1.0),
        egui::pos2(rect.right() - 2.0, rect.bottom()),
    );
    let soft = lerp(border, window, 0.5);
    for (x, y, c) in [
        (rect.left(), rect.bottom() - 1.0, window),
        (rect.right() - 1.0, rect.bottom() - 1.0, window),
        (rect.left() + 1.0, rect.bottom() - 1.0, soft),
        (rect.left(), rect.bottom() - 2.0, soft),
        (rect.right() - 2.0, rect.bottom() - 1.0, soft),
        (rect.right() - 1.0, rect.bottom() - 2.0, soft),
        (rect.left() + 1.0, rect.bottom() - 2.0, border),
        (rect.right() - 2.0, rect.bottom() - 2.0, border),
    ] {
        painter.rect_filled(
            Rect::from_min_size(egui::pos2(x, y), Vec2::splat(1.0)),
            0.0,
            c,
        );
    }
    Rect::from_min_max(
        egui::pos2(rect.left() + 1.0, rect.top()),
        egui::pos2(rect.right() - 1.0, rect.bottom() - 1.0),
    )
}

/// For a page that paints its own background (the NDI grid): in Curve and
/// Light, draws the pane's box round the rest of `ui` and returns its
/// inside; in Flat, whose pane border is transparent, the rest of `ui`.
pub fn framed_page(ui: &Ui) -> Rect {
    let rect = ui.available_rect_before_wrap();
    let colors = colors(ui.ctx());
    match colors.boxed {
        Some(boxed) => pane_border(&ui.painter_at(rect), rect, &boxed, colors.window),
        None => rect,
    }
}

/// A `QToolButton` face as the theme draws it: Flat's square box, Curve's
/// and Light's rounded gradient. `hovered` uses the `:hover` rule.
pub fn tool_button_face(ui: &Ui, rect: Rect, hovered: bool) {
    let colors = colors(ui.ctx());
    let painter = ui.painter_at(rect);
    match colors.boxed {
        Some(boxed) => {
            let fill = if hovered {
                boxed.button_hover
            } else {
                boxed.button
            };
            fill.paint(&painter, rect.shrink(1.0));
            boxed_border(&painter, rect, boxed.border, colors.window, true);
        }
        None => {
            painter.rect_filled(rect, 0.0, colors.button_fill);
            let border = if hovered {
                colors.button_hover_border
            } else {
                colors.button_border
            };
            painter.rect_stroke(
                rect.shrink(0.5),
                0.0,
                Stroke::new(1.0, border),
                egui::StrokeKind::Middle,
            );
        }
    }
}

/// A horizontal `QSlider` from 0 to `max` in `rect` (15 px high in the
/// Preview): the 5 px groove across the middle, the part left of the handle
/// in `::sub-page`'s colour, and the 8 x 15 handle. Dragging or clicking
/// moves `value`; the response is the slider's.
pub fn slider(ui: &mut Ui, rect: Rect, value: &mut i64, max: i64, id: egui::Id) -> egui::Response {
    const HANDLE: f32 = 8.0;
    let colors = colors(ui.ctx()).slider;
    let mut response = ui.interact(rect, id, Sense::click_and_drag());
    let span = (rect.width() - 2.0 - HANDLE).max(1.0);
    let max = max.max(0);
    if let Some(pointer) = response.interact_pointer_pos() {
        if response.dragged() || response.clicked() {
            let t = ((pointer.x - rect.left() - 1.0 - HANDLE / 2.0) / span).clamp(0.0, 1.0);
            let new = (t as f64 * max as f64).round() as i64;
            if new != *value {
                *value = new;
                response.mark_changed();
            }
        }
    }
    let t = if max > 0 {
        (*value).clamp(0, max) as f32 / max as f32
    } else {
        0.0
    };
    let handle_x = (rect.left() + 1.0 + span * t).round();
    let painter = ui.painter_at(rect);
    let groove = Rect::from_min_size(
        egui::pos2(rect.left(), (rect.center().y - 2.5).round()),
        Vec2::new(rect.width(), 5.0),
    );
    painter.rect_filled(groove, colors.radius, colors.groove_border);
    painter.rect_filled(
        groove.shrink(1.0),
        (colors.radius - 1.0).max(0.0),
        colors.groove,
    );
    if handle_x > groove.left() + 1.0 {
        let sub = Rect::from_min_max(
            egui::pos2(groove.left() + 1.0, groove.top() + 1.0),
            egui::pos2(handle_x, groove.bottom() - 1.0),
        );
        painter.rect_filled(sub, 0.0, colors.sub_page);
    }
    let hovered = response.hovered() || response.dragged();
    let handle = Rect::from_min_size(
        egui::pos2(handle_x, rect.top()),
        Vec2::new(HANDLE, rect.height()),
    );
    painter.rect_filled(
        handle,
        0.0,
        if hovered {
            colors.handle_hover_border
        } else {
            colors.handle_border
        },
    );
    let fill = if hovered {
        colors.handle_hover
    } else {
        colors.handle
    };
    fill.paint(&painter, handle.shrink(1.0));
    response
}

/// Qt's "Consolas, monospace" at `size` (`QtMono` / `QtMonoBold`, which the
/// theme loads from the system), or egui's monospace where it is not loaded.
pub fn qt_mono_font(ui: &Ui, size: f32, bold: bool) -> egui::FontId {
    let family = egui::FontFamily::Name(if bold { "QtMonoBold" } else { "QtMono" }.into());
    if ui.fonts(|f| f.definitions().families.contains_key(&family)) {
        egui::FontId::new(size, family)
    } else {
        egui::FontId::monospace(size)
    }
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
