//! The window frame on a Wayland desktop that does not draw one (GNOME).
//!
//! On Wayland the compositor draws title bars only for clients that ask
//! through `zxdg_decoration_manager_v1`, and GNOME's mutter does not offer
//! that protocol. Qt 6.4 (the C++ client's Qt) then draws its own frame,
//! the "bradient" decoration plugin (`qtwayland` 6.4.2,
//! `src/plugins/decorations/bradient/main.cpp`): a 30 px light grey title
//! bar with the window icon, the title in the middle and minimise,
//! maximise and close glyphs, 3 px borders on the other sides, all one
//! rounded rectangle. winit would draw its own fallback frame there (a dark
//! bar with square buttons and no title), so on such a desktop the window
//! asks for no decorations and this module draws Qt's frame instead, with
//! Qt's hit areas, cursors and button behaviour. Work item 390,
//! `docs/visual/linux-desktops.md`.
//!
//! Every top-level window uses it: the main window (caspar-ui) and, once
//! dialogs are windows of their own, each dialog, as each Qt dialog has the
//! same frame.
//!
//! Where the compositor offers the protocol (KDE Plasma, Sway) and on X11,
//! the window manager's frame is kept, as Qt keeps it.

use egui::{
    Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, ResizeDirection, Stroke, Vec2,
    ViewportCommand,
};
use std::sync::atomic::{AtomicBool, Ordering};

/// `QMargins(3, 30, 3, 3)`: the frame around the window's contents.
pub const TOP: f32 = 30.0;
/// The left, right and bottom borders.
pub const SIDE: f32 = 3.0;
/// `BUTTON_WIDTH`.
const BUTTON_WIDTH: f32 = 18.0;
/// `BUTTON_SPACING`.
const BUTTON_SPACING: f32 = 5.0;
/// `BUTTONS_RIGHT_MARGIN`.
const BUTTONS_RIGHT_MARGIN: f32 = 8.0;
/// The window icon, 22 px square at (`SIDE` + `BUTTON_SPACING`, 4).
const ICON: f32 = 22.0;
/// The title's pixel size (`font.setPixelSize(14)`), in the application
/// font (Open Sans).
const TITLE_PX: f32 = 14.0;
/// The application font's egui family (registered by caspar-ui's theme).
const TITLE_FONT: &str = "OpenSans-Regular";

/// Qt's default palette: `QPalette::Window`.
pub const BACKGROUND: Color32 = Color32::from_rgb(0xef, 0xef, 0xef);
/// `QPalette::WindowText` (active window).
const FOREGROUND: Color32 = Color32::BLACK;
/// `QPalette::Disabled, QPalette::WindowText` (inactive window).
const FOREGROUND_INACTIVE: Color32 = Color32::from_rgb(0xbe, 0xbe, 0xbe);

/// eframe's default clear colour, `(12, 12, 12, 180)` premultiplied, as an
/// opaque window shows it.
pub const CLEAR: Color32 = Color32::from_rgb(8, 8, 8);

static DRAWN: AtomicBool = AtomicBool::new(false);

/// Whether this window draws Qt's frame itself (decided once in [`decide`]).
pub fn drawn() -> bool {
    DRAWN.load(Ordering::Relaxed)
}

/// Decides, before the window opens, whether it draws its own frame: on a
/// Wayland compositor without server-side decorations, as Qt decides.
/// winit takes Wayland whenever it can connect to one, as Qt 6.4 does, so
/// the same connection test answers both. `QT_WAYLAND_DISABLE_WINDOWDECORATION`
/// set to a non-zero number (Qt reads it with `toInt()`) leaves the window
/// with no frame at all there ([`frameless`]).
pub fn decide() -> bool {
    let disabled = decoration_disabled(
        std::env::var("QT_WAYLAND_DISABLE_WINDOWDECORATION")
            .ok()
            .as_deref(),
    );
    let (draw, frameless) = match wayland_globals() {
        Some(globals) => (needs_frame(&globals, disabled), disabled),
        None => (false, false),
    };
    DRAWN.store(draw, Ordering::Relaxed);
    FRAMELESS.store(frameless, Ordering::Relaxed);
    draw
}

