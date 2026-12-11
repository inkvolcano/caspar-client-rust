//! The main window's size and title rules (`MainWindow`).

use caspar_screens::Screens;
use eframe::egui::{Context, Pos2, Rect, Vec2, ViewportCommand, ViewportId};
use std::time::{Duration, Instant};

/// MainWindow.ui's geometry: the window opens at 1460x950.
pub const DEFAULT_SIZE: Vec2 = Vec2::new(1460.0, 950.0);

/// `Rundown::DEFAULT_NAME` (Global.h): the unsaved rundown's name.
pub const DEFAULT_RUNDOWN_NAME: &str = "New Rundown";

/// `QFileInfo::baseName()`: the file name up to its first dot. Qt splits on
/// `/` everywhere and also on `\` on Windows.
fn base_name(path: &str) -> &str {
    let separators: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };
    let name = path.rsplit(separators).next().unwrap_or(path);
    name.split('.').next().unwrap_or(name)
}

/// `MainWindow::activeRundownChanged`: `"<title> - <path>"`, or the bare title
/// while the active rundown is the default one.
pub fn title_with_rundown(application_title: &str, rundown_path: &str) -> String {
    if base_name(rundown_path) == DEFAULT_RUNDOWN_NAME {
        application_title.to_string()
    } else {
        format!("{application_title} - {rundown_path}")
    }
}

/// What `MainWindow::constrainToScreen` does to a window of `inner` size on a
/// screen whose usable area is `available`: the maximum size becomes the
/// screen's, and a window larger than the screen shrinks to fit. Returns the
/// new size when it has to change.
pub fn constrained_size(inner: Vec2, available: Vec2) -> Option<Vec2> {
    let fitted = inner.min(available);
    (fitted != inner).then_some(fitted)
}

/// Where the screens come from: the OS, or a fixed list in tests.
pub type ScreenSource = Box<dyn FnMut() -> Option<Screens>>;

/// Where the mouse pointer is (desktop units): the OS, or a fixed point in
/// tests.
pub type CursorSource = Box<dyn FnMut() -> Option<caspar_screens::Point>>;

/// Keeps a window on its screen, as `constrainToScreen` does after the
/// window opens and after every layout rebuild ([`ScreenClamp::request`]):
/// the maximum size becomes the work area of the screen the window is on
/// (the part the task bar, dock or menu bar leave free), a larger window
/// shrinks to it, and a window above or left of it moves to its edge.
///
/// Also, unlike the original (DIFFERENCES.md):
/// - it runs again when the window lands on another screen or the scale
///   changes, since the maximum belongs to the screen;
/// - a window that no screen shows any more comes back to the primary one,
///   and goes back to where it was when that screen returns (item 248);
/// - a window it shrank for a smaller screen grows back to the size it had
///   once the screen has room again (a resolution or scale change, a
///   Remote Desktop session ending), unless someone resized it meanwhile;
/// - while the OS reports no screens at all (a locked or disconnected
///   session) and while the window is minimized, nothing is changed;
/// - other windows of the client (the Live window) are brought back too.
///
/// The screens are asked of the OS ([`caspar_screens::query`]) at start and
/// when egui reports another monitor size or scale. Where the OS does not
/// say where screens are (Wayland), the cap is the monitor size egui reports
/// and nothing is moved.
pub struct ScreenClamp {
    source: ScreenSource,
    screens: Option<Screens>,
    /// The OS had screens and now reports none: keep the last ones, change
    /// nothing until they are back.
    lost: bool,
    /// The monitor size and scale the screens were read for.
    read_for: Option<(Vec2, f32)>,
    /// When the screens were last read.
    read_at: Option<Instant>,
    /// How often they are read again (a monitor of the same size can come
    /// and go without egui noticing).
    reread_every: Duration,
    /// The screen the window was on last frame.
    screen: Option<String>,
    applied_max: Option<Vec2>,
    /// The room the inside has once the title bar and borders are counted
    /// in the work area (points), once known.
    framed_room: Option<Vec2>,
    pending: bool,
    /// The work area height in points, once known.
    available_height: Option<f32>,
    /// The window was shrunk to fit a smaller screen.
    shrunk: Option<Shrunk>,
    /// The window was brought back from a screen that went away.
    stranded: Option<Stranded>,
    /// The window's frame has been fitted inside its screen's work area
    /// since it opened or since the screens last changed.
    placed: bool,
    /// The first placement (where Qt puts a new window) is done.
    opened: bool,
    /// Whether the first placement moves the window at all: Qt's Windows
    /// and macOS plugins place a new window, on X11 the window manager does.
    places: bool,
    /// The mouse pointer, which picks the screen a new window opens on.
    cursor: CursorSource,
    /// Fullscreen was asked for (`-f`, Settings > Start in fullscreen): on
    /// its first frame the window is put where Qt creates the C++ one, then
    /// made fullscreen there.
    fullscreen_asked: bool,
    /// The other windows sent back to a screen on the last frame.
    rescued: Vec<(ViewportId, Pos2)>,
    /// egui's zoom (`QT_SCALE_FACTOR`, which Qt multiplies into every
    /// screen's scale): egui's points are this much bigger than the
    /// screen's own logical pixels.
    zoom: f32,
}

/// A size the clamp set because the screen was too small.
#[derive(Clone, Copy, Debug)]
struct Shrunk {
    /// The size the window had before (points).
    wanted: Vec2,
    /// The size it was given.
    set: Vec2,
    /// Whether the window has reported that size yet: until then a
    /// different size is the old one still, not someone resizing it.
    seen: bool,
}

/// A window moved off a screen that went away.
#[derive(Clone, Debug)]
struct Stranded {
    /// That screen's name.
    screen: String,
    /// Where the frame was on it (desktop units).
    from: caspar_screens::Point,
    /// Where it was put (desktop units).
    to: caspar_screens::Point,
    seen: bool,
}

impl Default for ScreenClamp {
    fn default() -> Self {
        let mut clamp = Self::with_source(Box::new(caspar_screens::query));
        clamp.cursor = Box::new(caspar_screens::cursor);
        // On X11 Qt asks only for a size and the window manager places the
        // window, as it does winit's.
        clamp.places = cfg!(any(windows, target_os = "macos"));
        clamp
    }
}

/// How often [`ScreenClamp::apply`] runs while the window is hidden.
const HIDDEN_TICK: Duration = Duration::from_secs(1);

/// How often the screens are read again when nothing else says they changed.
const REREAD_EVERY: Duration = Duration::from_secs(3);

/// Window sizes and positions within this many points (or desktop units)
/// count as the same: the OS rounds them to whole pixels.
const SLACK: f32 = 1.5;

/// Where Windows reports a minimized window to be.
const MINIMIZED_AT: i32 = -32000;

fn near(a: Vec2, b: Vec2) -> bool {
    (a.x - b.x).abs() <= SLACK && (a.y - b.y).abs() <= SLACK
}

fn near_point(a: caspar_screens::Point, b: caspar_screens::Point) -> bool {
    (a.x - b.x).abs() as f32 <= SLACK && (a.y - b.y).abs() as f32 <= SLACK
}

impl ScreenClamp {
    /// A clamp reading screens from `source` instead of the OS.
    pub fn with_source(source: ScreenSource) -> Self {
        Self {
            source,
            screens: None,
            lost: false,
            read_for: None,
            read_at: None,
            reread_every: REREAD_EVERY,
            screen: None,
            applied_max: None,
            framed_room: None,
            pending: true,
            available_height: None,
            shrunk: None,
            stranded: None,
            placed: false,
            opened: false,
            places: true,
            cursor: Box::new(|| None),
            fullscreen_asked: false,
            rescued: Vec::new(),
            zoom: 1.0,
        }
    }

    /// Makes the window fullscreen on its first frame (`-f`, Settings >
    /// Start in fullscreen). The C++ window is created at Qt's spot
    /// (`splashScreen.finish`) and `showFullScreen` then fills that screen
    /// and comes back there; so the clamp first moves the window to the
    /// same spot, then asks for fullscreen, which fills the window's screen
    /// and remembers the spot for when it leaves fullscreen.
    pub fn start_fullscreen(&mut self) {
        self.fullscreen_asked = true;
    }

