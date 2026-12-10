//! `QScrollBar` as the client's style sheets make Qt draw and drive it.
//!
//! Geometry is `QStyleSheetStyle`'s, measured by `oracle/qt_chrome`:
//!
//! * the handle is laid out over the bar's whole length (inside the bar's own
//!   border), `max(min, page * length / (range + page))` long, at
//!   `QStyle::sliderPositionFromValue` over `length - handle`;
//! * the hidden arrow buttons (`image: none`) still take the first and last
//!   [`BarLook::arrow`] pixels: a click there steps one line, before the
//!   handle or the page is hit, as `QCommonStyle::hitTestComplexControl` tries
//!   the lines first;
//! * the groove between them is what a drag or a middle click maps back to a
//!   value, so the drawn handle runs ahead of the pointer by
//!   `(length - handle) / (groove - handle)`;
//! * a left click in a page steps one page and repeats after 500 ms every
//!   50 ms while held; a middle click centres the handle on the pointer and
//!   drags (`SH_ScrollBar_MiddleClickAbsolutePosition`); Shift does nothing;
//! * no part changes on hover or press: none of the sheets has a `:hover`
//!   or `:pressed` scroll bar rule.

use egui::{
    emath::GuiRounding as _, pos2, Color32, Id, Pos2, Rect, Response, Sense, Shape, Ui, Vec2,
};

use super::raster::{QtBox, Rgba};
use super::{chrome, Chrome};

/// One orientation of a theme's scroll bar.
#[derive(Clone, Debug, PartialEq)]
pub struct BarLook {
    /// `QScrollBar:vertical { width }` (or `:horizontal { height }`), the
    /// bar's thickness including its border.
    pub extent: f32,
    /// Length of each hidden arrow button (`::sub-line`, `::add-line`).
    pub arrow: f32,
    /// `QScrollBar:vertical` itself.
    pub bar: QtBox,
    /// `QScrollBar::add-page` / `::sub-page`.
    pub page: QtBox,
    /// `QScrollBar::handle`.
    pub handle: QtBox,
    /// The handle's shortest length: `min-height` (`min-width`) plus its
    /// border along the bar.
    pub handle_min: f32,
}

/// Which way a bar runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Orientation {
    /// Up and down, on the right of the view.
    Vertical,
    /// Left and right, under the view.
    Horizontal,
}

/// Where Qt puts a bar's parts, in logical pixels along the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarGeometry {
    /// Start of the handle, from the start of the bar's content.
    pub handle_pos: i32,
    /// Length of the handle.
    pub handle_len: i32,
    /// Start of the groove (end of the sub-line arrow).
    pub groove_start: i32,
    /// Length of the groove.
    pub groove_len: i32,
}

impl BarLook {
    /// The bar's border across it (left for a vertical bar, top for a
    /// horizontal one) and along it (start, end), in logical pixels.
    fn borders(&self, o: Orientation) -> (f32, f32, f32, f32) {
        let [t, r, b, l] = self.bar.border;
        match o {
            Orientation::Vertical => (l, r, t, b),
            Orientation::Horizontal => (t, b, l, r),
        }
    }

    /// Qt's layout of a bar `length` long showing `0..=max` with a page of
    /// `page` at `value`. `max` is content minus viewport, `page` the
    /// viewport's length, as `QAbstractScrollArea` sets them.
    pub fn geometry(
        &self,
        o: Orientation,
        length: i32,
        max: i32,
        page: i32,
        value: i32,
    ) -> BarGeometry {
        let (_, _, s0, s1) = self.borders(o);
        let len = (length - s0 as i32 - s1 as i32).max(0);
        let max = max.max(0);
        let page = page.max(0);
        let handle_min = self.handle_min.round() as i32;
        let handle_len = if max == 0 {
            len
        } else {
            let proportional =
                (i64::from(page) * i64::from(len) / (i64::from(max) + i64::from(page))) as i32;
            proportional.max(handle_min).min(len)
        };
        let handle_pos = slider_position_from_value(0, max, value.clamp(0, max), len - handle_len);
        let arrow = self.arrow.round() as i32;
        BarGeometry {
            handle_pos,
            handle_len,
            groove_start: arrow,
            groove_len: (len - 2 * arrow).max(0),
        }
    }

