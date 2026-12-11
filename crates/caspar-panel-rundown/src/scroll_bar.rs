//! The rundown tree's vertical scroll bar, drawn as the original draws its
//! `QScrollBar` under the theme's style sheet, with the two "go to" buttons
//! `RundownTreeWidget::addEdgeButtons` puts at its ends
//! (`addScrollBarWidget(button, Qt::AlignTop / AlignBottom)`, upstream #220).
//!
//! egui's own scroll bars are thin floating bars that show on hover; the
//! original's bar is always there while the rows do not fit
//! (`Qt::ScrollBarAsNeeded`), as wide as the style sheet says, with the
//! go-to buttons in its strip. So the tree's `ScrollArea` hides its bars and
//! this module draws the strip beside it: the buttons here, and between them
//! the same `QScrollBar` every other view has
//! ([`caspar_common::qt_chrome::scroll::bar`], the theme's look, groove,
//! hidden arrows, repeat and right-click menu).
//!
//! Measured on the C++ client (Flat, 100 %): the strip is 16 px
//! (`QScrollBar:vertical { width: 16px; border-left-width: 1px }`), the
//! buttons 14 x 14 at its left (`PM_ScrollBarExtent` of the tree's own
//! style, 14, not the style sheet's width), the track between them, and the
//! handle's 4 px border in the track's colour. In Curve and Light the
//! buttons make the strip 14 px wide.

use caspar_common::qt_chrome::scroll::{bar, Orientation};
use caspar_common::tool_tip::QtToolTip;
use egui::{pos2, vec2, Color32, Mesh, Rect, Sense, Stroke, Ui};

use qtcompat::color::Rgba;

/// The look of the strip: `QScrollBar:vertical`, its `::handle`, its
/// `::add-page`/`::sub-page`, and `QToolButton` for the go-to buttons.
/// The bar between the buttons is painted from the installed
/// [`caspar_common::qt_chrome`] look (the same sheets); the bar fields here
/// give the strip's width and keep the theme's numbers checked by its tests.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollBarStyle {
    /// `QScrollBar:vertical { width }`.
    pub width: f32,
    /// `QScrollBar:vertical { border-left-width }` and its colour (Flat).
    pub border_left: Option<Rgba>,
    /// The page (track) brush, left and right end of a horizontal
    /// gradient (the same colour twice for a solid brush):
    /// `::add-page`/`::sub-page`, or the bar's own background.
    pub page: (Rgba, Rgba),
    /// `::add-page { border-left-width: 1px }` (Curve, Light).
    pub page_border_left: Option<Rgba>,
    /// The handle's brush, left and right end.
    pub handle: (Rgba, Rgba),
    /// `::handle { border-color }`.
    pub handle_border: Rgba,
    /// `::handle { border-*-width }`: top, right, bottom, left.
    pub handle_border_width: [f32; 4],
    /// `::handle { border-radius }`.
    pub handle_radius: f32,
    /// `::handle { min-height }`.
    pub handle_min: f32,
    /// `QToolButton { background-color }`: top and bottom of a vertical
    /// gradient (the same colour twice for a solid brush).
    pub button_fill: (Rgba, Rgba),
    /// `QToolButton { border-color }`.
    pub button_border: Rgba,
    /// `QToolButton:hover { border-color }`.
    pub button_hover: Rgba,
}

impl Default for ScrollBarStyle {
    /// Flat's `Default.css`.
    fn default() -> Self {
        let track = Rgba::new(28, 28, 28, 255);
        let handle = Rgba::new(65, 65, 65, 255);
        ScrollBarStyle {
            width: 16.0,
            border_left: Some(Rgba::new(65, 65, 65, 255)),
            page: (track, track),
            page_border_left: None,
            handle: (handle, handle),
            handle_border: track,
            handle_border_width: [4.0; 4],
            handle_radius: 0.0,
            handle_min: 42.0,
            button_fill: (Rgba::new(35, 35, 35, 255), Rgba::new(35, 35, 35, 255)),
            button_border: Rgba::new(65, 65, 65, 255),
            button_hover: Rgba::new(70, 115, 195, 255),
        }
    }
}

/// The go-to buttons' size: the tree's `PM_ScrollBarExtent`.
pub const BUTTON: f32 = 14.0;

impl ScrollBarStyle {
    /// How wide the strip beside the rows is: the style sheet's width, or the
    /// buttons' where they are wider (the scroll bar's container takes the
    /// widest of its widgets).
    pub fn strip_width(&self) -> f32 {
        self.width.max(BUTTON)
    }
}

/// What the user did with the bar this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrollBarInput {
    /// The scroll offset the bar asks for (handle dragged, page clicked).
    pub offset: Option<f32>,
    /// The top go-to button was clicked.
    pub go_top: bool,
    /// The bottom go-to button was clicked.
    pub go_bottom: bool,
}

