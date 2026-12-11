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

use egui::{emath::GuiRounding as _, pos2, Color32, Id, Pos2, Rect, Response, Sense, Shape, Ui};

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

    /// A cheap fingerprint of the look, for caching what it paints.
    pub fn key(&self) -> i64 {
        let mut h: i64 = 1469598103934665603;
        let mut mix = |v: i64| {
            h ^= v;
            h = h.wrapping_mul(1099511628211);
        };
        mix((self.extent * 16.0) as i64);
        mix((self.arrow * 16.0) as i64);
        mix((self.handle_min * 16.0) as i64);
        for b in [&self.bar, &self.page, &self.handle] {
            b.fingerprint(&mut mix);
        }
        h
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
}

/// egui's focus surrender rule as it was before a bar press turned it off,
/// the window the press was in, and the pass of that window in which the
/// button came up (the rule comes back in a later pass of that window).
#[derive(Clone, Copy, Debug)]
struct KeepFocus {
    saved: egui::SurrenderFocusOn,
    viewport: egui::ViewportId,
    released_in: Option<u64>,
}

/// The bars drawn in one window's pass, so that the next pass can tell
/// before any widget runs whether its press lands on one.
#[derive(Clone, Debug, Default)]
struct BarRects {
    pass: u64,
    rects: Vec<Rect>,
    last: Vec<Rect>,
}

fn keep_key() -> Id {
    Id::unique("caspar_common::qt_chrome::scroll::keep_focus")
}

fn rects_key(viewport: egui::ViewportId) -> Id {
    Id::unique("caspar_common::qt_chrome::scroll::bar_rects").with(viewport)
}

fn plugin_key() -> Id {
    Id::unique("caspar_common::qt_chrome::scroll::plugin")
}

/// Turns egui's focus surrender off at the start of a pass whose press
/// lands on a bar drawn in the pass before (so fields drawn before the bar
/// keep focus too), and back on in the pass after the release, counted in
/// the window the press was in.
struct KeepFocusPlugin;

impl egui::plugin::Plugin for KeepFocusPlugin {
    fn debug_name(&self) -> &'static str {
        "caspar_common::qt_chrome::scroll::KeepFocusPlugin"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let viewport = ctx.viewport_id();
        let pass = ctx.cumulative_pass_nr();
        let keep: Option<KeepFocus> = ctx.data(|m| m.get_temp(keep_key()));
        match keep {
            Some(k) if k.viewport == viewport => {
                if k.released_in.is_some_and(|p| pass > p) {
                    restore(&ctx, k);
                }
            }
            Some(_) => {}
            None => {
                let press = ctx.input(|i| {
                    i.pointer
                        .any_pressed()
                        .then(|| i.pointer.press_origin())
                        .flatten()
                });
                if let Some(at) = press {
                    let on_bar = ctx.data(|m| {
                        m.get_temp::<BarRects>(rects_key(viewport))
                            .is_some_and(|r| r.rects.iter().chain(&r.last).any(|b| b.contains(at)))
                    });
                    if on_bar {
                        start(&ctx, viewport);
                    }
                }
            }
        }
    }
}

fn start(ctx: &egui::Context, viewport: egui::ViewportId) {
    let saved = ctx.options(|o| o.input_options.surrender_focus_on);
    ctx.options_mut(|o| o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never);
    ctx.data_mut(|m| {
        m.insert_temp(
            keep_key(),
            KeepFocus {
                saved,
                viewport,
                released_in: None,
            },
        )
    });
}

fn restore(ctx: &egui::Context, keep: KeepFocus) {
    ctx.options_mut(|o| o.input_options.surrender_focus_on = keep.saved);
    ctx.data_mut(|m| m.remove::<KeepFocus>(keep_key()));
}

/// A bar's painted mesh, built where the bar is and reused while nothing
/// about it changes.
struct Cache {
    key: [i64; 9],
    mesh: std::sync::Arc<egui::Mesh>,
}