/// Whether the window has no frame at all: Qt on Wayland with its
/// decorations turned off (decided in [`decide`]).
pub fn frameless() -> bool {
    FRAMELESS.load(Ordering::Relaxed)
}

static FRAMELESS: AtomicBool = AtomicBool::new(false);

/// `qEnvironmentVariableIntValue`: a number other than 0 turns them off;
/// anything else (unset, empty, "0", "yes") leaves them on.
pub fn decoration_disabled(value: Option<&str>) -> bool {
    value
        .and_then(|v| v.trim().parse::<i64>().ok())
        .is_some_and(|v| v != 0)
}

/// Qt's rule, from the compositor's globals.
pub fn needs_frame(globals: &[String], disabled: bool) -> bool {
    !disabled && !globals.iter().any(|g| g == "zxdg_decoration_manager_v1")
}

#[cfg(target_os = "linux")]
fn wayland_globals() -> Option<Vec<String>> {
    use wayland_client::{protocol::wl_registry, Connection, Dispatch, QueueHandle};

    struct Globals(Vec<String>);
    impl Dispatch<wl_registry::WlRegistry, ()> for Globals {
        fn event(
            state: &mut Self,
            _: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global { interface, .. } = event {
                state.0.push(interface);
            }
        }
    }

    // A compositor that hands its socket over (WAYLAND_SOCKET, one fd for
    // one connection) leaves nothing to probe with: connecting here would
    // take the fd and clear the variable, and the window could not
    // connect. Leave the frame to winit then.
    if std::env::var_os("WAYLAND_SOCKET").is_some() {
        return None;
    }
    let connection = Connection::connect_to_env().ok()?;
    let mut queue = connection.new_event_queue();
    let _registry = connection.display().get_registry(&queue.handle(), ());
    let mut globals = Globals(Vec::new());
    queue.roundtrip(&mut globals).ok()?;
    Some(globals.0)
}

#[cfg(not(target_os = "linux"))]
fn wayland_globals() -> Option<Vec<String>> {
    None
}

/// The window's size with the frame around `inner`: Qt sizes the window's
/// contents and adds the decoration's margins outside.
pub fn outer_size(inner: Vec2) -> Vec2 {
    inner + Vec2::new(2.0 * SIDE, TOP + SIDE)
}

/// The parts of the frame, for hit tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Starts a resize in that direction.
    Resize(ResizeDirection),
    /// The close button.
    Close,
    /// The maximise button.
    Maximize,
    /// The minimise button.
    Minimize,
    /// The rest of the title bar: starts a move.
    Title,
    /// The window's contents.
    Contents,
}

/// The close button's box in a window `width` wide (`closeButtonRect`).
pub fn close_rect(width: f32) -> Rect {
    button_rect(width, 0.0)
}

/// `maximizeButtonRect`.
pub fn maximize_rect(width: f32) -> Rect {
    button_rect(width, 1.0)
}

/// `minimizeButtonRect`.
pub fn minimize_rect(width: f32) -> Rect {
    button_rect(width, 2.0)
}

fn button_rect(width: f32, index: f32) -> Rect {
    let x = width - BUTTON_WIDTH * (index + 1.0) - BUTTON_SPACING * index - BUTTONS_RIGHT_MARGIN;
    // (margins().top() - BUTTON_WIDTH) / 2 in qreal: 6.
    Rect::from_min_size(
        Pos2::new(x, (TOP - BUTTON_WIDTH) / 2.0),
        Vec2::splat(BUTTON_WIDTH),
    )
}