    /// The value a handle whose start is at `pos` (from the start of the
    /// bar's content) stands for, as `QScrollBarPrivate::pixelPosToRangeValue`
    /// maps it: over the groove, not over the length the handle is drawn on.
    pub fn value_at(&self, g: &BarGeometry, max: i32, pos: i32) -> i32 {
        let span = g.groove_len - g.handle_len + 1 - 1;
        slider_value_from_position(0, max, pos - g.groove_start, span)
    }

    /// Paints a bar `w` by `h` logical pixels at `scale`, its handle where `g`
    /// says, as straight RGBA rows `w * scale` wide.
    pub fn rasterize(
        &self,
        o: Orientation,
        w: f32,
        h: f32,
        scale: f32,
        g: &BarGeometry,
    ) -> (usize, usize, Vec<Rgba>) {
        let pw = (w * scale).round().max(0.0) as usize;
        let ph = (h * scale).round().max(0.0) as usize;
        let mut img = vec![[0u8; 4]; pw * ph];
        self.bar
            .paint(&mut img, pw, 0, 0, pw as i32, ph as i32, scale);
        let (c0, c1, s0, s1) = self.borders(o);
        let d = |v: f32| (v * scale).round() as i32;
        let along = |a: i32, b: i32| -> (i32, i32, i32, i32) {
            // content box across, a..b along, in device pixels
            match o {
                Orientation::Vertical => (
                    d(c0),
                    d(s0 + a as f32),
                    pw as i32 - d(c0) - d(c1),
                    d(b as f32) - d(a as f32),
                ),
                Orientation::Horizontal => (
                    d(s0 + a as f32),
                    d(c0),
                    d(b as f32) - d(a as f32),
                    ph as i32 - d(c0) - d(c1),
                ),
            }
        };
        let total = match o {
            Orientation::Vertical => h - s0 - s1,
            Orientation::Horizontal => w - s0 - s1,
        } as i32;
        let (hs, he) = (g.handle_pos, g.handle_pos + g.handle_len);
        for (a, b) in [(0, hs), (he, total)] {
            if b > a {
                let (x, y, w, h) = along(a, b);
                self.page.paint(&mut img, pw, x, y, w, h, scale);
            }
        }
        if he > hs {
            let (x, y, w, h) = along(hs, he);
            self.handle.paint(&mut img, pw, x, y, w, h, scale);
        }
        (pw, ph, img)
    }
}

/// `QStyle::sliderPositionFromValue`, not upside down.
pub fn slider_position_from_value(min: i32, max: i32, value: i32, span: i32) -> i32 {
    if span <= 0 || value < min || max <= min {
        return 0;
    }
    if value > max {
        return span;
    }
    let range = i64::from(max) - i64::from(min);
    let p = i64::from(value) - i64::from(min);
    if range > i64::from(i32::MAX) / 4096 {
        let scale = span as f64 / range as f64;
        return (p as f64 * scale) as i32;
    }
    ((i64::from(span) * p + range / 2) / range) as i32
}

/// `QStyle::sliderValueFromPosition`, not upside down.
pub fn slider_value_from_position(min: i32, max: i32, pos: i32, span: i32) -> i32 {
    if span <= 0 || pos <= 0 {
        return min;
    }
    if pos >= span {
        return max;
    }
    let range = i64::from(max) - i64::from(min);
    if i64::from(span) > range {
        let tmp = (2 * i64::from(pos) * range + i64::from(span)) / (2 * i64::from(span));
        return (tmp + i64::from(min)) as i32;
    }
    let div = range / i64::from(span);
    let m = range % i64::from(span);
    (i64::from(pos) * div
        + (2 * i64::from(pos) * m + i64::from(span)) / (2 * i64::from(span))
        + i64::from(min)) as i32
}

