//! The main window's size and title rules (`MainWindow`).

use caspar_screens::Screens;
use eframe::egui::{Context, Pos2, Rect, Vec2, ViewportCommand};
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

/// Keeps a window on its screen, as `constrainToScreen` does after the
/// window opens and after every layout rebuild ([`ScreenClamp::request`]):
/// the maximum size becomes the work area of the screen the window is on
/// (the part the task bar, dock or menu bar leave free), a larger window
/// shrinks to it, and a window above or left of it moves to its edge.
///
/// Also, unlike the original (DIFFERENCES.md):
/// - it runs again when the window lands on another screen or the scale
///   changes, since the maximum belongs to the screen;
/// - a window that no screen shows any more comes back to the primary one.
///
/// The screens are asked of the OS ([`caspar_screens::query`]) at start and
/// when egui reports another monitor size or scale. Where the OS does not
/// say where screens are (Wayland), the cap is the monitor size egui reports
/// and nothing is moved.
pub struct ScreenClamp {
    source: ScreenSource,
    screens: Option<Screens>,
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
    pending: bool,
    /// The work area height in points, once known.
    available_height: Option<f32>,
}

impl Default for ScreenClamp {
    fn default() -> Self {
        Self::with_source(Box::new(caspar_screens::query))
    }
}

/// How often [`ScreenClamp::apply`] runs while the window is hidden.
const HIDDEN_TICK: Duration = Duration::from_secs(1);

/// How often the screens are read again when nothing else says they changed.
const REREAD_EVERY: Duration = Duration::from_secs(3);

impl ScreenClamp {
    /// A clamp reading screens from `source` instead of the OS.
    pub fn with_source(source: ScreenSource) -> Self {
        Self {
            source,
            screens: None,
            read_for: None,
            read_at: None,
            reread_every: REREAD_EVERY,
            screen: None,
            applied_max: None,
            pending: true,
            available_height: None,
        }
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
                };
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
        self.screens = (self.source)();
        self.read_at = Some(Instant::now());
    }

    /// Call once per frame, from `App::logic` so that it also runs while
    /// the window is hidden or off every screen.
    pub fn apply(&mut self, ctx: &Context) {
        let (monitor, inner, outer, ppp, fullscreen, maximized, occluded) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.monitor_size.filter(|m| m.x > 0.0 && m.y > 0.0),
                v.inner_rect,
                v.outer_rect,
                v.native_pixels_per_point.unwrap_or(1.0),
                v.fullscreen.unwrap_or(false),
                v.maximized.unwrap_or(false),
                v.occluded.unwrap_or(false) || v.minimized.unwrap_or(false),
            )
        });
        if occluded {
            // eframe stops painting a window nothing shows, so this runs
            // from `App::logic` only when asked: keep asking, so that a
            // window stranded on an unplugged monitor still comes back.
            ctx.request_repaint_after(HIDDEN_TICK);
        }
        let Some(monitor) = monitor else {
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

        let per_point = self
            .screens
            .as_ref()
            .map_or(1.0, |s| s.units_per_point(ppp));
        let frame = outer.map(|r| to_desktop(r, per_point));
        // Off every screen (its monitor went away): bring the window back.
        if let Some(to) = frame
            .zip(self.screens.as_ref())
            .and_then(|(frame, screens)| caspar_screens::bring_back(frame, screens))
        {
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
        let available_size = available.map_or(monitor, |a| {
            Vec2::new(a.width as f32, a.height as f32) / per_point
        });
        self.available_height = Some(available_size.y);
        if fullscreen {
            return;
        }
        if self.applied_max != Some(available_size) {
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(available_size));
            self.applied_max = Some(available_size);
        }
        if maximized {
            self.pending = false;
            return;
        }
        if let Some(size) = inner.and_then(|inner| constrained_size(inner.size(), available_size)) {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        }
        if !std::mem::take(&mut self.pending) {
            return;
        }
        if let (Some(frame), Some(available)) = (frame, available) {
            let c = caspar_screens::constrain_to_screen(frame.top_left(), frame.size(), available);
            if let Some(to) = c.position {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                    Pos2::new(to.x as f32, to.y as f32) / per_point,
                ));
            }
        }
    }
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
    use eframe::egui::{RawInput, ViewportId};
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
        let ctx = Context::default();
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

    fn clamp_on(screens: Rc<RefCell<Screens>>) -> ScreenClamp {
        ScreenClamp::with_source(Box::new(move || Some(screens.borrow().clone())))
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
}