/// What a press at `p` (window coordinates, frame included) does, as
/// `handleMouse`/`processMouse*` decide. The top resize strip is
/// `margins().bottom()` (3 px) high, as in Qt.
pub fn hit(p: Pos2, size: Vec2) -> Part {
    let (w, h) = (size.x, size.y);
    let left = p.x <= SIDE;
    let right = p.x > w - 1.0 - SIDE;
    if p.y <= TOP {
        if p.y <= SIDE {
            return Part::Resize(if left {
                ResizeDirection::NorthWest
            } else if right {
                ResizeDirection::NorthEast
            } else {
                ResizeDirection::North
            });
        }
        if left {
            return Part::Resize(ResizeDirection::West);
        }
        if right {
            return Part::Resize(ResizeDirection::East);
        }
        if close_rect(w).contains(p) {
            return Part::Close;
        }
        if maximize_rect(w).contains(p) {
            return Part::Maximize;
        }
        if minimize_rect(w).contains(p) {
            return Part::Minimize;
        }
        return Part::Title;
    }
    if p.y > h - 1.0 - SIDE {
        return Part::Resize(if left {
            ResizeDirection::SouthWest
        } else if right {
            ResizeDirection::SouthEast
        } else {
            ResizeDirection::South
        });
    }
    if left {
        return Part::Resize(ResizeDirection::West);
    }
    if right {
        return Part::Resize(ResizeDirection::East);
    }
    Part::Contents
}

/// The cursor Qt shows over a part (`setMouseCursor`): `SplitVCursor` on the
/// top and bottom edges, `SplitHCursor` on the sides, the diagonal size
/// cursors in the corners, the normal cursor elsewhere.
pub fn cursor(part: Part) -> Option<CursorIcon> {
    match part {
        Part::Resize(ResizeDirection::North | ResizeDirection::South) => {
            Some(CursorIcon::ResizeRow)
        }
        Part::Resize(ResizeDirection::East | ResizeDirection::West) => {
            Some(CursorIcon::ResizeColumn)
        }
        Part::Resize(ResizeDirection::NorthWest | ResizeDirection::SouthEast) => {
            Some(CursorIcon::ResizeNwSe)
        }
        Part::Resize(ResizeDirection::NorthEast | ResizeDirection::SouthWest) => {
            Some(CursorIcon::ResizeNeSw)
        }
        _ => None,
    }
}

/// The frame's state between frames: the button pressed (Qt acts on the
/// release over the same button) and the icon texture.
pub struct Frame {
    pressed: Option<Part>,
    icon_png: &'static [u8],
    icon: Option<(egui::TextureHandle, f32)>,
}

impl Frame {
    /// A frame showing `icon_png` (the window icon, PNG) in its title bar.
    pub fn new(icon_png: &'static [u8]) -> Self {
        Frame {
            pressed: None,
            icon_png,
            icon: None,
        }
    }