/// What the pointer is on, in `QCommonStyle::hitTestComplexControl` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The hidden arrow at the start.
    SubLine,
    /// The hidden arrow at the end.
    AddLine,
    /// Between the start and the handle.
    SubPage,
    /// Between the handle and the end.
    AddPage,
    /// The handle.
    Handle,
}

impl BarGeometry {
    /// The part at `p` logical pixels from the start of the bar's content.
    pub fn hit(&self, p: i32, length: i32) -> Part {
        let ge = self.groove_start + self.groove_len;
        if p >= ge && p < length {
            return Part::AddLine;
        }
        if p < self.groove_start {
            return Part::SubLine;
        }
        // add-page before sub-page, slider after both, as Qt tries them;
        // the page rectangles stop where the handle starts.
        if p >= self.handle_pos + self.handle_len {
            return Part::AddPage;
        }
        if p < self.handle_pos {
            return Part::SubPage;
        }
        Part::Handle
    }
}

/// `QAbstractSlider`'s repeat: the first after 500 ms, then every 50 ms.
pub const REPEAT_FIRST_MS: f64 = 500.0;
/// See [`REPEAT_FIRST_MS`].
pub const REPEAT_MS: f64 = 50.0;
/// `QAbstractScrollArea`'s single step for a scroll area that does not set
/// its own (`QScrollArea` and the text views use 20 px).
pub const LINE_STEP: f32 = 20.0;

#[derive(Clone, Copy, Debug, Default)]
struct Drag {
    part: Option<Part>,
    /// pointer minus handle start, logical pixels (a handle drag)
    click_offset: i32,
    /// when the next repeat is due
    next_repeat: f64,
    /// the pointer's last position along the bar, for page repeats that
    /// stop when the handle reaches it
    pointer: i32,
}

#[derive(Clone, Default)]
struct Cache {
    key: Vec<i64>,
    shapes: Vec<Shape>,
}

/// Draws Qt's scroll bars over the ones a [`egui::ScrollArea`] laid out and
/// takes over their mouse handling. Call it with the output of an area
/// built with [`super::QtScrollArea`] (which turns egui's own bar handling
/// off), from the `ui` the area was shown in.
pub fn paint_bars<R>(
    ui: &mut Ui,
    out: &mut egui::scroll_area::ScrollAreaOutput<R>,
    content_id: Option<Id>,
) {
    let enabled = shown_bars(&out.state);
    let chrome = chrome(ui.ctx());
    let inner = out.inner_rect;
    let content = out.content_size;
    let start = out.state.clamped_offset();
    let mut offset = start;
    let mut changed = false;
    let clip = ui.clip_rect();
    for d in [1usize, 0usize] {
        if !enabled[d] {
            continue;
        }
        let o = if d == 1 {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        };
        let look = match o {
            Orientation::Vertical => &chrome.scroll_v,
            Orientation::Horizontal => &chrome.scroll_h,
        };
        let viewport = inner.size()[d];
        let extent = ui.spacing().scroll.bar_width.max(look.extent);
        let bar = if d == 1 {
            Rect::from_min_max(
                pos2(inner.max.x, inner.min.y),
                pos2(inner.max.x + extent, inner.max.y),
            )
        } else {
            Rect::from_min_max(
                pos2(inner.min.x, inner.max.y),
                pos2(inner.max.x, inner.max.y + extent),
            )
        };
        let bar = bar.round_to_pixels(ui.pixels_per_point());
        if !bar.intersects(clip) {
            continue;
        }
        let max = (content[d] - viewport).round().max(0.0) as i32;
        let page = viewport.round() as i32;
        let length = bar.size()[d].round() as i32;
        let value = offset[d].round() as i32;
        let g = look.geometry(o, length, max, page, value);
        let (_, _, s0, _) = look.borders(o);
        let bar_id = out.id.with(("qt_bar", d));
        // not focusable: a QScrollBar is Qt::NoFocus
        let response = ui.interact(bar, bar_id, Sense::CLICK | Sense::DRAG);
        let new_value = interact(
            ui, &response, look, o, &g, bar, s0, max, page, value, bar_id,
        );
        if let Some(v) = new_value {
            if v != value {
                offset[d] = v as f32;
                changed = true;
            }
        }
        let g = look.geometry(o, length, max, page, offset[d].round() as i32);
        paint(ui, look, o, bar, &g, bar_id);
        context_menu(
            &response,
            max,
            page,
            value,
            &mut offset[d],
            &mut changed,
            bar,
            s0,
            d,
        );
    }
    if changed {
        if let Some(id) = content_id {
            // egui has no setter for the offset: the area applies it from
            // inside its contents next frame ([`apply_pending`]).
            let delta = -(offset - start);
            ui.ctx().data_mut(|m| m.insert_temp(pending_id(id), delta));
        }
        ui.ctx().request_repaint();
    }
}