/// Draws Qt's scroll bars over the ones a [`egui::ScrollArea`] laid out and
/// takes over their mouse handling. Call it with the output of an area
/// built with [`super::QtScrollArea`] (which turns egui's own bar handling
/// off), from the `ui` the area was shown in. A move is stored in the
/// area's own state (`out.id`), so it moves that area and no other.
pub fn paint_bars<R>(ui: &mut Ui, out: &mut egui::scroll_area::ScrollAreaOutput<R>) {
    let enabled = shown_bars(&out.state);
    if !enabled[0] && !enabled[1] {
        return;
    }
    let chrome = chrome(ui.ctx());
    let inner = out.inner_rect;
    let content = out.content_size;
    let start = out.state.clamped_offset();
    let mut offset = start;
    let clip = ui.clip_rect();
    let reserved = ui.spacing().scroll.bar_width;
    for d in [1usize, 0usize] {
        if !enabled[d] {
            continue;
        }
        let (o, look) = if d == 1 {
            (Orientation::Vertical, &chrome.scroll_v)
        } else {
            (Orientation::Horizontal, &chrome.scroll_h)
        };
        // In the room egui left for its own (solid) bar beside the view.
        let extent = reserved.min(look.extent).max(0.0);
        if extent <= 0.0 {
            continue;
        }
        let rect = if d == 1 {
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
        let rect = rect.round_to_pixels(ui.pixels_per_point());
        if !rect.intersects(clip) {
            continue;
        }
        if let Some(v) = bar(
            ui,
            out.id.with(("qt_bar", d)),
            look,
            o,
            rect,
            content[d],
            inner.size()[d],
            offset[d],
            LINE_STEP,
        ) {
            offset[d] = v;
        }
    }
    if offset != start {
        // egui only moves an area from inside it; its state is where the
        // next frame reads the offset from.
        let mut state = egui::scroll_area::State::load(ui.ctx(), out.id).unwrap_or(out.state);
        state.set_offset(offset);
        state.store(ui.ctx(), out.id);
        out.state = state;
        ui.ctx().request_repaint();
    }
}

/// One Qt scroll bar in `rect`, for a view `viewport` long onto `content`
/// scrolled by `offset`, whose single step (hidden arrows, Scroll up/down)
/// is `line_step` (the view's `singleStep`): painted, and driven by the mouse as a `QScrollBar`
/// is (lines, pages with repeat, handle and middle-button drags through the
/// groove, the right-click menu). Returns the offset the user asked for this
/// frame, if any. Never takes keyboard focus (`Qt::NoFocus`).
#[allow(clippy::too_many_arguments)]
pub fn bar(
    ui: &mut Ui,
    id: Id,
    look: &BarLook,
    o: Orientation,
    rect: Rect,
    content: f32,
    viewport: f32,
    offset: f32,
    line_step: f32,
) -> Option<f32> {
    let d = if o == Orientation::Vertical { 1 } else { 0 };
    let line = line_step.round().max(1.0) as i32;
    let max = (content - viewport).round().max(0.0) as i32;
    let page = viewport.round() as i32;
    let length = rect.size()[d].round() as i32;
    let value = offset.round() as i32;
    let g = look.geometry(o, length, max, page, value);
    let (_, _, s0, _) = look.borders(o);
    // not focusable: a QScrollBar is Qt::NoFocus
    let response = ui.interact(rect, id, Sense::CLICK | Sense::DRAG);
    keep_focus(ui, &response);
    let mut new_value = interact(
        ui, &response, look, o, &g, rect, s0, max, page, line, value, id,
    );
    if let Some(v) = context_menu(&response, look, &g, max, page, line, value, rect, s0, d, id) {
        new_value = Some(v);
    }
    let shown = new_value.unwrap_or(value).clamp(0, max);
    let g = look.geometry(o, length, max, page, shown);
    paint(ui, look, o, rect, &g, id);
    new_value
        .map(|v| v.clamp(0, max))
        .filter(|v| *v != value)
        .map(|v| v as f32)
}

/// egui hands focus away from the focused widget on any click elsewhere;
/// Qt's bar is `Qt::NoFocus`: a click on it sends no FocusOut, so a line
/// edit neither loses its cursor nor finishes editing. From the press on a
/// bar until the pass after the release, in the window of the press,
/// egui's surrender is turned off (only one bar can be pressed at a time).
fn keep_focus(ui: &Ui, response: &Response) {
    let ctx = ui.ctx();
    if !ctx.data(|m| m.get_temp::<bool>(plugin_key()).unwrap_or(false)) {
        ctx.data_mut(|m| m.insert_temp(plugin_key(), true));
        ctx.add_plugin(KeepFocusPlugin);
    }
    let viewport = ctx.viewport_id();
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|m| {
        let r = m.get_temp_mut_or_default::<BarRects>(rects_key(viewport));
        if r.pass != pass {
            r.pass = pass;
            std::mem::swap(&mut r.rects, &mut r.last);
            r.rects.clear();
        }
        r.rects.push(response.interact_rect);
    });
    let pressed = response.hovered() && ui.input(|i| i.pointer.any_pressed());
    let keep: Option<KeepFocus> = ctx.data(|m| m.get_temp(keep_key()));
    match keep {
        None if pressed => start(ctx, viewport),
        Some(mut k) if k.viewport == viewport => {
            if pressed {
                k.released_in = None;
            } else if k.released_in.is_none() && !ui.input(|i| i.pointer.any_down()) {
                k.released_in = Some(pass);
            }
            ctx.data_mut(|m| m.insert_temp(keep_key(), k));
            ctx.request_repaint();
        }
        _ => {}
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
    line: i32,
    value: i32,
    id: Id,
) -> Option<i32> {
    let d = if o == Orientation::Vertical { 1 } else { 0 };
    let length = bar.size()[d].round() as i32;
    let along = |p: Pos2| (p[d] - bar.min[d] - s0).floor() as i32;
    let now = ui.input(|i| i.time);
    let drag_id = id.with("drag");
    let mut drag: Drag = ui.ctx().data(|m| m.get_temp(drag_id)).unwrap_or_default();
    let (pressed_left, pressed_middle, down, pos) = ui.input(|i| {
        (
            i.pointer.button_pressed(egui::PointerButton::Primary),
            i.pointer.button_pressed(egui::PointerButton::Middle),
            i.pointer.primary_down() || i.pointer.middle_down(),
            i.pointer.interact_pos(),
        )
    });
    let mut new_value = None;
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
    ui.ctx().data_mut(|m| {
        if drag.part.is_some() {
            m.insert_temp(drag_id, drag);
        } else {
            m.remove_temp::<Drag>(drag_id);
        }
    });
    new_value
}

fn paint(ui: &Ui, look: &BarLook, o: Orientation, bar: Rect, g: &BarGeometry, id: Id) {
    let ppp = ui.pixels_per_point();
    let key = [
        (bar.min.x * ppp).round() as i64,
        (bar.min.y * ppp).round() as i64,
        (bar.width() * ppp).round() as i64,
        (bar.height() * ppp).round() as i64,
        (ppp * 1000.0).round() as i64,
        i64::from(g.handle_pos),
        i64::from(g.handle_len),
        o as i64,
        look.key(),
    ];
    let cache_id = id.with("cache");
    let cached: Option<std::sync::Arc<Cache>> = ui.ctx().data(|m| m.get_temp(cache_id));
    let mesh = match cached {
        Some(c) if c.key == key => c.mesh.clone(),
        _ => {
            let (pw, ph, img) = look.rasterize(o, bar.width(), bar.height(), ppp, g);
            let mesh = std::sync::Arc::new(mesh_of(pw, ph, &img, ppp, bar.min));
            ui.ctx().data_mut(|m| {
                m.insert_temp(
                    cache_id,
                    std::sync::Arc::new(Cache {
                        key,
                        mesh: mesh.clone(),
                    }),
                )
            });
            mesh
        }
    };
    ui.painter().add(Shape::Mesh(mesh));
}

/// A mesh that reproduces `img` exactly at `origin`: one quad per run of one
/// colour in a row, merged with the same runs of the rows below. (Quads, not
/// `Shape::rect_filled`: the tessellator drops 1 by 1 px rectangles.)
fn mesh_of(pw: usize, ph: usize, img: &[Rgba], ppp: f32, origin: Pos2) -> egui::Mesh {
    // Rebuilt on every frame the handle moves (a scroll), so it allocates
    // only the mesh itself: rows are compared as pixels, runs are walked in
    // place, and the mesh is sized before it is filled (perf gate
    // frame_allocs_scroll).
    let row = |y: usize| &img[y * pw..(y + 1) * pw];
    // Calls `each(x0, x1, colour)` for every opaque run of one colour in `row`.
    fn runs(row: &[Rgba], mut each: impl FnMut(usize, usize, Rgba)) {
        let mut x = 0;
        while x < row.len() {
            let c = row[x];
            let mut e = x + 1;
            while e < row.len() && row[e] == c {
                e += 1;
            }
            if c[3] != 0 {
                each(x, e, c);
            }
            x = e;
        }
    }
    // Calls `each(y0, y1)` for every band of identical rows.
    let bands = |each: &mut dyn FnMut(usize, usize)| {
        let mut y = 0;
        while y < ph {
            let mut e = y + 1;
            while e < ph && row(e) == row(y) {
                e += 1;
            }
            each(y, e);
            y = e;
        }
    };
    let mut quads = 0;
    bands(&mut |y, _| runs(row(y), |_, _, _| quads += 1));
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve_exact(quads * 4);
    mesh.indices.reserve_exact(quads * 6);
    bands(&mut |y, e| {
        runs(row(y), |x0, x1, c| {
            let rect = Rect::from_min_max(
                origin + egui::vec2(x0 as f32 / ppp, y as f32 / ppp),
                origin + egui::vec2(x1 as f32 / ppp, e as f32 / ppp),
            );
            mesh.add_colored_rect(
                rect,
                Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]),
            );
        })
    });
    mesh
}