    /// Reserves the frame's strips around everything else and draws it. Call
    /// before any other panel, so the menu bar and the dock sit inside it.
    pub fn show(&mut self, ui: &mut egui::Ui, title: &str) {
        let ctx = ui.ctx().clone();
        // Qt draws no decoration on a full-screen window.
        if ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
            return;
        }
        let whole = ctx.content_rect();
        let (active, maximized) = ctx.input(|i| {
            (
                i.viewport().focused.unwrap_or(true),
                i.viewport().maximized.unwrap_or(false),
            )
        });
        for panel in [
            egui::Panel::top("qt-frame-top").exact_size(TOP),
            egui::Panel::bottom("qt-frame-bottom").exact_size(SIDE),
            egui::Panel::left("qt-frame-left").exact_size(SIDE),
            egui::Panel::right("qt-frame-right").exact_size(SIDE),
        ] {
            panel
                .frame(egui::Frame::NONE)
                .resizable(false)
                .show_separator_line(false)
                .show(ui, |_| {});
        }
        let painter = ctx.layer_painter(egui::LayerId::background());
        // Under the panels, what the opaque window's clear colour showed
        // before the window became transparent for the rounded corners.
        let inner = Rect::from_min_max(
            whole.min + Vec2::new(SIDE, TOP),
            whole.max - Vec2::splat(SIDE),
        );
        painter.rect_filled(inner, 0.0, CLEAR);
        // One rounded rectangle, seen through the four strips.
        for strip in [
            Rect::from_min_max(whole.min, Pos2::new(whole.max.x, whole.min.y + TOP)),
            Rect::from_min_max(Pos2::new(whole.min.x, whole.max.y - SIDE), whole.max),
            Rect::from_min_max(
                Pos2::new(whole.min.x, inner.min.y),
                Pos2::new(inner.min.x, inner.max.y),
            ),
            Rect::from_min_max(
                Pos2::new(inner.max.x, inner.min.y),
                Pos2::new(whole.max.x, inner.max.y),
            ),
        ] {
            painter
                .with_clip_rect(strip)
                .rect_filled(whole, CornerRadius::same(3), BACKGROUND);
        }
        let pen = if active {
            FOREGROUND
        } else {
            FOREGROUND_INACTIVE
        };
        let at = |r: Rect| r.translate(whole.min.to_vec2());
        // Window icon.
        let png = self.icon_png;
        // Made again when the scale changes (another monitor), as Qt paints
        // its decoration icon at the window's current scale.
        let ppp = ctx.pixels_per_point();
        if self
            .icon
            .as_ref()
            .is_some_and(|(_, made_for)| *made_for != ppp)
        {
            self.icon = None;
        }
        let (icon, _) = self.icon.get_or_insert_with(|| (load_icon(&ctx, png), ppp));
        let icon_rect = at(Rect::from_min_size(
            Pos2::new(SIDE + BUTTON_SPACING, 4.0),
            Vec2::splat(ICON),
        ));
        painter.image(
            icon.id(),
            icon_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        // Title, centred in the whole bar, clipped between icon and buttons.
        let width = whole.width();
        if !title.is_empty() {
            let mut family = egui::FontFamily::Name(TITLE_FONT.into());
            if !ctx.fonts(|f| f.families().contains(&family)) {
                family = egui::FontFamily::Proportional;
            }
            let galley =
                painter.layout_no_wrap(title.to_owned(), FontId::new(TITLE_PX, family), pen);
            let size = galley.size();
            let pos = whole.min
                + Vec2::new(
                    ((width - size.x) / 2.0).trunc(),
                    ((TOP - size.y) / 2.0).trunc(),
                );
            let clip = at(Rect::from_min_max(
                Pos2::new(SIDE + BUTTON_SPACING + ICON + BUTTON_SPACING, 0.0),
                Pos2::new(minimize_rect(width).min.x - BUTTON_SPACING, TOP),
            ));
            painter.with_clip_rect(clip).galley(pos, galley, pen);
        }
        // Close: two 2 px lines across height / 2.3, antialiased.
        let close = at(close_rect(width));
        let cross = close.height() / 2.3;
        let c = Rect::from_center_size(close.center(), Vec2::splat(cross));
        let thick = Stroke::new(2.0, pen);
        painter.line_segment([c.left_top(), c.right_bottom()], thick);
        painter.line_segment([c.left_bottom(), c.right_top()], thick);
        // Maximise: a 1 px box with a doubled top line, or two boxes when
        // maximised; not antialiased (pixel-aligned here).
        let max = at(maximize_rect(width)).shrink2(Vec2::new(4.0, 5.0));
        let thin = Stroke::new(1.0, pen);
        let pixel =
            |r: Rect| Rect::from_min_max(r.min + Vec2::splat(0.5), r.max + Vec2::splat(0.5));
        if maximized {
            let back =
                Rect::from_min_max(max.min + Vec2::new(2.0, 0.0), max.max - Vec2::new(0.0, 2.0));
            let front =
                Rect::from_min_max(max.min + Vec2::new(0.0, 2.0), max.max - Vec2::new(2.0, 0.0));
            painter.rect_stroke(pixel(back), 0.0, thin, egui::StrokeKind::Middle);
            painter.rect_filled(pixel(front), 0.0, BACKGROUND);
            painter.rect_stroke(pixel(front), 0.0, thin, egui::StrokeKind::Middle);
        } else {
            painter.rect_stroke(pixel(max), 0.0, thin, egui::StrokeKind::Middle);
            painter.line_segment(
                [
                    Pos2::new(max.min.x + 0.5, max.min.y + 1.5),
                    Pos2::new(max.max.x + 0.5, max.min.y + 1.5),
                ],
                thin,
            );
        }
        // Minimise: one 2 px line at the bottom of the box.
        let min = at(minimize_rect(width)).shrink(5.0);
        painter.line_segment(
            [
                Pos2::new(min.min.x, min.max.y),
                Pos2::new(min.max.x + 1.0, min.max.y),
            ],
            thick,
        );
        self.interact(&ctx, whole, maximized);
    }