#[allow(clippy::too_many_arguments)]
fn interact(
    ui: &Ui,
    response: &Response,
    look: &BarLook,
    o: Orientation,
    g: &BarGeometry,
    bar: Rect,
    s0: f32,
    max: i32,
    page: i32,
    value: i32,
    id: Id,
) -> Option<i32> {
    let d = if o == Orientation::Vertical { 1 } else { 0 };
    let length = bar.size()[d].round() as i32;
    let along = |p: Pos2| (p[d] - bar.min[d] - s0).floor() as i32;
    let now = ui.input(|i| i.time);
    let mut drag: Drag = ui.ctx().data(|m| m.get_temp(id)).unwrap_or_default();
    let (pressed_left, pressed_middle, down, pos) = ui.input(|i| {
        (
            i.pointer.button_pressed(egui::PointerButton::Primary),
            i.pointer.button_pressed(egui::PointerButton::Middle),
            i.pointer.primary_down() || i.pointer.middle_down(),
            i.pointer.interact_pos(),
        )
    });
    let mut new_value = None;
    let line = LINE_STEP.round() as i32;
    let step = |part: Part, v: i32| -> i32 {
        match part {
            Part::SubLine => v - line,
            Part::AddLine => v + line,
            Part::SubPage => v - page,
            Part::AddPage => v + page,
            Part::Handle => v,
        }
        .clamp(0, max)
    };
    if response.hovered() && (pressed_left || pressed_middle) {
        if let Some(p) = pos {
            let at = along(p);
            let mut part = g.hit(at, length);
            drag = Drag {
                part: Some(part),
                click_offset: at - g.handle_pos,
                next_repeat: now + REPEAT_FIRST_MS / 1000.0,
                pointer: at,
            };
            if pressed_middle && matches!(part, Part::SubPage | Part::AddPage) {
                // centre the handle on the pointer, then drag it
                let start = at - g.handle_len / 2;
                new_value = Some(look.value_at(g, max, start));
                drag.click_offset = g.handle_len / 2;
                part = Part::Handle;
                drag.part = Some(part);
            } else if part != Part::Handle {
                // left or middle on an arrow, left on a page: one step
                new_value = Some(step(part, value));
            }
        }
    } else if down {
        if let (Some(part), Some(p)) = (drag.part, pos) {
            let at = along(p);
            drag.pointer = at;
            if part == Part::Handle {
                new_value = Some(look.value_at(g, max, at - drag.click_offset));
            } else if now >= drag.next_repeat {
                // repeat only while the pointer is still over the same part
                if g.hit(at, length) == part && response.contains_pointer() {
                    new_value = Some(step(part, value));
                }
                drag.next_repeat = now + REPEAT_MS / 1000.0;
            }
            if part != Part::Handle {
                ui.ctx()
                    .request_repaint_after_secs(((drag.next_repeat - now).max(0.0)) as f32);
            }
        }
    } else {
        drag = Drag::default();
    }
    ui.ctx().data_mut(|m| m.insert_temp(id, drag));
    new_value
}