    /// egui's zoom factor (`QT_SCALE_FACTOR`), for
    /// [`ScreenClamp::available_height`] before the first frame; each
    /// frame reads it from the context after that.
    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom;
    }

    /// Where the pointer is, for tests.
    #[cfg(test)]
    fn with_cursor(mut self, at: Option<caspar_screens::Point>) -> Self {
        self.cursor = Box::new(move || at);
        self
    }

    /// The biggest inside the window can have with its title bar and
    /// borders still inside the work area (points), once known. A minimum
    /// size above it puts the frame off the screen.
    pub fn max_inner(&self) -> Option<Vec2> {
        self.framed_room
    }

    /// Constrain again on the next frame (`rebuildLayout` ends with
    /// `constrainToScreen`).
    pub fn request(&mut self) {
        self.pending = true;
    }

    /// `availableScreenHeight`: the work area height of the window's screen
    /// in points, for fitting panel heights. Before the first frame, the
    /// primary screen's (where a new window opens), or `None`.
    pub fn available_height(&mut self) -> Option<f32> {
        if self.available_height.is_none() && self.screens.is_none() {
            self.screens = (self.source)();
            if let Some(primary) = self.screens.as_ref().and_then(|s| {
                let p = s.primary()?;
                let per_point = match s.units {
                    caspar_screens::Units::Physical => p.scale.unwrap_or(1.0) as f32,
                    caspar_screens::Units::Logical => 1.0,
                } * self.zoom;
                Some(p.available.height as f32 / per_point)
            }) {
                return Some(primary);
            }
        }
        self.available_height
    }

    /// `QHighDpiScaling::isActive()`: whether any screen's scale factor is
    /// not 1, from the screens last read. `None` before the first read and
    /// where the OS does not say (Wayland); then the window's own scale is
    /// the best guess.
    pub fn high_dpi_scaling(&self) -> Option<bool> {
        let screens = self.screens.as_ref()?;
        let scales: Vec<f64> = screens.screens.iter().filter_map(|s| s.scale).collect();
        if scales.is_empty() {
            return None;
        }
        Some(scales.iter().any(|s| (s - 1.0).abs() > 1e-9))
    }

    fn read_screens(&mut self) {
        let read = (self.source)();
        self.read_at = Some(Instant::now());
        match read {
            // A locked or disconnected session can report no screens for a
            // while; Wayland never reports any (`screens` stays `None`).
            None if self.screens.is_some() => self.lost = true,
            read => {
                if std::mem::take(&mut self.lost) {
                    self.pending = true;
                }
                if self.screens.is_some() && read != self.screens {
                    // A display change (a screen came or went, a resolution
                    // or scale changed): fit the frame inside again. Not when
                    // the window only moved to another screen or the session
                    // was unlocked with the same screens.
                    self.placed = false;
                }
                self.screens = read;
            }
        }
    }

    /// Call once per frame, from `App::logic` so that it also runs while
    /// the window is hidden or off every screen.
    pub fn apply(&mut self, ctx: &Context) {
        // Read outside `ctx.input`: the context is locked inside it.
        let zoom = ctx.zoom_factor();
        self.zoom = zoom;
        let (monitor, inner, outer, ppp, fullscreen, maximized, occluded, minimized) =
            ctx.input(|i| {
                let v = i.viewport();
                (
                    v.monitor_size.filter(|m| m.x > 0.0 && m.y > 0.0),
                    v.inner_rect,
                    v.outer_rect,
                    // With the zoom: QT_SCALE_FACTOR changes the scale too.
                    v.native_pixels_per_point.unwrap_or(1.0) * zoom,
                    v.fullscreen.unwrap_or(false),
                    v.maximized.unwrap_or(false),
                    v.occluded.unwrap_or(false),
                    v.minimized.unwrap_or(false),
                )
            });
        if occluded || minimized {
            // eframe stops painting a window nothing shows, so this runs
            // from `App::logic` only when asked: keep asking, so that a
            // window stranded on an unplugged monitor still comes back.
            ctx.request_repaint_after(HIDDEN_TICK);
        }
        if minimized {
            // Its frame is not where it will come back to (Windows reports
            // -32000), and the OS restores it on a screen of its choosing.
            // The Live window may still be on a screen that went away.
            if self.screens.is_some()
                && self
                    .read_at
                    .is_none_or(|t| t.elapsed() >= self.reread_every)
            {
                self.read_screens();
            }
            if !self.lost {
                self.bring_back_other_windows(ctx);
            }
            return;
        }
        let Some(monitor) = monitor else {
            if std::mem::take(&mut self.fullscreen_asked) {
                // Nothing known about screens yet: fullscreen where it is.
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
            }
            return;
        };
        if self.read_for != Some((monitor, ppp)) {
            if self.read_for.is_some() {
                // Another monitor, or the scale changed: the maximum belongs
                // to the screen, so work it out again.
                self.pending = true;
            }
            self.read_for = Some((monitor, ppp));
            self.read_screens();
        } else if self
            .read_at
            .is_none_or(|t| t.elapsed() >= self.reread_every)
        {
            self.read_screens();
        }
        if self.lost {
            // No screens (session locked or disconnected): what egui reports
            // now says nothing about where the window will be shown next.
            ctx.request_repaint_after(HIDDEN_TICK);
            return;
        }
        self.bring_back_other_windows(ctx);

        let zoom = self.zoom;
        let mut per_point = self
            .screens
            .as_ref()
            .map_or(zoom, |s| units_per_point(s, ppp / zoom, zoom));
        let mut frame = outer.map(|r| to_desktop(r, per_point));
        if frame.is_some_and(|f| f.x <= MINIMIZED_AT && f.y <= MINIMIZED_AT) {
            return;
        }
        if let Some(frame) = frame {
            if self.return_to_screen(ctx, frame, per_point) {
                return;
            }
        }
        let off_screen = |frame: Option<_>, screens: Option<&Screens>| {
            frame
                .zip(screens)
                .and_then(|(frame, screens)| caspar_screens::bring_back(frame, screens))
        };
        let mut rescue = off_screen(frame, self.screens.as_ref());
        if rescue.is_some() {
            // The list may be up to REREAD_EVERY old, and a move onto a
            // monitor of the same size and scale does not make it read
            // again: after a display sleep the OS puts the window back on a
            // monitor that has just woken up, which a stale list does not
            // show. Ask again and bring the window back only if the fresh
            // list still shows it nowhere (as for the other windows).
            self.read_screens();
            if self.lost {
                ctx.request_repaint_after(HIDDEN_TICK);
                return;
            }
            per_point = self
                .screens
                .as_ref()
                .map_or(zoom, |s| units_per_point(s, ppp / zoom, zoom));
            frame = outer.map(|r| to_desktop(r, per_point));
            rescue = off_screen(frame, self.screens.as_ref());
        }
        // Off every screen (its monitor went away): bring the window back.
        if let Some(to) = rescue {
            if self.stranded.is_none() {
                self.stranded = self
                    .screen
                    .clone()
                    .zip(frame)
                    .map(|(screen, frame)| Stranded {
                        screen,
                        from: frame.top_left(),
                        to,
                        seen: false,
                    });
            }
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                Pos2::new(to.x as f32, to.y as f32) / per_point,
            ));
            self.pending = true;
            return;
        }

        let screen = match (frame, self.screens.as_ref()) {
            (Some(frame), Some(screens)) => screens.screen_of(frame),
            (None, Some(screens)) => screens.primary(),
            _ => None,
        };
        let name = screen.map(|s| s.name.clone());
        if name != self.screen {
            if self.screen.is_some() {
                self.pending = true;
            }
            self.screen = name;
        }
        let available = screen.map(|s| s.available);
        let points = |a: caspar_screens::Rect| {
            Rect::from_min_size(
                Pos2::new(a.x as f32, a.y as f32) / per_point,
                Vec2::new(a.width as f32, a.height as f32) / per_point,
            )
        };
        // Every screen, so a dialog opened from a dialog on another screen
        // is kept on that one (QDialog::adjustPosition: the parent's screen).
        if let Some(screens) = self.screens.as_ref() {
            caspar_common::os_window::set_screens(
                ctx,
                screens
                    .screens
                    .iter()
                    .map(|s| (points(s.geometry), points(s.available)))
                    .collect(),
            );
        }
        // Dialogs are kept inside this work area when they open
        // (QDialog::adjustPosition).
        caspar_common::os_window::set_desk(
            ctx,
            available.map(|a| {
                Rect::from_min_size(
                    Pos2::new(a.x as f32, a.y as f32) / per_point,
                    Vec2::new(a.width as f32, a.height as f32) / per_point,
                )
            }),
        );
        let available_size = available.map_or(monitor, |a| {
            Vec2::new(a.width as f32, a.height as f32) / per_point
        });
        self.available_height = Some(available_size.y);
        if std::mem::take(&mut self.fullscreen_asked) && !fullscreen {
            if !self.opened {
                let cursor = if self.places { (self.cursor)() } else { None };
                let wanted = inner.map_or(Vec2::ZERO, |r| r.size());
                let to = inner
                    .filter(|_| self.places)
                    .zip(self.screens.as_ref())
                    .zip(frame)
                    .and_then(|((i, screens), frame)| {
                        first_position(screens, cursor, i, outer?, wanted, zoom, frame.size())
                    })
                    .filter(|&to| Some(to) != frame.map(|f| f.top_left()));
                if let Some(to) = to {
                    self.moved_to(to);
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                        Pos2::new(to.x as f32, to.y as f32) / per_point,
                    ));
                }
            }
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
            self.opened = true;
            self.placed = true;
            return;
        }
        if fullscreen {
            self.placed = true;
            self.opened = true;
            return;
        }
        if self.applied_max != Some(available_size) {
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(available_size));
            self.applied_max = Some(available_size);
        }
        if maximized {
            self.pending = false;
            self.placed = true;
            self.opened = true;
            return;
        }
        // The title bar and borders: the work area has to hold them too, or
        // at 250% the frame runs ~90 px over the task bar.
        let decorations = inner
            .zip(outer)
            .map_or(Vec2::ZERO, |(i, o)| (o.size() - i.size()).max(Vec2::ZERO));
        let inner_size = inner.map_or(Vec2::ZERO, |r| r.size());
        // The frame rule applies when the window is placed (just opened, or
        // the screens changed). Otherwise only the inside is capped, as
        // `constrainToScreen` does: on Windows the frame winit reports
        // includes the invisible resize borders, so a window snapped to half
        // the screen would otherwise lose ~7 px every frame.
        let framed_room = (available_size - decorations).max(Vec2::ZERO);
        self.framed_room = Some(framed_room);
        let shrink_room = if self.placed {
            available_size
        } else {
            framed_room
        };
        let resized =
            inner.is_some_and(|inner| self.fit_size(ctx, inner.size(), shrink_room, framed_room));
        if !self.placed && !resized {
            if let (Some(frame), Some(available)) = (frame, available) {
                self.placed = true;
                let to = if std::mem::replace(&mut self.opened, true) {
                    // The screens changed: back inside the work area.
                    caspar_screens::fit_inside(frame, available)
                } else {
                    // Just opened: where Qt puts the C++ window, judged by
                    // the size it asked for before any shrinking.
                    let wanted = self.shrunk.map_or(inner_size, |s| s.wanted);
                    let cursor = if self.places { (self.cursor)() } else { None };
                    inner
                        .filter(|_| self.places)
                        .zip(self.screens.as_ref())
                        .and_then(|(i, screens)| {
                            first_position(screens, cursor, i, outer?, wanted, zoom, frame.size())
                        })
                        .filter(|&to| to != frame.top_left())
                };
                if let Some(to) = to {
                    self.moved_to(to);
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                        Pos2::new(to.x as f32, to.y as f32) / per_point,
                    ));
                    self.pending = false;
                    return;
                }
            }
        }
        if !std::mem::take(&mut self.pending) {
            return;
        }
        if let (Some(frame), Some(available)) = (frame, available) {
            let c = caspar_screens::constrain_to_screen(frame.top_left(), frame.size(), available);
            if let Some(to) = c.position {
                self.moved_to(to);
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                    Pos2::new(to.x as f32, to.y as f32) / per_point,
                ));
            }
        }
    }

    /// Shrinks a window larger than `available` (the room its inside has),
    /// and grows a window it shrank back towards its old size when there is
    /// `grow_room` again (the room with its frame counted). Returns whether
    /// it asked for another size.
    fn fit_size(&mut self, ctx: &Context, inner: Vec2, available: Vec2, grow_room: Vec2) -> bool {
        if let Some(shrunk) = &mut self.shrunk {
            if near(inner, shrunk.set) {
                shrunk.seen = true;
            } else if shrunk.seen {
                // Resized by someone else since: that size is the one to keep.
                self.shrunk = None;
            }
        }
        if let Some(size) = constrained_size(inner, available) {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            let wanted = self.shrunk.map_or(inner, |s| s.wanted);
            self.shrunk = Some(Shrunk {
                wanted,
                set: size,
                seen: false,
            });
            return true;
        }
        let Some(shrunk) = self.shrunk.filter(|s| s.seen) else {
            return false;
        };
        let target = shrunk.wanted.min(grow_room);
        if target.x > shrunk.set.x + SLACK || target.y > shrunk.set.y + SLACK {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(target));
            self.shrunk = (!near(target, shrunk.wanted)).then_some(Shrunk {
                wanted: shrunk.wanted,
                set: target,
                seen: false,
            });
            return true;
        }
        false
    }

    /// The clamp itself is moving the window to `to`: a window brought back
    /// from a screen that went away still counts as not moved by anyone.
    fn moved_to(&mut self, to: caspar_screens::Point) {
        if let Some(stranded) = &mut self.stranded {
            stranded.to = to;
            stranded.seen = false;
        }
    }

    /// Puts a window brought back from a screen that went away back where
    /// it was, once that screen is there again and nobody moved the window
    /// in between. Returns whether it sent the window there.
    fn return_to_screen(
        &mut self,
        ctx: &Context,
        frame: caspar_screens::Rect,
        per_point: f32,
    ) -> bool {
        let Some(stranded) = &mut self.stranded else {
            return false;
        };
        if near_point(frame.top_left(), stranded.to) {
            stranded.seen = true;
        } else if stranded.seen {
            self.stranded = None;
            return false;
        }
        if !stranded.seen {
            return false;
        }
        let back =
            caspar_screens::Rect::new(stranded.from.x, stranded.from.y, frame.width, frame.height);
        let returned = self.screens.as_ref().is_some_and(|screens| {
            screens
                .screens
                .iter()
                .any(|s| s.name == stranded.screen && s.geometry.overlap(&back) > 0)
        });
        if !returned {
            return false;
        }
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
            Pos2::new(stranded.from.x as f32, stranded.from.y as f32) / per_point,
        ));
        self.stranded = None;
        self.pending = true;
        true
    }

    /// The client's other windows (egui viewports, such as the Live
    /// window): any that no screen shows comes back to the primary screen,
    /// as Qt and the OS do for the original's dialogs.
    fn bring_back_other_windows(&mut self, ctx: &Context) {
        self.rescued.clear();
        let zoom = self.zoom;
        let Some(screens) = &self.screens else {
            return;
        };
        if ctx
            .input(|i| stranded_viewports(&i.raw.viewports, screens, zoom))
            .is_empty()
        {
            return;
        }
        // The list may be up to REREAD_EVERY old: a monitor plugged back in
        // since (and the window the OS put back on it) is not in it. Ask
        // again and move only what the fresh list does not show.
        self.read_screens();
        if self.lost {
            return;
        }
        let Some(screens) = &self.screens else {
            return;
        };
        let stranded = ctx.input(|i| stranded_viewports(&i.raw.viewports, screens, zoom));
        for &(id, to) in &stranded {
            ctx.send_viewport_cmd_to(id, ViewportCommand::OuterPosition(to));
        }
        self.rescued = stranded;
    }
}