    fn interact(&mut self, ctx: &egui::Context, whole: Rect, maximized: bool) {
        let (pointer, pressed, released, secondary) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
                i.pointer.secondary_pressed(),
            )
        });
        let Some(pointer) = pointer else { return };
        let mut part = hit(pointer - whole.min.to_vec2(), whole.size());
        // A press over a dialog, menu or popup (any layer above the
        // window's own panels) is that layer's, as Qt gives a press to the
        // widget on top; a modal's backdrop covers the frame too.
        if ctx
            .layer_id_at(pointer)
            .is_some_and(|layer| layer.order != egui::Order::Background)
        {
            part = Part::Contents;
        }
        if part == Part::Contents {
            if released {
                self.pressed = None;
            }
            return;
        }
        if let Some(icon) = cursor(part) {
            ctx.set_cursor_icon(icon);
        }
        if secondary && part == Part::Title {
            // Qt asks the compositor for its window menu
            // (xdg_toplevel.show_window_menu); egui has no command for it.
            return;
        }
        if pressed {
            match part {
                Part::Resize(direction) => {
                    ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction))
                }
                Part::Title => ctx.send_viewport_cmd(ViewportCommand::StartDrag),
                Part::Close | Part::Maximize | Part::Minimize => self.pressed = Some(part),
                Part::Contents => {}
            }
        }
        if released {
            if self.pressed == Some(part) {
                match part {
                    Part::Close => ctx.send_viewport_cmd(ViewportCommand::Close),
                    Part::Maximize => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                    Part::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                    _ => {}
                }
            }
            self.pressed = None;
        }
    }
}

/// The window icon at 22 px, scaled down from the PNG `png` by area
/// averaging, as `QIcon::paint` scales with `Qt::SmoothTransformation`.
fn load_icon(ctx: &egui::Context, png: &[u8]) -> egui::TextureHandle {
    let size = (ICON * ctx.pixels_per_point()).round().max(1.0) as usize;
    let image = image::load_from_memory(png).map(|i| i.to_rgba8()).ok();
    let pixels = match image {
        Some(source) => area_scale(
            source.as_raw(),
            source.width() as usize,
            source.height() as usize,
            size,
        ),
        None => vec![0; size * size * 4],
    };
    ctx.load_texture(
        "qt-frame-icon",
        egui::ColorImage::from_rgba_unmultiplied([size, size], &pixels),
        egui::TextureOptions::LINEAR,
    )
}