fn paint(ui: &Ui, look: &BarLook, o: Orientation, bar: Rect, g: &BarGeometry, id: Id) {
    let ppp = ui.pixels_per_point();
    let key: Vec<i64> = vec![
        (bar.width() * ppp).round() as i64,
        (bar.height() * ppp).round() as i64,
        (ppp * 1000.0).round() as i64,
        i64::from(g.handle_pos),
        i64::from(g.handle_len),
        o as i64,
        look_key(look),
    ];
    let cache_id = id.with("cache");
    let mut cache: Cache = ui.ctx().data(|m| m.get_temp(cache_id)).unwrap_or_default();
    if cache.key != key {
        let (pw, ph, img) = look.rasterize(o, bar.width(), bar.height(), ppp, g);
        cache = Cache {
            key,
            shapes: shapes_of(pw, ph, &img, ppp),
        };
        ui.ctx()
            .data_mut(|m| m.insert_temp(cache_id, cache.clone()));
    }
    let painter = ui.painter();
    let origin = bar.min.to_vec2();
    for s in &cache.shapes {
        let mut s = s.clone();
        s.translate(origin);
        painter.add(s);
    }
}

fn look_key(look: &BarLook) -> i64 {
    // cheap identity of a look: its colours and sizes folded together
    let mut h: i64 = 1469598103934665603;
    let mut mix = |v: i64| {
        h ^= v;
        h = h.wrapping_mul(1099511628211);
    };
    mix((look.extent * 16.0) as i64);
    mix((look.handle_min * 16.0) as i64);
    for b in [&look.bar, &look.page, &look.handle] {
        for c in b.border_color {
            mix(i64::from(c));
        }
        for w in b.border {
            mix((w * 16.0) as i64);
        }
        mix((b.radius * 16.0) as i64);
        mix(format!("{:?}", b.fill).len() as i64);
        if let Some(c) = b.fill.at(0.5, 0.5) {
            for v in c {
                mix(i64::from(v));
            }
        }
        if let Some(c) = b.fill.at(0.0, 0.0) {
            for v in c {
                mix(i64::from(v));
            }
        }
    }
    h
}

/// A mesh that reproduces `img` exactly: one quad per run of one colour in
/// a row, merged with the same runs of the rows below. (Quads, not
/// `Shape::rect_filled`: the tessellator drops 1 by 1 px rectangles.)
fn shapes_of(pw: usize, ph: usize, img: &[Rgba], ppp: f32) -> Vec<Shape> {
    let mut mesh = egui::Mesh::default();
    let runs_of = |y: usize| -> Vec<(usize, usize, Rgba)> {
        let row = &img[y * pw..(y + 1) * pw];
        let mut runs = Vec::new();
        let mut x = 0;
        while x < pw {
            let c = row[x];
            let mut e = x + 1;
            while e < pw && row[e] == c {
                e += 1;
            }
            runs.push((x, e, c));
            x = e;
        }
        runs
    };
    let mut y = 0;
    while y < ph {
        let runs = runs_of(y);
        let mut e = y + 1;
        while e < ph && runs_of(e) == runs {
            e += 1;
        }
        for (x0, x1, c) in runs {
            if c[3] == 0 {
                continue;
            }
            let rect = Rect::from_min_max(
                pos2(x0 as f32 / ppp, y as f32 / ppp),
                pos2(x1 as f32 / ppp, e as f32 / ppp),
            );
            mesh.add_colored_rect(
                rect,
                Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]),
            );
        }
        y = e;
    }
    vec![Shape::mesh(mesh)]
}

