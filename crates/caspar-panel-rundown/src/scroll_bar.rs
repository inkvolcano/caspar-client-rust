//! The rundown tree's vertical scroll bar, drawn as the original draws its
//! `QScrollBar` under the theme's style sheet, with the two "go to" buttons
//! `RundownTreeWidget::addEdgeButtons` puts at its ends
//! (`addScrollBarWidget(button, Qt::AlignTop / AlignBottom)`, upstream #220).
//!
//! egui's own scroll bars are thin floating bars that show on hover; the
//! original's bar is always there while the rows do not fit
//! (`Qt::ScrollBarAsNeeded`), as wide as the style sheet says, with the
//! go-to buttons in its strip. So the tree's `ScrollArea` hides its bars and
//! this module draws the Qt one beside it and moves the area's offset.
//!
//! Measured on the C++ client (Flat, 100 %): the strip is 16 px
//! (`QScrollBar:vertical { width: 16px; border-left-width: 1px }`), the
//! buttons 14 x 14 at its left (`PM_ScrollBarExtent` of the tree's own
//! style, 14, not the style sheet's width), the track between them, and the
//! handle's 4 px border in the track's colour. In Curve and Light the
//! buttons make the strip 14 px wide.

use egui::{pos2, vec2, Color32, CornerRadius, Mesh, Rect, Sense, Stroke, Ui};

use qtcompat::color::Rgba;

/// The look of the bar: `QScrollBar:vertical`, its `::handle`, its
/// `::add-page`/`::sub-page`, and `QToolButton` for the go-to buttons.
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