#[allow(clippy::too_many_arguments)]
fn context_menu(
    response: &Response,
    look: &BarLook,
    g: &BarGeometry,
    max: i32,
    page: i32,
    line: i32,
    value: i32,
    bar: Rect,
    s0: f32,
    d: usize,
    id: Id,
) -> Option<i32> {
    // QScrollBar::contextMenuEvent: Scroll here, Top/Bottom (Left edge/Right
    // edge), Page up/down (left/right), Scroll up/down (left/right).
    // "Scroll here" uses where the menu was asked for: remember it then.
    let at_id = id.with("menu_at");
    if response.secondary_clicked() {
        if let Some(p) = response.interact_pointer_pos() {
            let at = (p[d] - bar.min[d] - s0).floor() as i32;
            response.ctx.data_mut(|m| m.insert_temp(at_id, at));
        }
    }
    let vertical = d == 1;
    let mut chosen = None;
    response.context_menu(|ui| {
        if ui.button("Scroll here").clicked() {
            // pixelPosToRangeValue(pos): the handle's start goes to the
            // point, mapped over the groove.
            if let Some(at) = ui.ctx().data(|m| m.get_temp::<i32>(at_id)) {
                chosen = Some(look.value_at(g, max, at));
            }
            ui.close();
        }
        ui.separator();
        for (label, v) in [
            (if vertical { "Top" } else { "Left edge" }, 0),
            (if vertical { "Bottom" } else { "Right edge" }, max),
        ] {
            if ui.button(label).clicked() {
                chosen = Some(v);
                ui.close();
            }
        }
        ui.separator();
        for (label, v) in [
            (if vertical { "Page up" } else { "Page left" }, value - page),
            (
                if vertical { "Page down" } else { "Page right" },
                value + page,
            ),
        ] {
            if ui.button(label).clicked() {
                chosen = Some(v);
                ui.close();
            }
        }
        ui.separator();
        for (label, v) in [
            (
                if vertical { "Scroll up" } else { "Scroll left" },
                value - line,
            ),
            (
                if vertical {
                    "Scroll down"
                } else {
                    "Scroll right"
                },
                value + line,
            ),
        ] {
            if ui.button(label).clicked() {
                chosen = Some(v);
                ui.close();
            }
        }
    });
    chosen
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

/// Which bars the area showed this frame, `[horizontal, vertical]`.
pub fn shown_bars(state: &egui::scroll_area::State) -> [bool; 2] {
    let b = state.shown_bars();
    [b.x, b.y]
}