#[allow(clippy::too_many_arguments)]
fn context_menu(
    response: &Response,
    max: i32,
    page: i32,
    value: i32,
    offset: &mut f32,
    changed: &mut bool,
    bar: Rect,
    s0: f32,
    d: usize,
) {
    // QScrollBar::contextMenuEvent: Scroll here, Top/Bottom (Left edge/Right
    // edge), Page up/down (left/right), Scroll up/down (left/right).
    let press = response.ctx.input(|i| i.pointer.press_origin());
    let vertical = d == 1;
    let mut set = |v: i32| {
        let v = v.clamp(0, max);
        if v != value {
            *offset = v as f32;
            *changed = true;
        }
    };
    response.context_menu(|ui| {
        let line = LINE_STEP.round() as i32;
        if ui.button("Scroll here").clicked() {
            if let Some(p) = press {
                let length = bar.size()[d] - s0;
                let at = ((p[d] - bar.min[d] - s0) / length.max(1.0)).clamp(0.0, 1.0);
                set((at * max as f32).round() as i32);
            }
            ui.close();
        }
        ui.separator();
        if ui
            .button(if vertical { "Top" } else { "Left edge" })
            .clicked()
        {
            set(0);
            ui.close();
        }
        if ui
            .button(if vertical { "Bottom" } else { "Right edge" })
            .clicked()
        {
            set(max);
            ui.close();
        }
        ui.separator();
        if ui
            .button(if vertical { "Page up" } else { "Page left" })
            .clicked()
        {
            set(value - page);
            ui.close();
        }
        if ui
            .button(if vertical { "Page down" } else { "Page right" })
            .clicked()
        {
            set(value + page);
            ui.close();
        }
        ui.separator();
        if ui
            .button(if vertical { "Scroll up" } else { "Scroll left" })
            .clicked()
        {
            set(value - line);
            ui.close();
        }
        if ui
            .button(if vertical {
                "Scroll down"
            } else {
                "Scroll right"
            })
            .clicked()
        {
            set(value + line);
            ui.close();
        }
    });
}

/// The egui scroll style that leaves room for the theme's bars: solid,
/// as thick as Qt's, no margins.
pub fn egui_scroll_style(chrome: &Chrome) -> egui::style::ScrollStyle {
    let mut s = egui::style::ScrollStyle::solid();
    s.bar_width = chrome.scroll_v.extent.max(chrome.scroll_h.extent);
    s.bar_inner_margin = 0.0;
    s.bar_outer_margin = 0.0;
    s.handle_min_length = chrome.scroll_v.handle_min;
    s.content_margin = egui::Margin::ZERO;
    s
}

fn pending_id(content: Id) -> Id {
    content.with("caspar_common::qt_chrome::scroll::pending")
}

/// Applies a bar's move from last frame, from inside the area's contents
/// (as their last step, so nested areas have taken their own deltas).
pub fn apply_pending(ui: &Ui) {
    let id = pending_id(ui.scope_id());
    if let Some(delta) = ui.ctx().data_mut(|m| m.remove_temp::<Vec2>(id)) {
        ui.scroll_with_delta_animation(delta, egui::style::ScrollAnimation::none());
    }
}

/// Which bars the area showed this frame, `[horizontal, vertical]`. egui
/// keeps this private; its `Debug` text is the only way to read it
/// (`show_scroll: Vec2b { x: .., y: .. }`), pinned by a test.
pub fn shown_bars(state: &egui::scroll_area::State) -> [bool; 2] {
    let text = format!("{state:?}");
    let Some(at) = text.find("show_scroll:") else {
        return [false, false];
    };
    let rest = &text[at..];
    let end = rest.find('}').unwrap_or(rest.len());
    let part = &rest[..end];
    [part.contains("x: true"), part.contains("y: true")]
}

#[allow(dead_code)]
fn _vec(_: Vec2) {}