/// Where the frame of a window that has just opened goes, in desktop units:
/// its inside where Qt puts it ([`caspar_screens::opening`], for the size it
/// asked for, `wanted` points), and the frame out by its borders as they are
/// on that screen (`QWindowCreationContext` takes the target screen's frame
/// margins). An inside at 0,0 puts the frame there instead: Qt takes 0,0 for
/// "default" and gives it to the frame on Windows, and macOS moves a window
/// under its menu bar. Then `constrainToScreen`, which the C++ runs right
/// after (`QTimer::singleShot(0)`): a frame above or left of that screen's
/// work area (a task bar at the top, a spot off a scaled screen) moves to
/// its edge. `frame` is the frame's size (desktop units).
fn first_position(
    screens: &Screens,
    cursor: Option<caspar_screens::Point>,
    inner: Rect,
    outer: Rect,
    wanted: Vec2,
    zoom: f32,
    frame: caspar_screens::Size,
) -> Option<caspar_screens::Point> {
    let size = caspar_screens::Size::new(wanted.x.round() as i32, wanted.y.round() as i32);
    let opening = caspar_screens::opening(size, screens, cursor)?;
    let screen = caspar_screens::opening_screen(screens, cursor)?;
    let at = if opening.inside == caspar_screens::Point::new(0, 0) {
        opening.inside
    } else {
        let scale = match screens.units {
            caspar_screens::Units::Physical => screen.scale.unwrap_or(1.0) as f32,
            caspar_screens::Units::Logical => 1.0,
        } * zoom;
        let borders = (inner.min - outer.min) * scale;
        caspar_screens::Point::new(
            opening.inside.x - borders.x.round() as i32,
            opening.inside.y - borders.y.round() as i32,
        )
    };
    Some(
        caspar_screens::constrain_to_screen(at, frame, screen.available)
            .position
            .unwrap_or(at),
    )
}

/// The viewports other than the main window that no screen shows, with
/// where each goes (points).
fn stranded_viewports(
    viewports: &eframe::egui::ViewportIdMap<eframe::egui::ViewportInfo>,
    screens: &Screens,
    zoom: f32,
) -> Vec<(ViewportId, Pos2)> {
    viewports
        .iter()
        .filter(|(id, _)| **id != ViewportId::ROOT)
        .filter(|(_, v)| !v.minimized.unwrap_or(false))
        .filter_map(|(id, v)| {
            let per_point = units_per_point(screens, v.native_pixels_per_point?, zoom);
            let frame = to_desktop(v.outer_rect?, per_point);
            if frame.x <= MINIMIZED_AT && frame.y <= MINIMIZED_AT {
                return None;
            }
            let to = caspar_screens::bring_back(frame, screens)?;
            Some((*id, Pos2::new(to.x as f32, to.y as f32) / per_point))
        })
        .collect()
}

