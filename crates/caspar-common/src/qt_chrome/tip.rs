//! `QToolTip` as the client shows it.
//!
//! `QTipLabel` is a `QLabel`: margin 3 (1 + `PM_ToolTipLabelFrameWidth`),
//! indent 1, one pixel wider than its size hint; the style paints the
//! palette's `ToolTipBase` with a 1 px frame in `ToolTipText`. The sheets
//! only set `QToolTip { font-size }` (11 px; 12 px in Curve on Linux and
//! Mac), so the colours are the platform's: Fusion's #ffffdc on Linux,
//! `COLOR_INFOBK` (#ffffe1) on Windows, both with black text.
//!
//! `QTipLabel::placeTip` puts it at the pointer plus (2, cursor height),
//! moved left by its width plus 4 when it would leave the screen on the
//! right and up by its height plus 24 at the bottom, then clamped onto the
//! screen. It stays where it opened while the pointer stays on the widget.
//! `QApplication` shows it after the pointer rests 700 ms
//! (`SH_ToolTip_WakeUpDelay`), at once within 2 s of the last one
//! (`SH_ToolTip_FallAsleepDelay`), and `QTipLabel` hides it after
//! `10 s + 40 ms` for every character past 100, on a click, a key or the
//! wheel, and when the pointer leaves the widget.

use egui::{
    containers::Tooltip, pos2, vec2, Align2, Area, Color32, FontId, Id, Order, Pos2, Rect,
    Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use super::chrome;

/// `SH_ToolTip_WakeUpDelay`.
pub const WAKE_UP_MS: f32 = 700.0;
/// `SH_ToolTip_FallAsleepDelay`.
pub const FALL_ASLEEP_MS: f32 = 2000.0;

/// How a theme's tooltips look on this platform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TipLook {
    /// `QToolTip { font-size }`.
    pub font_px: f32,
    /// `QPalette::ToolTipBase`.
    pub fill: Color32,
    /// `QPalette::ToolTipText`: the text and the frame.
    pub text: Color32,
    /// `QLabel::margin`: 1 + `PM_ToolTipLabelFrameWidth`.
    pub margin: f32,
    /// `QLabel::indent`.
    pub indent: f32,
    /// Where the tip opens, from the pointer: (2, cursor height).
    pub offset: Vec2,
}

impl TipLook {
    /// Fusion's tip (Linux), `font_px` text, under a 16 px cursor (the
    /// default `QPlatformCursor::size`; X11 desktops use their cursor size).
    pub fn fusion(font_px: f32) -> TipLook {
        TipLook {
            font_px,
            fill: Color32::from_rgb(255, 255, 220),
            text: Color32::BLACK,
            margin: 3.0,
            indent: 1.0,
            offset: vec2(2.0, cursor_height()),
        }
    }

    /// The tip on this platform: Windows takes `COLOR_INFOBK`.
    pub fn platform(font_px: f32) -> TipLook {
        let mut look = Self::fusion(font_px);
        if cfg!(target_os = "windows") {
            look.fill = Color32::from_rgb(255, 255, 225);
        }
        look
    }

    /// Qt's line height for the tip's font: `round(1.0688 px) + round(0.293 px)`
    /// (Open Sans' ascent and descent), one pixel more than egui's row at
    /// most sizes.
    pub fn line_height(&self) -> f32 {
        (self.font_px * 1.0688).round() + (self.font_px * 0.293).round()
    }

    /// How far down egui's text must move to sit on Qt's baseline: half the
    /// difference of the line heights, rounded up.
    pub fn text_shift(&self, ctx: &egui::Context) -> f32 {
        let row = ctx.fonts_mut(|f| f.row_height(&FontId::proportional(self.font_px)));
        ((self.line_height() - row) / 2.0).ceil().max(0.0)
    }

    /// The tip's size for plain `text`: lines are never wrapped; each is
    /// Qt's line height; the label is one pixel wider than its size hint
    /// (`QTipLabel::updateSize`).
    pub fn size(&self, ctx: &egui::Context, text: &str) -> Vec2 {
        let galley = self.galley(ctx, text);
        let lines = text.split('\n').count().max(1) as f32;
        let w = galley.size().x.ceil() + 2.0 * self.margin + self.indent + 1.0;
        let h = lines * self.line_height() + 2.0 * self.margin;
        vec2(w, h)
    }

    fn galley(&self, ctx: &egui::Context, text: &str) -> std::sync::Arc<egui::Galley> {
        let mut job = egui::text::LayoutJob::single_section(
            text.to_owned(),
            egui::TextFormat {
                font_id: FontId::proportional(self.font_px),
                color: self.text,
                line_height: Some(self.line_height()),
                ..Default::default()
            },
        );
        job.wrap.max_width = f32::INFINITY;
        ctx.fonts_mut(|f| f.layout_job(job))
    }