/// Box-filter downscale of an RGBA picture to `size` square.
pub fn area_scale(rgba: &[u8], width: usize, height: usize, size: usize) -> Vec<u8> {
    // Averaged premultiplied, as Qt's smooth scaling of ARGB32_Premultiplied
    // does: transparent (0,0,0,0) neighbours add no black to the edge.
    let mut out = vec![0u8; size * size * 4];
    for oy in 0..size {
        let (y0, y1) = (
            oy * height / size,
            ((oy + 1) * height / size).max(oy * height / size + 1),
        );
        for ox in 0..size {
            let (x0, x1) = (
                ox * width / size,
                ((ox + 1) * width / size).max(ox * width / size + 1),
            );
            let mut sum = [0u32; 4];
            for y in y0..y1.min(height) {
                for x in x0..x1.min(width) {
                    let p = (y * width + x) * 4;
                    let alpha = u32::from(rgba[p + 3]);
                    for (c, s) in sum.iter_mut().take(3).enumerate() {
                        *s += u32::from(rgba[p + c]) * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let n = ((y1.min(height) - y0) * (x1.min(width) - x0)).max(1) as u32;
            let o = (oy * size + ox) * 4;
            let alpha = sum[3] / n;
            out[o + 3] = alpha as u8;
            for c in 0..3 {
                // Back to straight colour: the summed colour over the summed
                // alpha (fully transparent stays 0).
                out[o + c] = sum[c].checked_div(sum[3]).unwrap_or(0).min(255) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // The C++ client's window on GNOME 46 (Qt 6.4.2 bradient), measured in
    // tests/visual/desktops pictures: 1466 px wide with the frame.
    #[test]
    fn buttons_sit_where_qt_puts_them() {
        let w = 1466.0;
        assert_eq!(
            close_rect(w),
            Rect::from_min_size(Pos2::new(1440.0, 6.0), Vec2::splat(18.0))
        );
        assert_eq!(maximize_rect(w).min.x, 1417.0);
        assert_eq!(minimize_rect(w).min.x, 1394.0);
    }

    #[test]
    fn frame_adds_qt_margins() {
        assert_eq!(
            outer_size(Vec2::new(1460.0, 950.0)),
            Vec2::new(1466.0, 983.0)
        );
    }

    #[test]
    fn hit_areas_follow_process_mouse() {
        let size = Vec2::new(1466.0, 983.0);
        assert_eq!(
            hit(Pos2::new(1.0, 1.0), size),
            Part::Resize(ResizeDirection::NorthWest)
        );
        assert_eq!(
            hit(Pos2::new(700.0, 2.0), size),
            Part::Resize(ResizeDirection::North)
        );
        assert_eq!(
            hit(Pos2::new(1465.0, 0.0), size),
            Part::Resize(ResizeDirection::NorthEast)
        );
        assert_eq!(hit(Pos2::new(700.0, 15.0), size), Part::Title);
        assert_eq!(hit(Pos2::new(1449.0, 15.0), size), Part::Close);
        assert_eq!(hit(Pos2::new(1426.0, 15.0), size), Part::Maximize);
        assert_eq!(hit(Pos2::new(1403.0, 15.0), size), Part::Minimize);
        assert_eq!(
            hit(Pos2::new(2.0, 500.0), size),
            Part::Resize(ResizeDirection::West)
        );
        assert_eq!(
            hit(Pos2::new(1464.0, 500.0), size),
            Part::Resize(ResizeDirection::East)
        );
        assert_eq!(
            hit(Pos2::new(700.0, 981.0), size),
            Part::Resize(ResizeDirection::South)
        );
        assert_eq!(
            hit(Pos2::new(1.0, 981.0), size),
            Part::Resize(ResizeDirection::SouthWest)
        );
        assert_eq!(hit(Pos2::new(700.0, 500.0), size), Part::Contents);
        assert_eq!(
            cursor(Part::Resize(ResizeDirection::North)),
            Some(CursorIcon::ResizeRow)
        );
        assert_eq!(cursor(Part::Title), None);
    }

    #[test]
    fn frame_only_without_server_side_decorations() {
        let gnome = ["wl_compositor".to_owned(), "xdg_wm_base".to_owned()];
        let kde = [
            "xdg_wm_base".to_owned(),
            "zxdg_decoration_manager_v1".to_owned(),
        ];
        assert!(needs_frame(&gnome, false));
        assert!(!needs_frame(&kde, false));
        assert!(!needs_frame(&gnome, true));
    }

    fn commands_after(button: egui::PointerButton, at: Pos2) -> Vec<ViewportCommand> {
        commands_after_with(button, at, false)
    }

    /// With `covered`, a dialog-like area lies over the title bar.
    fn commands_after_with(
        button: egui::PointerButton,
        at: Pos2,
        covered: bool,
    ) -> Vec<ViewportCommand> {
        let ctx = egui::Context::default();
        let mut frame = Frame::new(&[]);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1466.0, 983.0));
        let mut commands = Vec::new();
        for pressed in [false, false, true] {
            let mut raw = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            raw.events.push(egui::Event::PointerMoved(at));
            if pressed {
                raw.events.push(egui::Event::PointerButton {
                    pos: at,
                    button,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut out = ctx.run_ui(raw, |ui| {
                frame.show(ui, "CasparCG Client");
                if covered {
                    egui::Area::new(egui::Id::unique("dialog"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(Pos2::new(600.0, 0.0))
                        .show(ui.ctx(), |ui| {
                            ui.allocate_space(Vec2::new(300.0, 200.0));
                        });
                }
            });
            out.textures_delta.clear();
            if let Some(viewport) = out.viewport_output.get(&egui::ViewportId::ROOT) {
                commands.extend(viewport.commands.iter().cloned());
            }
        }
        commands
    }

    #[test]
    fn title_press_moves_the_window() {
        let commands = commands_after(egui::PointerButton::Primary, Pos2::new(700.0, 15.0));
        assert!(
            commands.contains(&ViewportCommand::StartDrag),
            "{commands:?}"
        );
        let commands = commands_after(egui::PointerButton::Primary, Pos2::new(700.0, 981.0));
        assert!(commands.contains(&ViewportCommand::BeginResize(ResizeDirection::South)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn handed_over_socket_is_left_for_the_window() {
        // Nothing else in these tests reads WAYLAND_SOCKET.
        std::env::set_var("WAYLAND_SOCKET", "999");
        assert_eq!(wayland_globals(), None);
        assert_eq!(
            std::env::var("WAYLAND_SOCKET").as_deref(),
            Ok("999"),
            "the probe must not take the window's connection"
        );
        std::env::remove_var("WAYLAND_SOCKET");
    }

    #[test]
    fn press_on_a_dialog_over_the_title_is_the_dialogs() {
        let commands =
            commands_after_with(egui::PointerButton::Primary, Pos2::new(700.0, 15.0), true);
        assert!(
            !commands.contains(&ViewportCommand::StartDrag),
            "{commands:?}"
        );
    }

    // difference: common/right-click-drawn-title-bar-opens
    #[test]
    fn right_click_on_title_does_nothing() {
        let commands = commands_after(egui::PointerButton::Secondary, Pos2::new(700.0, 15.0));
        assert!(!commands.iter().any(|c| matches!(
            c,
            ViewportCommand::StartDrag | ViewportCommand::BeginResize(_) | ViewportCommand::Close
        )));
    }

    #[test]
    fn area_scale_averages() {
        let px = [
            0u8, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255,
        ];
        assert_eq!(area_scale(&px, 2, 2, 1), vec![127, 127, 127, 255]);
    }

    #[test]
    fn decorations_off_as_qt_reads_the_variable() {
        assert!(decoration_disabled(Some("1")));
        assert!(decoration_disabled(Some("2")));
        assert!(!decoration_disabled(Some("0")));
        assert!(!decoration_disabled(Some("yes")));
        assert!(!decoration_disabled(None));
    }

    #[test]
    fn area_scale_adds_no_black_from_transparent_pixels() {
        // A white pixel beside a transparent (0,0,0,0) one stays white, half
        // covered.
        let px = [255u8, 255, 255, 255, 0, 0, 0, 0];
        assert_eq!(area_scale(&px, 2, 1, 1), vec![255, 255, 255, 127]);
    }
}