/// Desktop units per egui point: the screen's scale where the OS counts
/// physical pixels, times egui's zoom (`QT_SCALE_FACTOR`, which Qt
/// multiplies into every screen's scale) either way.
fn units_per_point(screens: &Screens, native_pixels_per_point: f32, zoom: f32) -> f32 {
    screens.units_per_point(native_pixels_per_point) * zoom
}

/// egui's points to the desktop's units, rounded as Qt rounds geometry.
fn to_desktop(r: Rect, per_point: f32) -> caspar_screens::Rect {
    let min = r.min * per_point;
    let size = r.size() * per_point;
    caspar_screens::Rect::new(
        min.x.round() as i32,
        min.y.round() as i32,
        size.x.round() as i32,
        size.y.round() as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rundown_shows_the_bare_title() {
        assert_eq!(
            title_with_rundown("CasparCG Client", "New Rundown"),
            "CasparCG Client"
        );
        // baseName stops at the first dot, so a saved "New Rundown.xml" too.
        assert_eq!(
            title_with_rundown("CasparCG Client", "/shows/New Rundown.xml"),
            "CasparCG Client"
        );
    }

    #[test]
    fn a_saved_rundown_shows_its_path() {
        assert_eq!(
            title_with_rundown("CasparCG Client", "/shows/news.xml"),
            "CasparCG Client - /shows/news.xml"
        );
        // "New Rundown 2" is not the default name.
        assert_eq!(
            title_with_rundown("T", "/shows/New Rundown 2.xml"),
            "T - /shows/New Rundown 2.xml"
        );
    }

    #[test]
    fn a_window_larger_than_the_screen_shrinks() {
        let screen = Vec2::new(1366.0, 768.0);
        assert_eq!(
            constrained_size(DEFAULT_SIZE, screen),
            Some(Vec2::new(1366.0, 768.0))
        );
        assert_eq!(
            constrained_size(Vec2::new(1000.0, 900.0), screen),
            Some(Vec2::new(1000.0, 768.0))
        );
        assert_eq!(constrained_size(Vec2::new(800.0, 600.0), screen), None);
    }

    use caspar_screens::{Rect as SRect, Screen, Units};
    use eframe::egui::RawInput;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// One frame of a window whose frame is at `outer` (points) and whose
    /// inside is `inner` big, at `ppp`; returns the commands sent.
    fn frame(
        clamp: &mut ScreenClamp,
        outer: Rect,
        inner: Vec2,
        monitor: Vec2,
        ppp: f32,
    ) -> Vec<ViewportCommand> {
        zoomed_frame(clamp, outer, inner, monitor, ppp, 1.0)
    }

    /// [`frame`] with egui's zoom at `zoom` (`QT_SCALE_FACTOR`): `ppp` is
    /// the screen's own scale, and every rect is in zoomed points.
    fn zoomed_frame(
        clamp: &mut ScreenClamp,
        outer: Rect,
        inner: Vec2,
        monitor: Vec2,
        ppp: f32,
        zoom: f32,
    ) -> Vec<ViewportCommand> {
        let ctx = Context::default();
        ctx.set_zoom_factor(zoom);
        let mut input = RawInput::default();
        let info = input.viewports.entry(ViewportId::ROOT).or_default();
        info.native_pixels_per_point = Some(ppp);
        info.monitor_size = Some(monitor);
        info.outer_rect = Some(outer);
        info.inner_rect = Some(Rect::from_min_size(outer.min + Vec2::new(0.0, 30.0), inner));
        let mut out = ctx.run_ui(input, |ui| clamp.apply(ui.ctx()));
        out.textures_delta.clear();
        out.viewport_output
            .get(&ViewportId::ROOT)
            .map(|v| v.commands.clone())
            .unwrap_or_default()
    }

    /// A 1920x1080 laptop at `laptop_scale` with a 48 px task bar, and a
    /// 2560x1440 monitor at 100% to its right; physical pixels, as Windows.
    fn desk(laptop_scale: f64, with_monitor: bool) -> Screens {
        let mut laptop = Screen::whole("laptop", SRect::new(0, 0, 1920, 1080), laptop_scale, true);
        laptop.available = SRect::new(0, 0, 1920, 1032);
        let mut screens = vec![laptop];
        if with_monitor {
            screens.push(Screen::whole(
                "monitor",
                SRect::new(1920, 0, 2560, 1440),
                1.0,
                false,
            ));
        }
        Screens {
            screens,
            units: Units::Physical,
        }
    }

    /// A clamp for a window that has been open a while: its first placement
    /// is done.
    fn clamp_on(screens: Rc<RefCell<Screens>>) -> ScreenClamp {
        let mut clamp = opening(screens);
        clamp.opened = true;
        clamp.placed = true;
        clamp
    }

    /// A clamp for a window that is just opening.
    fn opening(screens: Rc<RefCell<Screens>>) -> ScreenClamp {
        ScreenClamp::with_source(Box::new(move || Some(screens.borrow().clone())))
    }

    #[test]
    fn qt_scale_factor_makes_the_screens_smaller_in_points() {
        // QT_SCALE_FACTOR=2.5 (egui's zoom) on a 100 % laptop, as the
        // Windows side-by-side pictures run: Qt multiplies it into the
        // screen's scale, so the cap is the work area over 2.5, and so is
        // the height the panels are fitted to.
        for (scale, zoom) in [(1.0f32, 2.5f32), (1.5, 2.0)] {
            let screens = Rc::new(RefCell::new(desk(scale as f64, false)));
            let per_point = scale * zoom;
            let mut fresh = opening(screens.clone());
            fresh.set_zoom(zoom);
            assert_eq!(
                fresh.available_height(),
                Some(1032.0 / per_point),
                "before the first frame, {scale} x {zoom}"
            );
            let mut clamp = clamp_on(screens);
            let monitor = Vec2::new(1920.0, 1080.0) / per_point;
            let outer =
                Rect::from_min_size(Pos2::new(20.0, 20.0) / per_point, Vec2::new(300.0, 200.0));
            let commands = zoomed_frame(
                &mut clamp,
                outer,
                Vec2::new(300.0, 170.0),
                monitor,
                scale,
                zoom,
            );
            let work = Vec2::new(1920.0, 1032.0) / per_point;
            assert!(
                commands.contains(&ViewportCommand::MaxInnerSize(work)),
                "{scale} x {zoom}: {commands:?}"
            );
            assert_eq!(clamp.available_height(), Some(1032.0 / per_point));
        }
    }

    #[test]
    fn qt_scale_factor_counts_where_the_os_gives_logical_pixels() {
        // macOS gives screens in logical pixels: the zoom still divides.
        let mut logical = desk(2.0, false);
        logical.units = Units::Logical;
        logical.screens[0].geometry = SRect::new(0, 0, 1440, 900);
        logical.screens[0].available = SRect::new(0, 25, 1440, 875);
        let mut clamp = clamp_on(Rc::new(RefCell::new(logical)));
        let zoom = 2.0;
        let monitor = Vec2::new(1440.0, 900.0) / zoom;
        let outer = Rect::from_min_size(Pos2::new(10.0, 30.0), Vec2::new(300.0, 200.0));
        let commands = zoomed_frame(
            &mut clamp,
            outer,
            Vec2::new(300.0, 170.0),
            monitor,
            2.0,
            zoom,
        );
        let work = Vec2::new(1440.0, 875.0) / zoom;
        assert!(
            commands.contains(&ViewportCommand::MaxInnerSize(work)),
            "{commands:?}"
        );
    }

    #[test]
    fn the_cap_is_the_work_area_at_100_150_and_200_percent() {
        for scale in [1.0f32, 1.5, 2.0] {
            let mut clamp = clamp_on(Rc::new(RefCell::new(desk(scale as f64, false))));
            let monitor = Vec2::new(1920.0, 1080.0) / scale;
            let outer = Rect::from_min_size(Pos2::new(20.0, 20.0) / scale, DEFAULT_SIZE);
            let commands = frame(&mut clamp, outer, DEFAULT_SIZE, monitor, scale);
            let work = Vec2::new(1920.0, 1032.0) / scale;
            assert!(
                commands.contains(&ViewportCommand::MaxInnerSize(work)),
                "{scale}: {commands:?}"
            );
            match constrained_size(DEFAULT_SIZE, work) {
                Some(fitted) => assert!(commands.contains(&ViewportCommand::InnerSize(fitted))),
                None => assert!(!commands
                    .iter()
                    .any(|c| matches!(c, ViewportCommand::InnerSize(_)))),
            }
            assert_eq!(clamp.available_height(), Some(1032.0 / scale));
        }
    }

    #[test]
    fn a_window_above_the_work_area_moves_down_once() {
        let mut clamp = clamp_on(Rc::new(RefCell::new(Screens {
            screens: vec![{
                let mut s = Screen::whole("mac", SRect::new(0, 0, 1512, 982), 2.0, true);
                s.available = SRect::new(0, 33, 1512, 949); // menu bar
                s
            }],
            units: Units::Logical,
        })));
        let outer = Rect::from_min_size(Pos2::new(100.0, 0.0), Vec2::new(800.0, 600.0));
        let monitor = Vec2::new(1512.0, 982.0);
        let commands = frame(&mut clamp, outer, Vec2::new(800.0, 570.0), monitor, 2.0);
        assert!(commands.contains(&ViewportCommand::OuterPosition(Pos2::new(100.0, 33.0))));
        // Not every frame: the user may drag it there afterwards.
        let commands = frame(&mut clamp, outer, Vec2::new(800.0, 570.0), monitor, 2.0);
        assert!(!commands
            .iter()
            .any(|c| matches!(c, ViewportCommand::OuterPosition(_))));
        // A layout rebuild constrains again.
        clamp.request();
        let commands = frame(&mut clamp, outer, Vec2::new(800.0, 570.0), monitor, 2.0);
        assert!(commands.contains(&ViewportCommand::OuterPosition(Pos2::new(100.0, 33.0))));
    }

    // difference: ui/window-constrained-again-when-changes-screen
    #[test]
    fn moving_to_a_screen_at_another_scale_takes_that_screens_cap() {
        let screens = Rc::new(RefCell::new(desk(2.0, true)));
        let mut clamp = clamp_on(screens.clone());
        // On the laptop at 200%: 1920x1032 physical is 960x516 points.
        let size = Vec2::new(900.0, 500.0);
        let on_laptop = Rect::from_min_size(Pos2::new(10.0, 10.0), size);
        let commands = frame(&mut clamp, on_laptop, size, Vec2::new(960.0, 540.0), 2.0);
        assert!(commands.contains(&ViewportCommand::MaxInnerSize(Vec2::new(960.0, 516.0))));
        // Dragged onto the monitor; winit now reports 100%, physical = points.
        let on_monitor = Rect::from_min_size(Pos2::new(2000.0, 10.0), size);
        let commands = frame(&mut clamp, on_monitor, size, Vec2::new(2560.0, 1440.0), 1.0);
        assert!(commands.contains(&ViewportCommand::MaxInnerSize(Vec2::new(2560.0, 1440.0))));
        assert!(!commands
            .iter()
            .any(|c| matches!(c, ViewportCommand::InnerSize(_))));
        assert_eq!(clamp.available_height(), Some(1440.0));
    }

    // difference: ui/window-stranded-unplugged-monitor-comes-back
    #[test]
    fn a_window_on_an_unplugged_monitor_comes_back() {
        let screens = Rc::new(RefCell::new(desk(1.0, true)));
        let mut clamp = clamp_on(screens.clone());
        clamp.reread_every = Duration::ZERO;
        let size = Vec2::new(1200.0, 800.0);
        let on_monitor = Rect::from_min_size(Pos2::new(2200.0, 100.0), size);
        let commands = frame(&mut clamp, on_monitor, size, Vec2::new(2560.0, 1440.0), 1.0);
        assert!(!commands
            .iter()
            .any(|c| matches!(c, ViewportCommand::OuterPosition(_))));
        // The monitor goes; X11 leaves the window where it was, and winit
        // still reports the last monitor it knew.
        screens.borrow_mut().screens.pop();
        let commands = frame(&mut clamp, on_monitor, size, Vec2::new(2560.0, 1440.0), 1.0);
        assert!(
            commands.contains(&ViewportCommand::OuterPosition(Pos2::new(360.0, 116.0))),
            "{commands:?}"
        );
    }

    // difference: ui/wayland
    #[test]
    fn without_screen_positions_the_cap_is_the_monitor() {
        // Wayland: no screens, no outer position.
        let mut clamp = ScreenClamp::with_source(Box::new(|| None));
        assert_eq!(clamp.available_height(), None);
        let ctx = Context::default();
        let mut input = RawInput::default();
        let info = input.viewports.entry(ViewportId::ROOT).or_default();
        info.native_pixels_per_point = Some(1.5);
        info.monitor_size = Some(Vec2::new(1280.0, 720.0));
        info.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, DEFAULT_SIZE));
        let mut out = ctx.run_ui(input, |ui| clamp.apply(ui.ctx()));
        out.textures_delta.clear();
        let commands = &out.viewport_output[&ViewportId::ROOT].commands;
        assert!(commands.contains(&ViewportCommand::MaxInnerSize(Vec2::new(1280.0, 720.0))));
        assert!(commands.contains(&ViewportCommand::InnerSize(Vec2::new(1280.0, 720.0))));
        assert_eq!(clamp.available_height(), Some(720.0));
    }

    /// One frame as [`frame`], with the window's `minimized` flag and other
    /// viewports' outer rects (points, at scale 1); returns every
    /// viewport's commands.
    fn frame_with(
        clamp: &mut ScreenClamp,
        outer: Rect,
        minimized: bool,
        others: &[(ViewportId, Rect)],
    ) -> eframe::egui::ViewportIdMap<Vec<ViewportCommand>> {
        let ctx = Context::default();
        let mut input = RawInput::default();
        let info = input.viewports.entry(ViewportId::ROOT).or_default();
        info.native_pixels_per_point = Some(1.0);
        info.monitor_size = Some(Vec2::new(1920.0, 1080.0));
        info.outer_rect = Some(outer);
        info.inner_rect = Some(Rect::from_min_size(
            outer.min + Vec2::new(0.0, 30.0),
            outer.size(),
        ));
        info.minimized = Some(minimized);
        for (id, rect) in others {
            let info = input.viewports.entry(*id).or_default();
            info.native_pixels_per_point = Some(1.0);
            info.outer_rect = Some(*rect);
        }
        let mut out = ctx.run_ui(input, |ui| clamp.apply(ui.ctx()));
        out.textures_delta.clear();
        out.viewport_output
            .into_iter()
            .map(|(id, v)| (id, v.commands))
            .collect()
    }

    fn sizes(commands: &[ViewportCommand]) -> Vec<Vec2> {
        commands
            .iter()
            .filter_map(|c| match c {
                ViewportCommand::InnerSize(s) => Some(*s),
                _ => None,
            })
            .collect()
    }

    fn positions(commands: &[ViewportCommand]) -> Vec<Pos2> {
        commands
            .iter()
            .filter_map(|c| match c {
                ViewportCommand::OuterPosition(p) => Some(*p),
                _ => None,
            })
            .collect()
    }

    // difference: ui/window-grows-back-after-display-change
    #[test]
    fn a_scale_change_shrinks_the_window_and_changing_back_restores_it() {
        let screens = Rc::new(RefCell::new(desk(1.0, false)));
        let mut clamp = clamp_on(screens.clone());
        clamp.reread_every = Duration::ZERO;
        let at = |ppp: f32, size: Vec2| Rect::from_min_size(Pos2::new(20.0, 20.0) / ppp, size);
        // 100%: 1460x950 fits the 1920x1032 work area.
        let commands = frame(
            &mut clamp,
            at(1.0, DEFAULT_SIZE),
            DEFAULT_SIZE,
            Vec2::new(1920.0, 1080.0),
            1.0,
        );
        assert!(sizes(&commands).is_empty(), "{commands:?}");
        // 150% while running: Windows keeps the window's size in points, the
        // work area is now 1280x688 points.
        *screens.borrow_mut() = desk(1.5, false);
        let monitor = Vec2::new(1280.0, 720.0);
        let commands = frame(
            &mut clamp,
            at(1.5, DEFAULT_SIZE),
            DEFAULT_SIZE,
            monitor,
            1.5,
        );
        assert_eq!(sizes(&commands), [Vec2::new(1280.0, 688.0)]);
        let small = Vec2::new(1280.0, 688.0);
        let commands = frame(&mut clamp, at(1.5, small), small, monitor, 1.5);
        assert!(sizes(&commands).is_empty(), "{commands:?}");
        // Back to 100%: the window gets its size back.
        *screens.borrow_mut() = desk(1.0, false);
        let commands = frame(
            &mut clamp,
            at(1.0, small),
            small,
            Vec2::new(1920.0, 1080.0),
            1.0,
        );
        assert_eq!(sizes(&commands), [DEFAULT_SIZE]);
        // And leaves it alone from then on.
        let commands = frame(
            &mut clamp,
            at(1.0, DEFAULT_SIZE),
            DEFAULT_SIZE,
            Vec2::new(1920.0, 1080.0),
            1.0,
        );
        assert!(sizes(&commands).is_empty(), "{commands:?}");
    }

    /// A Remote Desktop client's single 1280x720 screen, at 100%.
    fn rdp() -> Screens {
        let mut screen = Screen::whole("\\\\.\\DISPLAY1", SRect::new(0, 0, 1280, 720), 1.0, true);
        screen.available = SRect::new(0, 0, 1280, 680);
        Screens {
            screens: vec![screen],
            units: Units::Physical,
        }
    }

    // difference: ui/window-grows-back-after-display-change
    #[test]
    fn a_remote_desktop_session_comes_and_goes_and_the_size_comes_back() {
        let screens = Rc::new(RefCell::new(desk(1.0, false)));
        let mut clamp = clamp_on(screens.clone());
        clamp.reread_every = Duration::ZERO;
        let at = |size: Vec2| Rect::from_min_size(Pos2::new(20.0, 20.0), size);
        let big = Vec2::new(1800.0, 1000.0);
        frame(&mut clamp, at(big), big, Vec2::new(1920.0, 1080.0), 1.0);
        *screens.borrow_mut() = rdp();
        let commands = frame(&mut clamp, at(big), big, Vec2::new(1280.0, 720.0), 1.0);
        assert_eq!(sizes(&commands), [Vec2::new(1280.0, 680.0)]);
        let small = Vec2::new(1280.0, 680.0);
        frame(&mut clamp, at(small), small, Vec2::new(1280.0, 720.0), 1.0);
        // Back at the desk.
        *screens.borrow_mut() = desk(1.0, false);
        let commands = frame(&mut clamp, at(small), small, Vec2::new(1920.0, 1080.0), 1.0);
        assert_eq!(sizes(&commands), [big]);
    }

    #[test]
    fn a_window_resized_while_small_keeps_its_new_size() {
        let screens = Rc::new(RefCell::new(desk(1.0, false)));
        let mut clamp = clamp_on(screens.clone());
        clamp.reread_every = Duration::ZERO;
        let at = |size: Vec2| Rect::from_min_size(Pos2::new(20.0, 20.0), size);
        let big = Vec2::new(1800.0, 1000.0);
        let monitor = Vec2::new(1280.0, 720.0);
        frame(&mut clamp, at(big), big, Vec2::new(1920.0, 1080.0), 1.0);
        *screens.borrow_mut() = rdp();
        frame(&mut clamp, at(big), big, monitor, 1.0);
        let small = Vec2::new(1280.0, 680.0);
        frame(&mut clamp, at(small), small, monitor, 1.0);
        // The operator makes it smaller still over Remote Desktop.
        let own = Vec2::new(900.0, 600.0);
        frame(&mut clamp, at(own), own, monitor, 1.0);
        *screens.borrow_mut() = desk(1.0, false);
        let commands = frame(&mut clamp, at(own), own, Vec2::new(1920.0, 1080.0), 1.0);
        assert!(sizes(&commands).is_empty(), "{commands:?}");
    }

    // difference: ui/window-untouched-without-screens
    #[test]
    fn nothing_moves_while_the_session_reports_no_screens() {
        let screens = Rc::new(RefCell::new(Some(desk(1.0, true))));
        let source = screens.clone();
        let mut clamp = ScreenClamp::with_source(Box::new(move || source.borrow().clone()));
        clamp.reread_every = Duration::ZERO;
        let size = Vec2::new(1800.0, 1000.0);
        let on_monitor = Rect::from_min_size(Pos2::new(2200.0, 100.0), size);
        frame(&mut clamp, on_monitor, size, Vec2::new(2560.0, 1440.0), 1.0);
        // Locked / disconnected: no screens, and egui reports some small
        // stand-in monitor.
        *screens.borrow_mut() = None;
        for _ in 0..3 {
            let commands = frame(&mut clamp, on_monitor, size, Vec2::new(1024.0, 768.0), 1.0);
            assert!(
                !commands.iter().any(|c| matches!(
                    c,
                    ViewportCommand::InnerSize(_)
                        | ViewportCommand::MaxInnerSize(_)
                        | ViewportCommand::OuterPosition(_)
                )),
                "{commands:?}"
            );
        }
        // Unlocked: as before.
        *screens.borrow_mut() = Some(desk(1.0, true));
        let commands = frame(&mut clamp, on_monitor, size, Vec2::new(2560.0, 1440.0), 1.0);
        assert!(
            sizes(&commands).is_empty() && positions(&commands).is_empty(),
            "{commands:?}"
        );
    }

    // difference: ui/window-returns-to-replugged-monitor
    #[test]
    fn a_window_brought_back_returns_when_its_monitor_does() {
        let screens = Rc::new(RefCell::new(desk(1.0, true)));
        let mut clamp = clamp_on(screens.clone());
        clamp.reread_every = Duration::ZERO;
        let size = Vec2::new(1200.0, 800.0);
        let on_monitor = Rect::from_min_size(Pos2::new(2200.0, 100.0), size);
        let monitor = Vec2::new(2560.0, 1440.0);
        frame(&mut clamp, on_monitor, size, monitor, 1.0);
        screens.borrow_mut().screens.pop();
        let commands = frame(&mut clamp, on_monitor, size, monitor, 1.0);
        assert_eq!(positions(&commands), [Pos2::new(360.0, 116.0)]);
        // Still the old frame once (the move has not landed), then the new.
        frame(&mut clamp, on_monitor, size, monitor, 1.0);
        let on_laptop = Rect::from_min_size(Pos2::new(360.0, 116.0), size);
        let commands = frame(&mut clamp, on_laptop, size, Vec2::new(1920.0, 1080.0), 1.0);
        assert!(positions(&commands).is_empty(), "{commands:?}");
        // The monitor is plugged in again.
        *screens.borrow_mut() = desk(1.0, true);
        let commands = frame(&mut clamp, on_laptop, size, Vec2::new(1920.0, 1080.0), 1.0);
        assert_eq!(positions(&commands), [Pos2::new(2200.0, 100.0)]);
        let commands = frame(&mut clamp, on_monitor, size, monitor, 1.0);
        assert!(positions(&commands).is_empty(), "{commands:?}");
    }

    #[test]
    fn a_window_moved_meanwhile_stays_where_it_was_put() {
        let screens = Rc::new(RefCell::new(desk(1.0, true)));
        let mut clamp = clamp_on(screens.clone());
        clamp.reread_every = Duration::ZERO;
        let size = Vec2::new(1200.0, 800.0);
        let on_monitor = Rect::from_min_size(Pos2::new(2200.0, 100.0), size);
        let monitor = Vec2::new(2560.0, 1440.0);
        frame(&mut clamp, on_monitor, size, monitor, 1.0);
        screens.borrow_mut().screens.pop();
        frame(&mut clamp, on_monitor, size, monitor, 1.0);
        let laptop = Vec2::new(1920.0, 1080.0);
        frame(
            &mut clamp,
            Rect::from_min_size(Pos2::new(360.0, 116.0), size),
            size,
            laptop,
            1.0,
        );
        let moved = Rect::from_min_size(Pos2::new(100.0, 50.0), size);
        frame(&mut clamp, moved, size, laptop, 1.0);
        *screens.borrow_mut() = desk(1.0, true);
        let commands = frame(&mut clamp, moved, size, laptop, 1.0);
        assert!(positions(&commands).is_empty(), "{commands:?}");
    }

    #[test]
    fn a_minimized_window_is_left_alone() {
        let mut clamp = clamp_on(Rc::new(RefCell::new(desk(1.0, false))));
        // Where Windows reports a minimized window, with and without the
        // minimized flag.
        let parked = Rect::from_min_size(Pos2::new(-32000.0, -32000.0), Vec2::new(160.0, 28.0));
        for minimized in [true, false] {
            let commands = frame_with(&mut clamp, parked, minimized, &[]);
            let root = commands.get(&ViewportId::ROOT).cloned().unwrap_or_default();
            assert!(
                positions(&root).is_empty() && sizes(&root).is_empty(),
                "{root:?}"
            );
        }
    }

    // difference: ui/other-windows-brought-back
    #[test]
    fn the_live_window_comes_back_from_an_unplugged_monitor() {
        let screens = desk(1.0, false);
        let live = ViewportId::from_hash_of("caspar-live-dialog");
        let viewports = |rect: Rect, minimized: bool| {
            let mut map = eframe::egui::ViewportIdMap::default();
            map.insert(ViewportId::ROOT, Default::default());
            map.insert(
                live,
                eframe::egui::ViewportInfo {
                    native_pixels_per_point: Some(1.0),
                    outer_rect: Some(rect),
                    minimized: Some(minimized),
                    ..Default::default()
                },
            );
            map
        };
        let stranded = Rect::from_min_size(Pos2::new(2400.0, 200.0), Vec2::new(1280.0, 750.0));
        assert_eq!(
            stranded_viewports(&viewports(stranded, false), &screens, 1.0),
            [(live, Pos2::new(320.0, 141.0))]
        );
        assert!(stranded_viewports(&viewports(stranded, true), &screens, 1.0).is_empty());
        // One the laptop shows is left where it is.
        let shown = Rect::from_min_size(Pos2::new(1500.0, 200.0), Vec2::new(1280.0, 750.0));
        assert!(stranded_viewports(&viewports(shown, false), &screens, 1.0).is_empty());
    }

    /// nick's PC: 3840x2400 at 250% (240 DPI), a 48 px task bar (120 px),
    /// physical pixels.
    fn uhd_250() -> Screens {
        let mut screen = Screen::whole("\\\\.\\DISPLAY1", SRect::new(0, 0, 3840, 2400), 2.5, true);
        screen.available = SRect::new(0, 0, 3840, 2280);
        Screens {
            screens: vec![screen],
            units: Units::Physical,
        }
    }

    /// One frame of a window whose inside is `inner` with Windows 11's
    /// frame around it at `ppp`, its frame's top-left at `at` (physical).
    fn framed(clamp: &mut ScreenClamp, at: Pos2, inner: Vec2, ppp: f32) -> Vec<ViewportCommand> {
        // 16 px of borders across, 94 px of title bar and borders down.
        let decorations = Vec2::new(32.0, 94.0) / ppp;
        let ctx = Context::default();
        let mut input = RawInput::default();
        let info = input.viewports.entry(ViewportId::ROOT).or_default();
        info.native_pixels_per_point = Some(ppp);
        info.monitor_size = Some(Vec2::new(3840.0, 2400.0) / ppp);
        let outer = Rect::from_min_size(at / ppp, inner + decorations);
        info.outer_rect = Some(outer);
        info.inner_rect = Some(Rect::from_min_size(
            outer.min + Vec2::new(16.0, 78.0) / ppp,
            inner,
        ));
        let mut out = ctx.run_ui(input, |ui| clamp.apply(ui.ctx()));
        out.textures_delta.clear();
        out.viewport_output
            .get(&ViewportId::ROOT)
            .map(|v| v.commands.clone())
            .unwrap_or_default()
    }

    // difference: ui/new-window-frame-fitted-work-area
    #[test]
    fn a_window_opening_at_250_percent_fits_its_frame_on_the_screen() {
        let mut clamp = opening(Rc::new(RefCell::new(uhd_250())));
        let ppp = 2.5;
        // eframe opens 1460x950 points at Windows' default spot, 488,488.
        let commands = framed(&mut clamp, Pos2::new(488.0, 488.0), DEFAULT_SIZE, ppp);
        // The work area is 1536x912 points; the frame takes 12.8x37.6.
        let fitted = Vec2::new(1460.0, 912.0 - 94.0 / ppp);
        let sent = sizes(&commands);
        assert!(sent.len() == 1 && near(sent[0], fitted), "{commands:?}");
        assert!(positions(&commands).is_empty(), "{commands:?}");
        // The size has landed. 950 points is more than 8/9 of 912, so Qt
        // would not centre it: the frame goes to the work area's corner, as
        // the C++ window opens at 0,0.
        let commands = framed(&mut clamp, Pos2::new(488.0, 488.0), fitted, ppp);
        assert!(sizes(&commands).is_empty(), "{commands:?}");
        assert_eq!(positions(&commands), [Pos2::ZERO]);
        // Where it is then, it is left alone.
        let commands = framed(&mut clamp, Pos2::ZERO, fitted, ppp);
        assert!(
            sizes(&commands).is_empty() && positions(&commands).is_empty(),
            "{commands:?}"
        );
        // Dragged partly off the right edge later: kept, as in the C++.
        let commands = framed(&mut clamp, Pos2::new(900.0, 0.0), fitted, ppp);
        assert!(positions(&commands).is_empty(), "{commands:?}");
    }

    // difference: ui/window-fits-screen-below-layout-minimum
    #[test]
    fn the_inside_room_leaves_space_for_the_frame() {
        let mut clamp = opening(Rc::new(RefCell::new(uhd_250())));
        assert_eq!(clamp.max_inner(), None);
        let ppp = 2.5;
        framed(&mut clamp, Pos2::new(488.0, 488.0), DEFAULT_SIZE, ppp);
        // The work area is 1536x912 points; the frame takes 12.8x37.6, so a
        // minimum at most this big keeps the whole frame above the task bar.
        let room = clamp.max_inner().expect("known after a frame");
        assert!(
            near(room, Vec2::new(1536.0 - 32.0 / ppp, 912.0 - 94.0 / ppp)),
            "{room:?}"
        );
    }

    // difference: ui/new-window-frame-fitted-work-area
    #[test]
    fn a_window_that_fits_opens_centred_as_qt_centres_it() {
        let mut clamp = opening(Rc::new(RefCell::new(uhd_250())));
        // 2500x1500 px inside, under 8/9 of 3840x2280: its inside is centred
        // on (1919, 1139), at 670,390, so its frame at 654,312.
        let inner = Vec2::new(1000.0, 600.0);
        let commands = framed(&mut clamp, Pos2::new(488.0, 488.0), inner, 2.5);
        assert!(sizes(&commands).is_empty(), "{commands:?}");
        let to = positions(&commands);
        assert!(
            to.len() == 1 && (to[0] - Pos2::new(654.0, 312.0) / 2.5).length() < 0.01,
            "{commands:?}"
        );
    }

    #[test]
    fn after_a_display_change_a_window_past_the_edge_is_moved_in() {
        let screens = Rc::new(RefCell::new(uhd_250()));
        let mut clamp = clamp_on(screens.clone());
        let inner = Vec2::new(1000.0, 600.0);
        framed(&mut clamp, Pos2::new(1200.0, 700.0), inner, 2.5);
        // The same screen at 200%, the window keeping its pixels: the frame
        // is 2532x1594 px, and 700 + 1594 runs past the 2280 px work area.
        screens.borrow_mut().screens[0].scale = Some(2.0);
        let commands = framed(&mut clamp, Pos2::new(1200.0, 700.0), inner * 1.25, 2.0);
        let to = positions(&commands);
        assert!(to.len() == 1, "{commands:?}");
    }

    // Deep review of #259, finding 1.
    #[test]
    fn the_live_window_on_a_monitor_just_plugged_back_in_stays_there() {
        let screens = Rc::new(RefCell::new(desk(1.0, false)));
        let mut clamp = clamp_on(screens.clone());
        clamp.reread_every = Duration::from_secs(3600);
        let window = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(800.0, 600.0));
        frame_with(&mut clamp, window, false, &[]);
        // The monitor comes back and Windows puts the Live window on it,
        // before the clamp's next read of the screens.
        *screens.borrow_mut() = desk(1.0, true);
        let live = ViewportId::from_hash_of("caspar-live-dialog");
        let on_monitor = Rect::from_min_size(Pos2::new(2400.0, 200.0), Vec2::new(1280.0, 750.0));
        frame_with(&mut clamp, window, false, &[(live, on_monitor)]);
        assert!(clamp.rescued.is_empty(), "{:?}", clamp.rescued);
        // Really gone (seen at the next read): it is brought back.
        *screens.borrow_mut() = desk(1.0, false);
        clamp.reread_every = Duration::ZERO;
        frame_with(&mut clamp, window, false, &[(live, on_monitor)]);
        assert_eq!(clamp.rescued, [(live, Pos2::new(320.0, 141.0))]);
    }

    // Finding 5.
    #[test]
    fn the_live_window_comes_back_while_the_main_window_is_minimized() {
        let screens = Rc::new(RefCell::new(desk(1.0, true)));
        let mut clamp = clamp_on(screens.clone());
        clamp.reread_every = Duration::ZERO;
        let window = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(800.0, 600.0));
        frame_with(&mut clamp, window, false, &[]);
        screens.borrow_mut().screens.pop();
        let live = ViewportId::from_hash_of("caspar-live-dialog");
        let on_monitor = Rect::from_min_size(Pos2::new(2400.0, 200.0), Vec2::new(1280.0, 750.0));
        frame_with(&mut clamp, window, true, &[(live, on_monitor)]);
        assert_eq!(clamp.rescued, [(live, Pos2::new(320.0, 141.0))]);
    }

    // Finding 2.
    #[test]
    fn a_window_snapped_to_full_height_is_not_shrunk_by_its_borders() {
        let mut clamp = clamp_on(Rc::new(RefCell::new(uhd_250())));
        // 100% here (ppp 1): the work area is 3840x2280; a window snapped
        // to the left half has an inside 2250 tall, and winit's frame
        // (invisible borders included) is 2344 tall.
        let snapped = Vec2::new(1904.0, 2250.0);
        for _ in 0..3 {
            let commands = framed(&mut clamp, Pos2::new(-8.0, 0.0), snapped, 1.0);
            assert!(sizes(&commands).is_empty(), "{commands:?}");
        }
    }

    // Finding 3.
    #[test]
    fn dragging_to_another_monitor_does_not_pull_the_window_inside() {
        let screens = Rc::new(RefCell::new(desk(1.0, true)));
        let mut clamp = clamp_on(screens.clone());
        let size = Vec2::new(1200.0, 800.0);
        let on_laptop = Rect::from_min_size(Pos2::new(100.0, 100.0), size);
        frame(&mut clamp, on_laptop, size, Vec2::new(1920.0, 1080.0), 1.0);
        // Dragged onto the monitor and partly past its right edge.
        let past_edge = Rect::from_min_size(Pos2::new(4000.0, 100.0), size);
        let commands = frame(&mut clamp, past_edge, size, Vec2::new(2560.0, 1440.0), 1.0);
        assert!(positions(&commands).is_empty(), "{commands:?}");
    }

    // Finding 4.
    #[test]
    fn starting_full_screen_counts_as_opened() {
        let mut clamp = opening(Rc::new(RefCell::new(desk(1.0, false))));
        let ctx = Context::default();
        let mut input = RawInput::default();
        let info = input.viewports.entry(ViewportId::ROOT).or_default();
        info.native_pixels_per_point = Some(1.0);
        info.monitor_size = Some(Vec2::new(1920.0, 1080.0));
        info.outer_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0)));
        info.inner_rect = info.outer_rect;
        info.fullscreen = Some(true);
        let mut out = ctx.run_ui(input, |ui| clamp.apply(ui.ctx()));
        out.textures_delta.clear();
        assert!(clamp.opened && clamp.placed);
    }

    // Finding 6.
    #[test]
    fn the_clamps_own_moves_keep_a_rescued_window_returnable() {
        let mut clamp = clamp_on(Rc::new(RefCell::new(desk(1.0, true))));
        clamp.stranded = Some(Stranded {
            screen: "monitor".into(),
            from: caspar_screens::Point::new(2200, 100),
            to: caspar_screens::Point::new(360, 116),
            seen: true,
        });
        clamp.moved_to(caspar_screens::Point::new(300, 0));
        let stranded = clamp.stranded.as_ref().unwrap();
        assert_eq!(stranded.to, caspar_screens::Point::new(300, 0));
        assert!(!stranded.seen);
    }

    // Deep review of #387, finding 1.
    #[test]
    fn after_a_display_sleep_the_window_stays_on_the_monitor_the_os_put_it_back_on() {
        // Two monitors of the same size and scale: moving between them
        // changes nothing egui reports, so the clamp does not read again.
        let screens = Rc::new(RefCell::new(desk(1.0, false)));
        let mut clamp = clamp_on(screens.clone());
        clamp.reread_every = Duration::from_secs(3600);
        let size = Vec2::new(1200.0, 800.0);
        let monitor = Vec2::new(1920.0, 1080.0);
        // Asleep: the monitor is gone, and Windows has put the client on
        // the laptop.
        let on_laptop = Rect::from_min_size(Pos2::new(100.0, 100.0), size);
        frame(&mut clamp, on_laptop, size, monitor, 1.0);
        // Awake: Windows puts it back on the monitor before the clamp's
        // next read of the screens.
        *screens.borrow_mut() = desk(1.0, true);
        let on_monitor = Rect::from_min_size(Pos2::new(2200.0, 100.0), size);
        for _ in 0..3 {
            let commands = frame(&mut clamp, on_monitor, size, monitor, 1.0);
            assert!(positions(&commands).is_empty(), "{commands:?}");
        }
        assert!(clamp.stranded.is_none());
        // Really off every screen: still brought back.
        let nowhere = Rect::from_min_size(Pos2::new(5000.0, 100.0), size);
        let commands = frame(&mut clamp, nowhere, size, monitor, 1.0);
        assert_eq!(positions(&commands).len(), 1, "{commands:?}");
    }

    #[test]
    fn high_dpi_scaling_is_any_screen_scaled_as_qt_has_it() {
        let screens = Rc::new(RefCell::new(desk(1.0, true)));
        let mut clamp = clamp_on(screens.clone());
        assert_eq!(clamp.high_dpi_scaling(), None, "nothing read yet");
        clamp.read_screens();
        assert_eq!(clamp.high_dpi_scaling(), Some(false));
        // A 125 % laptop next to a 100 % monitor: active for every window.
        *screens.borrow_mut() = desk(1.25, true);
        clamp.read_screens();
        assert_eq!(clamp.high_dpi_scaling(), Some(true));
        let mut unknown = ScreenClamp::with_source(Box::new(|| None));
        unknown.read_screens();
        assert_eq!(unknown.high_dpi_scaling(), None);
    }
    // Item 401: the screen under the pointer, and the frame's borders as
    // they are there (deep review of #377, finding 3).
    #[test]
    fn the_window_opens_on_the_screen_under_the_pointer() {
        let mut laptop = Screen::whole("laptop", SRect::new(0, 0, 1920, 1080), 1.0, true);
        laptop.available = SRect::new(0, 0, 1920, 1032);
        let monitor = Screen::whole("monitor", SRect::new(1920, 0, 3840, 2160), 1.5, false);
        let screens = Screens {
            screens: vec![laptop, monitor],
            units: Units::Physical,
        };
        let pointer = Some(caspar_screens::Point::new(3000, 500));
        let inside =
            caspar_screens::opening(caspar_screens::Size::new(1460, 950), &screens, pointer)
                .unwrap()
                .inside;
        assert_eq!(inside, caspar_screens::Point::new(2745, 368));
        let mut clamp = opening(Rc::new(RefCell::new(screens))).with_cursor(pointer);
        let outer = Rect::from_min_size(Pos2::new(26.0, 26.0), DEFAULT_SIZE + Vec2::new(0.0, 30.0));
        let commands = frame(
            &mut clamp,
            outer,
            DEFAULT_SIZE,
            Vec2::new(1920.0, 1080.0),
            1.0,
        );
        // The 30 point title bar is 45 px on the 150% monitor.
        assert_eq!(positions(&commands), [Pos2::new(2745.0, 368.0 - 45.0)]);
    }

    // Deep review of #377: finding 1 and, at 25bd521, finding 2.
    #[test]
    fn start_in_fullscreen_is_placed_first_and_fills_the_pointers_screen() {
        let pointer = Some(caspar_screens::Point::new(3000, 500));
        let mut clamp = opening(Rc::new(RefCell::new(desk(1.0, true)))).with_cursor(pointer);
        clamp.start_fullscreen();
        let at_default = Rect::from_min_size(Pos2::new(26.0, 26.0), DEFAULT_SIZE);
        let monitor = Vec2::new(1920.0, 1080.0);
        let inner = DEFAULT_SIZE - Vec2::new(0.0, 30.0);
        let commands = frame(&mut clamp, at_default, inner, monitor, 1.0);
        // Qt's spot on the monitor under the pointer, then fullscreen,
        // which winit gives that monitor and returns to the spot.
        let inside = caspar_screens::opening(
            caspar_screens::Size::new(1460, 920),
            &desk(1.0, true),
            pointer,
        )
        .unwrap()
        .inside;
        let spot = Pos2::new(inside.x as f32, inside.y as f32 - 30.0);
        assert_eq!(
            commands
                .iter()
                .filter(|c| matches!(
                    c,
                    ViewportCommand::OuterPosition(_) | ViewportCommand::Fullscreen(_)
                ))
                .cloned()
                .collect::<Vec<_>>(),
            [
                ViewportCommand::OuterPosition(spot),
                ViewportCommand::Fullscreen(true)
            ]
        );
        // Out of fullscreen later, back at the spot: left there.
        let back = Rect::from_min_size(spot, DEFAULT_SIZE);
        let commands = frame(&mut clamp, back, inner, Vec2::new(2560.0, 1440.0), 1.0);
        assert!(positions(&commands).is_empty(), "{commands:?}");
    }

    // Deep review of #377 at 25bd521, finding 1.
    #[test]
    fn a_window_too_large_to_centre_stays_below_a_task_bar_at_the_top() {
        let mut screen = Screen::whole("one", SRect::new(0, 0, 1920, 1080), 1.0, true);
        screen.available = SRect::new(0, 40, 1920, 1040);
        let screens = Screens {
            screens: vec![screen],
            units: Units::Physical,
        };
        let mut clamp = opening(Rc::new(RefCell::new(screens)));
        let outer = Rect::from_min_size(Pos2::new(26.0, 66.0), DEFAULT_SIZE + Vec2::new(0.0, 30.0));
        let commands = frame(
            &mut clamp,
            outer,
            DEFAULT_SIZE,
            Vec2::new(1920.0, 1080.0),
            1.0,
        );
        // Qt's 0,0, then constrainToScreen: below the task bar.
        assert_eq!(positions(&commands), [Pos2::new(0.0, 40.0)]);
    }

    #[test]
    fn only_windows_and_macos_place_a_new_window() {
        assert_eq!(
            ScreenClamp::default().places,
            cfg!(any(windows, target_os = "macos"))
        );
        // X11: the window manager's spot is kept.
        let mut clamp = opening(Rc::new(RefCell::new(uhd_250())));
        clamp.places = false;
        let inner = Vec2::new(1000.0, 600.0);
        let commands = framed(&mut clamp, Pos2::new(488.0, 488.0), inner, 2.5);
        assert!(positions(&commands).is_empty(), "{commands:?}");
    }
}