    /// Where Qt puts a tip of `size` for a pointer at `pointer` on `screen`.
    pub fn place(&self, pointer: Pos2, size: Vec2, screen: Rect) -> Pos2 {
        let mut p = pointer + self.offset;
        if p.x + size.x > screen.max.x {
            p.x -= 4.0 + size.x;
        }
        if p.y + size.y > screen.max.y {
            p.y -= 24.0 + size.y;
        }
        if p.y < screen.min.y {
            p.y = screen.min.y;
        }
        if p.x + size.x > screen.max.x {
            p.x = screen.max.x - size.x;
        }
        if p.x < screen.min.x {
            p.x = screen.min.x;
        }
        if p.y + size.y > screen.max.y {
            p.y = screen.max.y - size.y;
        }
        p
    }
}

/// `QPlatformCursor::size` in logical pixels: Windows' standard cursor is
/// 32 px, X11's follows `XCURSOR_SIZE` (24 by default), the rest 16.
fn cursor_height() -> f32 {
    if cfg!(target_os = "windows") {
        32.0
    } else if cfg!(all(unix, not(target_os = "macos"))) {
        std::env::var("XCURSOR_SIZE")
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|v| *v > 0.0)
            .unwrap_or(24.0)
    } else {
        16.0
    }
}

/// How long a tip stays: `QTipLabel::restartExpireTimer`.
pub fn expire_secs(text: &str) -> f64 {
    let n = text.chars().count() as f64;
    (10_000.0 + 40.0 * (n - 100.0).max(0.0)) / 1000.0
}

#[derive(Clone, Copy, Debug)]
struct Open {
    widget: Id,
    at: Pos2,
    since: f64,
    /// Hidden (expired, or closed by a key, press or wheel) with the pointer
    /// here: it stays hidden until the pointer moves.
    expired_at: Option<Pos2>,
    /// The pass this widget last claimed the tip in: one tip per pass, as
    /// Qt shows only the tip of the widget under the pointer.
    pass: u64,
}

fn open_id() -> Id {
    Id::unique("caspar_common::qt_chrome::tip::open")
}

/// Shows Qt's tooltip on a response, enabled or not.
pub trait QtTip {
    /// The tooltip `text`, plain, as Qt shows `setToolTip(text)`.
    fn qt_tip(self, text: impl Into<String>) -> Self;
    /// Qt's tooltip frame around custom contents (a rich `setToolTip`).
    fn qt_tip_ui(self, add: impl FnOnce(&mut Ui)) -> Self;
}

impl QtTip for Response {
    fn qt_tip(self, text: impl Into<String>) -> Self {
        let text = text.into();
        if text.is_empty() {
            return self;
        }
        describe_for_accessibility(&self, &text);
        let look = chrome(&self.ctx).tip;
        let size = look.size(&self.ctx, &text);
        show(&self, &text, size, |ui, pos| {
            draw_text_tip(ui, &look, &text, pos, size)
        });
        self
    }