/// Where the handle sits in a track from `top` of `length` px, for a view
/// of `viewport` px onto `content` px scrolled by `offset`
/// (`QStyle::sliderPositionFromValue`, with the handle at least `min` long).
pub fn handle_span(length: f32, min: f32, content: f32, viewport: f32, offset: f32) -> (f32, f32) {
    let range = (content - viewport).max(0.0);
    let size = if content > 0.0 {
        (length * viewport / content).clamp(min.min(length), length)
    } else {
        length
    };
    let free = (length - size).max(0.0);
    let at = if range > 0.0 {
        free * (offset / range).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (at, size)
}

/// The offset that puts the handle's top at `at` px into the track.
pub fn offset_for(length: f32, size: f32, content: f32, viewport: f32, at: f32) -> f32 {
    let range = (content - viewport).max(0.0);
    let free = (length - size).max(0.0);
    if free <= 0.0 {
        return 0.0;
    }
    range * (at / free).clamp(0.0, 1.0)
}

fn c(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// A rectangle filled with a horizontal gradient from `left` to `right`.
fn gradient(painter: &egui::Painter, rect: Rect, (left, right): (Rgba, Rgba)) {
    if left == right {
        painter.rect_filled(rect, 0.0, c(left));
        return;
    }
    let mut mesh = Mesh::default();
    let (l, r) = (c(left), c(right));
    mesh.colored_vertex(rect.left_top(), l);
    mesh.colored_vertex(rect.right_top(), r);
    mesh.colored_vertex(rect.right_bottom(), r);
    mesh.colored_vertex(rect.left_bottom(), l);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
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

/// A rounded rectangle with a horizontal gradient: the solid shape for the
/// corners, the gradient across its straight middle.
fn rounded_gradient(painter: &egui::Painter, rect: Rect, radius: f32, fill: (Rgba, Rgba)) {
    if radius <= 0.0 || fill.0 == fill.1 {
        painter.rect_filled(
            rect,
            CornerRadius::same(radius.round() as u8),
            c(mix(fill, 0.5)),
        );
        if fill.0 != fill.1 {
            gradient(painter, rect, fill);
        }
        return;
    }
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    // Ends: rounded, in the colour across the middle of each.
    painter.rect_filled(rect, CornerRadius::same(r.round() as u8), c(mix(fill, 0.5)));
    let middle = Rect::from_min_max(
        pos2(rect.left(), rect.top() + r),
        pos2(rect.right(), rect.bottom() - r),
    );
    if middle.height() > 0.0 {
        gradient(painter, middle, fill);
    }
}

fn mix((a, b): (Rgba, Rgba), t: f32) -> Rgba {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Rgba::new(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a))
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
/// before; `wheel` is what the tree's own scroll area multiplies the wheel
/// by (its rows' step: Compact View's rows are shorter), so a notch over
/// the bar moves the view as far as over the rows.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    id: egui::Id,
    strip: Rect,
    style: &ScrollBarStyle,
    content: f32,
    viewport: f32,
    offset: f32,
    wheel: f32,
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

    // The bar's own box: its left border, then the pages.
    let mut inner = track;
    if let Some(border) = style.border_left {
        painter.rect_filled(
            Rect::from_min_max(strip.min, pos2(strip.left() + 1.0, strip.bottom())),
            0.0,
            c(border),
        );
        inner.min.x += 1.0;
    }
    gradient(&painter, inner, style.page);
    if let Some(border) = style.page_border_left {
        painter.rect_filled(
            Rect::from_min_max(inner.min, pos2(inner.left() + 1.0, inner.bottom())),
            0.0,
            c(border),
        );
    }

    // The handle.
    let length = inner.height();
    let (at, size) = handle_span(length, style.handle_min, content, viewport, offset);
    let handle = Rect::from_min_size(
        pos2(inner.left(), inner.top() + at),
        vec2(inner.width(), size),
    );
    let [bt, br, bb, bl] = style.handle_border_width;
    let radius = style.handle_radius;
    painter.rect_filled(
        handle,
        CornerRadius::same(radius.round() as u8),
        c(style.handle_border),
    );
    let fill = Rect::from_min_max(handle.min + vec2(bl, bt), handle.max - vec2(br, bb));
    if fill.is_positive() {
        rounded_gradient(&painter, fill, (radius - bl.max(bt)).max(0.0), style.handle);
    }

    // The mouse: the handle drags, a page click moves a page towards the
    // pointer (`QAbstractSlider::SliderPageStep*`). The page is registered
    // first so the handle, drawn over it, is the part under the pointer
    // (egui hands the pointer to the last widget registered at a point):
    // a press on the handle grabs it, as `QScrollBar::mousePressEvent` does.
    // Neither takes the keyboard focus: the tree keeps it (no FOCUSABLE).
    let page_response = ui.interact(inner, id.with("page"), Sense::CLICK);
    page_response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::ScrollBar, true, "Vertical scroll bar")
    });
    let handle_response = ui.interact(handle, id.with("handle"), Sense::DRAG);
    handle_response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::ScrollBar, true, "Scroll bar handle")
    });
    if handle_response.dragged() {
        let dy = handle_response.drag_delta().y;
        input.offset = Some(offset_for(length, size, content, viewport, at + dy));
    }
    if page_response.clicked() {
        if let Some(pointer) = page_response.interact_pointer_pos() {
            let page = viewport.max(1.0);
            let range = (content - viewport).max(0.0);
            let next = if pointer.y < handle.top() {
                offset - page
            } else {
                offset + page
            };
            input.offset = Some(next.clamp(0.0, range));
        }
    }
    // The wheel over the bar scrolls the view as over the rows
    // (`QScrollBar::wheelEvent` steps the same slider).
    if ui.rect_contains_pointer(strip) {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy != 0.0 {
            ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
            let range = (content - viewport).max(0.0);
            let next = input.offset.unwrap_or(offset) - dy * wheel;
            input.offset = Some(next.clamp(0.0, range));
        }
    }

    // The go-to buttons (`QToolButton`, `setAutoRaise(true)`, no focus).
    for (rect, bottom) in [(top_button, false), (bottom_button, true)] {
        let response = ui
            .interact(rect, id.with(("edge", bottom)), Sense::CLICK)
            .on_hover_text(if bottom {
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

    /// A wheel notch over the bar moves the view by the tree's own wheel
    /// factor (Compact View's shorter rows step less, review batch 17).
    #[test]
    fn the_wheel_over_the_bar_takes_the_trees_factor() {
        let moved = |wheel: f32| {
            let ctx = egui::Context::default();
            let strip = Rect::from_min_size(pos2(100.0, 0.0), vec2(16.0, 400.0));
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(200.0, 400.0))),
                events: vec![
                    egui::Event::PointerMoved(pos2(108.0, 200.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, -40.0),
                        modifiers: egui::Modifiers::NONE,
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                    },
                ],
                ..Default::default()
            };
            let mut got = None;
            let mut output = ctx.run_ui(input, |ui| {
                let style = ScrollBarStyle::default();
                let input = show(
                    ui,
                    egui::Id::unique("bar"),
                    strip,
                    &style,
                    4000.0,
                    400.0,
                    1000.0,
                    wheel,
                );
                got = input.offset;
            });
            output.textures_delta.clear();
            got.expect("the wheel scrolled") - 1000.0
        };
        let full = moved(1.0);
        let compact = moved(0.5);
        assert!(full > 0.0, "{full}");
        assert!((compact - full / 2.0).abs() < 0.01, "{compact} vs {full}");
    }

    #[test]
    fn the_handle_follows_the_offset_like_qt() {
        // 868 px of track (the C++ Flat window), 2,000 px of rows in an
        // 896 px view: the handle is 388 px long and moves over the rest.
        let (at, size) = handle_span(868.0, 42.0, 2000.0, 896.0, 0.0);
        assert_eq!(at, 0.0);
        assert!((size - 388.86).abs() < 0.1, "{size}");
        let (at, _) = handle_span(868.0, 42.0, 2000.0, 896.0, 1104.0);
        assert!((at - (868.0 - size)).abs() < 0.01);
        // A tiny view keeps the handle at min-height.
        assert_eq!(handle_span(868.0, 42.0, 100_000.0, 500.0, 0.0).1, 42.0);
        // Back from a handle position to the offset.
        let off = offset_for(868.0, size, 2000.0, 896.0, (868.0 - size) / 2.0);
        assert!((off - 552.0).abs() < 0.01, "{off}");
    }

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