fn c(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// A rectangle filled with a vertical gradient from `top` to `bottom`.
fn vertical_gradient(painter: &egui::Painter, rect: Rect, (top, bottom): (Rgba, Rgba)) {
    if top == bottom {
        painter.rect_filled(rect, 0.0, c(top));
        return;
    }
    let mut mesh = Mesh::default();
    let (t, b) = (c(top), c(bottom));
    mesh.colored_vertex(rect.left_top(), t);
    mesh.colored_vertex(rect.right_top(), t);
    mesh.colored_vertex(rect.right_bottom(), b);
    mesh.colored_vertex(rect.left_bottom(), b);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// The go-to button's 10 x 10 picture (`edgeIcon`): a bar at the edge and
/// a triangle pointing at it, in (200, 200, 200).
fn edge_icon(painter: &egui::Painter, rect: Rect, bottom: bool) {
    let icon = Rect::from_center_size(rect.center(), vec2(10.0, 10.0));
    let o = icon.min;
    let colour = Color32::from_rgb(200, 200, 200);
    let bar_y = if bottom { 8.0 } else { 0.0 };
    painter.rect_filled(
        Rect::from_min_size(o + vec2(1.0, bar_y), vec2(8.0, 2.0)),
        0.0,
        colour,
    );
    let points = if bottom {
        vec![o + vec2(1.0, 2.0), o + vec2(9.0, 2.0), o + vec2(5.0, 7.0)]
    } else {
        vec![o + vec2(1.0, 8.0), o + vec2(9.0, 8.0), o + vec2(5.0, 3.0)]
    };
    painter.add(egui::Shape::convex_polygon(points, colour, Stroke::NONE));
}

/// Draws the bar in `strip` and handles the mouse on it. `content`,
/// `viewport` and `offset` are the tree's scroll area's, from the frame
/// before; `row` is the height of its rows, which sets the bar's single
/// step as the `ScrollPerPixel` tree sets it
/// ([`caspar_common::wheel::qt_single_step`]).
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    id: egui::Id,
    strip: Rect,
    style: &ScrollBarStyle,
    content: f32,
    viewport: f32,
    offset: f32,
    row: f32,
) -> ScrollBarInput {
    let mut input = ScrollBarInput::default();
    let painter = ui.painter_at(strip);
    let top_button = Rect::from_min_size(strip.min, vec2(BUTTON, BUTTON));
    let bottom_button = Rect::from_min_size(
        pos2(strip.left(), strip.bottom() - BUTTON),
        vec2(BUTTON, BUTTON),
    );
    let track = Rect::from_min_max(
        pos2(strip.left(), top_button.bottom()),
        pos2(
            strip.left() + style.width.max(BUTTON).min(strip.width()),
            bottom_button.top(),
        ),
    );

    // The QScrollBar between the buttons, as every other view draws it.
    let chrome = caspar_common::qt_chrome::chrome(ui.ctx());
    input.offset = bar(
        ui,
        id.with("bar"),
        &chrome.scroll_v,
        Orientation::Vertical,
        track,
        content,
        viewport,
        offset,
        caspar_common::wheel::qt_single_step(viewport, row),
    );
    // The wheel over the bar scrolls the view as over the rows
    // (`QAbstractScrollArea` forwards the viewport's wheel to this same
    // slider): the tree's own factor, so Compact View steps alike.
    if ui.rect_contains_pointer(strip) {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy != 0.0 {
            ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
            let wheel = caspar_common::wheel::multiplier(
                ui.ctx(),
                caspar_common::wheel::list_factor(row),
            )
            .y;
            let range = (content - viewport).max(0.0);
            let next = input.offset.unwrap_or(offset) - dy * wheel;
            input.offset = Some(next.clamp(0.0, range));
        }
    }

    // The go-to buttons (`QToolButton`, `setAutoRaise(true)`, no focus).
    for (rect, bottom) in [(top_button, false), (bottom_button, true)] {
        let response = ui
            .interact(rect, id.with(("edge", bottom)), Sense::click())
            .qt_tooltip(if bottom {
                "Go to the bottom: select the last item (Ctrl+End)"
            } else {
                "Go to the top: select the first item (Ctrl+Home)"
            });
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                if bottom {
                    "Go to the bottom"
                } else {
                    "Go to the top"
                },
            )
        });
        let border = if response.hovered() {
            style.button_hover
        } else {
            style.button_border
        };
        painter.rect_filled(rect, 0.0, c(border));
        vertical_gradient(&painter, rect.shrink(1.0), style.button_fill);
        edge_icon(&painter, rect, bottom);
        if response.clicked() {
            if bottom {
                input.go_bottom = true;
            } else {
                input.go_top = true;
            }
        }
    }
    input
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_is_at_least_as_wide_as_the_buttons() {
        assert_eq!(ScrollBarStyle::default().strip_width(), 16.0);
        let curve = ScrollBarStyle {
            width: 12.0,
            ..Default::default()
        };
        assert_eq!(curve.strip_width(), BUTTON);
    }
}