    fn qt_tip_ui(self, add: impl FnOnce(&mut Ui)) -> Self {
        let look = chrome(&self.ctx).tip;
        let mut add = Some(add);
        let area_id = Tooltip::tooltip_id(self.id, 0);
        let last = egui::AreaState::load(&self.ctx, area_id)
            .and_then(|s| s.size)
            .unwrap_or(Vec2::ZERO);
        show(&self, "", last, |ui, pos| {
            // lay the contents out, then put the frame under them
            let where_frame = ui.painter().add(egui::Shape::Noop);
            let inner = Rect::from_min_size(pos + Vec2::splat(look.margin), Vec2::splat(4096.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            child.style_mut().visuals.override_text_color = Some(look.text);
            if let Some(add) = add.take() {
                add(&mut child);
            }
            let rect = child.min_rect().expand(look.margin);
            let rect = Rect::from_min_max(pos, pos2(rect.max.x + 1.0, rect.max.y));
            ui.painter().set(where_frame, frame_shape(&look, rect));
            rect.size()
        });
        self
    }
}

fn draw_text_tip(ui: &Ui, look: &TipLook, text: &str, pos: Pos2, size: Vec2) -> Vec2 {
    let rect = Rect::from_min_size(pos, size);
    ui.painter().add(frame_shape(look, rect));
    let galley = look.galley(ui.ctx(), text);
    ui.painter().galley(
        pos + vec2(look.margin + look.indent, look.margin),
        galley,
        look.text,
    );
    size
}

/// Draws the theme's tip for plain `text` with its top left corner at
/// `pos`, now, in the tooltip layer `id` (for pictures and tests).
pub fn paint_tip_at(ctx: &egui::Context, id: Id, text: &str, pos: Pos2) -> Rect {
    let look = chrome(ctx).tip;
    let size = look.size(ctx, text);
    Area::new(id)
        .fade_in(false)
        .order(Order::Tooltip)
        .interactable(false)
        .fixed_pos(pos)
        .constrain(false)
        .show(ctx, |ui| {
            draw_text_tip(ui, &look, text, pos, size);
            ui.allocate_rect(Rect::from_min_size(pos, size), Sense::hover());
        });
    Rect::from_min_size(pos, size)
}

/// egui's `on_hover_text` makes the text the widget's accessible
/// description, and its name when it has none (icon buttons).
fn describe_for_accessibility(response: &Response, text: &str) {
    if response.ctx.has_accesskit_node(response.id) {
        response.ctx.accesskit_node_builder(response.id, |node| {
            if node.description().is_none() {
                node.set_description(text);
            }
            if node.role() != egui::accesskit::Role::Label
                && node.labelled_by().is_empty()
                && node.label().is_none_or(str::is_empty)
            {
                node.set_label(text);
            }
        });
    }
}

fn frame_shape(look: &TipLook, rect: Rect) -> egui::Shape {
    egui::Shape::Rect(egui::epaint::RectShape::new(
        rect,
        0.0,
        look.fill,
        Stroke::new(1.0, look.text),
        StrokeKind::Inside,
    ))
}

/// Decides whether the tip for `response` shows this frame and draws it,
/// `size` big, with `draw(ui, top_left) -> size` in its own tooltip layer.
fn show(response: &Response, text: &str, size: Vec2, draw: impl FnOnce(&mut Ui, Pos2) -> Vec2) {
    let ctx = &response.ctx;
    let look = chrome(ctx).tip;
    let now = ctx.input(|i| i.time);
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let open: Option<Open> = ctx.data(|d| d.get_temp(open_id()));
    let ours = open.is_some_and(|o| o.widget == response.id);
    let on_widget = pointer.is_some_and(|p| response.rect.contains(p))
        && ctx.rect_contains_pointer(response.layer_id, response.rect);
    // egui's rules decide the wake-up (700 ms still, at once after another
    // tip, none while dragging or right after a click).
    let wanted = on_widget && (ours || Tooltip::should_show_tooltip(response, false));
    let closing = ctx.input(|i| {
        i.pointer.any_pressed()
            || i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { pressed: true, .. } | egui::Event::MouseWheel { .. }
                )
            })
    });
    let pass = ctx.cumulative_pass_nr();
    if open.is_some_and(|o| !ours && o.pass == pass) {
        // another widget's tip already showed (or stayed hidden) this pass
        return;
    }
    let Some(pointer) = pointer.filter(|_| wanted) else {
        if ours {
            ctx.data_mut(|d| d.remove::<Open>(open_id()));
        }
        return;
    };
    let mut state = match open {
        Some(o) if ours => o,
        _ => Open {
            widget: response.id,
            at: pointer,
            since: now,
            expired_at: None,
            pass,
        },
    };
    state.pass = pass;
    if closing {
        // QTipLabel hides on a key, a press or the wheel; a new one needs
        // the pointer to move and rest again
        state.expired_at = Some(pointer);
        ctx.data_mut(|d| d.insert_temp(open_id(), state));
        return;
    }
    if let Some(at) = state.expired_at {
        // hidden: until the pointer moves, then it wakes again
        if at.distance(pointer) < 0.5 {
            ctx.data_mut(|d| d.insert_temp(open_id(), state));
            return;
        }
        state = Open {
            widget: response.id,
            at: pointer,
            since: now,
            expired_at: None,
            pass,
        };
    }
    let expire = expire_secs(text);
    if now - state.since > expire {
        state.expired_at = Some(pointer);
        ctx.data_mut(|d| d.insert_temp(open_id(), state));
        return;
    }
    ctx.request_repaint_after_secs((expire - (now - state.since)).max(0.0) as f32);
    ctx.data_mut(|d| d.insert_temp(open_id(), state));
    // keep egui's grace time (another tip at once) working
    ctx.data_mut(|d| d.insert_temp::<f64>(Id::unique("when_was_a_toolip_last_shown"), now));

    let pos = look.place(state.at, size, ctx.content_rect()).round();
    Area::new(Tooltip::tooltip_id(response.id, 0))
        .fade_in(false)
        .order(Order::Tooltip)
        .interactable(false)
        .sense(Sense::hover())
        .pivot(Align2::LEFT_TOP)
        .fixed_pos(pos)
        .constrain(false)
        .show(ctx, |ui| {
            let used = draw(ui, pos);
            ui.allocate_rect(Rect::from_min_size(pos, used), Sense::hover());
        });
}
