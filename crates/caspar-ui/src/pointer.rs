//! Pointer habits as Qt has them (item 282): the wheel, the double-click
//! interval and the distance a press may move and still be a click.
//!
//! Qt 6.4 asks the platform:
//!
//! | | Windows | macOS | Linux (X11, Wayland) |
//! |---|---|---|---|
//! | `wheelScrollLines` | `SPI_GETWHEELSCROLLLINES` (-1, "a screen", is 3) | 3 | 3 |
//! | `doubleClickInterval` | `GetDoubleClickTime()` | `NSEvent.doubleClickInterval` | 400 ms |
//! | `startDragDistance` | 10 | 10 | 10 (X11: 10 x dpi/100 above 100 dpi) |
//!
//! Every tree in the client (`RundownTreeBaseWidget`, the Library, Action and
//! Inspector trees) is `ScrollPerPixel`. There `QTreeView::updateScrollBars`
//! sets the scroll bar's single step to `max(viewport / (rows in view + 1), 2)`
//! and `QAbstractSlider::scrollByDelta` moves `wheelScrollLines x step` per
//! notch at once, never more than a page. Shift+wheel and Ctrl+wheel move a
//! whole page; Alt+wheel scrolls sideways.
//!
//! egui's own habits differ: 40 points a notch, eased over a tenth of a
//! second, Shift+wheel sideways, Ctrl+wheel zooms, a 0.3 s double click and a
//! 6-point click. [`Habits::apply`] gives egui Qt's numbers, and
//! [`Habits::rewrite_wheel`] (eframe's raw input hook) turns each mouse-wheel
//! notch into what Qt would scroll, delivered at once.

use std::time::Duration;

use eframe::egui::{self, Event, Modifiers, MouseWheelUnit, RawInput, Vec2};

pub use caspar_common::wheel::{qt_single_step, REFERENCE_ROW, REFERENCE_VIEWPORT};

/// What the OS says, as Qt reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Habits {
    /// `QApplication::wheelScrollLines()`.
    pub wheel_lines: u32,
    /// `QApplication::doubleClickInterval()`.
    pub double_click: Duration,
    /// `QApplication::startDragDistance()`, in points.
    pub drag_distance: f32,
}

impl Default for Habits {
    /// `QPlatformTheme::defaultThemeHint`.
    fn default() -> Self {
        Self {
            wheel_lines: 3,
            double_click: Duration::from_millis(400),
            drag_distance: 10.0,
        }
    }
}

/// `QAbstractSliderPrivate::scrollByDelta` for `notches` of a mouse wheel
/// (angle delta / 120): the pixels a list moves at once.
pub fn qt_wheel_pixels(
    notches: f32,
    wheel_lines: u32,
    step: f32,
    page: f32,
    page_mode: bool,
) -> f32 {
    let pixels = if page_mode {
        notches * page
    } else {
        wheel_lines as f32 * notches * step
    };
    pixels.trunc().clamp(-page, page)
}

impl Habits {
    /// What this machine says.
    pub fn from_os() -> Self {
        let mut habits = os::read();
        if let Some(lines) = std::env::var("CASPAR_WHEEL_SCROLL_LINES")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            habits.wheel_lines = lines;
        }
        habits
    }

    /// The points one wheel notch moves a list.
    pub fn notch(&self) -> f32 {
        qt_wheel_pixels(
            1.0,
            self.wheel_lines,
            qt_single_step(REFERENCE_VIEWPORT, REFERENCE_ROW),
            REFERENCE_VIEWPORT,
            false,
        )
    }

    /// Gives egui Qt's double click, click distance and wheel modifiers.
    pub fn apply(&self, ctx: &egui::Context) {
        ctx.options_mut(|o| {
            let input = &mut o.input_options;
            input.max_double_click_delay = self.double_click.as_secs_f64();
            input.max_click_dist = self.drag_distance;
            // Qt has no time limit on a click: a press held still and let go
            // is a click however long it was held, and only moving
            // `startDragDistance` starts a drag (egui: 0.8 s held is a drag).
            input.max_click_duration = f64::INFINITY;
            input.line_scroll_speed = self.notch();
            // Alt+wheel is sideways in Qt (the platform swaps the axes);
            // Shift+wheel pages ([`Habits::rewrite_wheel`]).
            input.horizontal_scroll_modifier = Modifiers::ALT;
            input.vertical_scroll_modifier = Modifiers::NONE;
        });
    }

    /// eframe's raw input hook: each mouse-wheel notch becomes Qt's scroll,
    /// all of it this frame (egui would ease a line step over 0.1 s), and
    /// Shift/Ctrl+wheel becomes a page, as `scrollByDelta` does. Trackpads
    /// (point deltas) pass as they are: Qt scrolls those by their pixels too.
    ///
    /// Returns whether the frame's wheel input was notches (not a page and
    /// not a touchpad's pixels), for [`caspar_common::wheel::mark_notches`].
    pub fn rewrite_wheel(&self, raw: &mut RawInput) -> bool {
        let mut notches = false;
        let page = raw
            .screen_rect
            .map(|r| r.height())
            .unwrap_or(REFERENCE_VIEWPORT);
        let mut out = Vec::with_capacity(raw.events.len());
        for event in raw.events.drain(..) {
            match event {
                egui::Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta,
                    phase,
                    modifiers,
                    source,
                } if !modifiers.alt => {
                    let page_mode =
                        (modifiers.shift || modifiers.command || modifiers.ctrl) && delta.y != 0.0;
                    let y = if page_mode {
                        // `QAbstractSlider::scrollByDelta`: a page per
                        // notch, a fraction of a notch in proportion,
                        // never more than a page at once; egui clamps the
                        // move to the list.
                        (delta.y * page).clamp(-page, page)
                    } else {
                        notches = true;
                        delta.y * self.notch()
                    };
                    notches |= delta.x != 0.0;
                    let x = delta.x * self.notch();
                    let modifiers = Modifiers {
                        shift: false,
                        ctrl: false,
                        command: false,
                        mac_cmd: false,
                        ..modifiers
                    };
                    out.extend(points(Vec2::new(x, y), phase, modifiers, source));
                }
                other => out.push(other),
            }
        }
        raw.events = out;
        notches
    }
}

/// `total` as point deltas small enough that egui applies them at once (it
/// eases a wheel delta of 8 points or more over several frames).
fn points(
    total: Vec2,
    phase: egui::TouchPhase,
    modifiers: Modifiers,
    source: egui::MouseWheelSource,
) -> Vec<Event> {
    const CHUNK: f32 = 7.0;
    let count = (total.x.abs().max(total.y.abs()) / CHUNK).ceil().max(1.0);
    let each = total / count;
    (0..count as usize)
        .map(|_| egui::Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: each,
            phase,
            modifiers,
            source,
        })
        .collect()
}

#[cfg(windows)]
#[allow(unsafe_code)] // user32 calls: see docs/unsafe.md
mod os {
    use super::Habits;
    use std::time::Duration;

    const SPI_GETWHEELSCROLLLINES: u32 = 0x0068;

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(
            action: u32,
            param: u32,
            pv: *mut core::ffi::c_void,
            win_ini: u32,
        ) -> i32;
        fn GetDoubleClickTime() -> u32;
    }

    pub fn read() -> Habits {
        let mut habits = Habits::default();
        let mut lines: u32 = 3;
        // SAFETY: SPI_GETWHEELSCROLLLINES writes one UINT to the pointer.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETWHEELSCROLLLINES,
                0,
                (&mut lines as *mut u32).cast(),
                0,
            )
        };
        // `QWindowsTheme`: u32::MAX is "one screen", which Qt leaves at 3.
        if ok != 0 && lines != u32::MAX {
            habits.wheel_lines = lines;
        }
        // SAFETY: no arguments; returns milliseconds.
        let ms = unsafe { GetDoubleClickTime() };
        if ms != 0 {
            habits.double_click = Duration::from_millis(u64::from(ms));
        }
        habits
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::Habits;
    use std::time::Duration;

    pub fn read() -> Habits {
        let seconds = objc2_app_kit::NSEvent::doubleClickInterval();
        let mut habits = Habits::default();
        if seconds.is_finite() && seconds > 0.0 {
            // `QCocoaTheme`: `NSEvent.doubleClickInterval * 1000`, an int.
            habits.double_click = Duration::from_millis((seconds * 1000.0) as u64);
        }
        habits
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod os {
    /// Qt's xcb and Wayland plugins use the defaults.
    pub fn read() -> super::Habits {
        super::Habits::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_common::qt_chrome::QtScrollArea as _;

    #[test]
    fn the_reference_row_is_the_rundowns() {
        assert_eq!(
            REFERENCE_ROW,
            caspar_panel_rundown::palette::DEFAULT_ITEM_HEIGHT
        );
    }

    #[test]
    fn a_notch_is_three_steps_at_once_and_never_more_than_a_page() {
        assert_eq!(qt_wheel_pixels(1.0, 3, 28.0, 600.0, false), 84.0);
        assert_eq!(qt_wheel_pixels(-2.0, 3, 28.0, 600.0, false), -168.0);
        assert_eq!(qt_wheel_pixels(10.0, 3, 28.0, 600.0, false), 600.0);
        assert_eq!(qt_wheel_pixels(1.0, 3, 28.0, 600.0, true), 600.0);
        assert_eq!(qt_wheel_pixels(1.0, 1, 28.0, 600.0, false), 28.0);
    }

    #[test]
    fn defaults_are_qts() {
        let h = Habits::default();
        assert_eq!(h.wheel_lines, 3);
        assert_eq!(h.double_click, Duration::from_millis(400));
        assert_eq!(h.drag_distance, 10.0);
    }

    fn wheel(delta: Vec2, modifiers: Modifiers) -> RawInput {
        RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(800.0, 500.0),
            )),
            events: vec![egui::Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta,
                phase: egui::TouchPhase::Move,
                modifiers,
                source: egui::MouseWheelSource::Wheel,
            }],
            ..Default::default()
        }
    }

    fn total(raw: &RawInput) -> Vec2 {
        raw.events
            .iter()
            .map(|e| match e {
                egui::Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta,
                    ..
                } => {
                    assert!(delta.length() < 8.0, "eased by egui: {delta:?}");
                    *delta
                }
                other => panic!("{other:?}"),
            })
            .fold(Vec2::ZERO, |a, b| a + b)
    }

    #[test]
    fn a_notch_becomes_qts_pixels_at_once() {
        let h = Habits::default();
        let mut raw = wheel(Vec2::new(0.0, -1.0), Modifiers::NONE);
        h.rewrite_wheel(&mut raw);
        assert_eq!(total(&raw).y.round(), -h.notch());
        assert_eq!(
            h.notch(),
            3.0 * qt_single_step(REFERENCE_VIEWPORT, REFERENCE_ROW)
        );
    }

    #[test]
    fn shift_and_ctrl_wheel_page_down() {
        let h = Habits::default();
        for m in [Modifiers::SHIFT, Modifiers::COMMAND] {
            let mut raw = wheel(Vec2::new(0.0, -1.0), m);
            h.rewrite_wheel(&mut raw);
            assert_eq!(total(&raw).y.round(), -500.0, "{m:?}");
            assert!(raw.events.iter().all(|e| matches!(e,
                egui::Event::MouseWheel { modifiers, .. } if !modifiers.shift && !modifiers.command)));
        }
    }

    #[test]
    fn alt_wheel_and_trackpads_pass_through() {
        let h = Habits::default();
        let mut raw = wheel(Vec2::new(0.0, -1.0), Modifiers::ALT);
        let before = raw.events.clone();
        h.rewrite_wheel(&mut raw);
        assert_eq!(raw.events, before);
        let mut raw = RawInput {
            events: vec![egui::Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -3.5),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Unknown,
            }],
            ..Default::default()
        };
        let before = raw.events.clone();
        h.rewrite_wheel(&mut raw);
        assert_eq!(raw.events, before);
    }

    /// A press that moves less than Qt's drag distance, or is held still for
    /// seconds, is still a click when let go, as in Qt.
    #[test]
    fn a_held_or_wobbly_press_is_still_a_click() {
        for (wobble, held) in [
            (egui::vec2(8.0, 0.0), 0.1),
            (egui::vec2(5.0, 5.0), 0.1),
            (egui::vec2(0.0, 0.0), 2.0),
        ] {
            let ctx = egui::Context::default();
            Habits::default().apply(&ctx);
            let at = egui::pos2(50.0, 20.0);
            let mut clicked = false;
            let mut frame = |events: Vec<Event>, time: f64| {
                let raw = RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(400.0, 200.0),
                    )),
                    events,
                    time: Some(time),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(raw, |ui| {
                    let r = ui.add_sized(
                        [300.0, 40.0],
                        egui::Button::new("row").sense(egui::Sense::click_and_drag()),
                    );
                    clicked |= r.clicked();
                });
                out.textures_delta.clear();
            };
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(at)], 0.0);
            frame(vec![button(at, true)], 0.1);
            frame(
                vec![egui::Event::PointerMoved(at + wobble)],
                0.1 + held / 2.0,
            );
            frame(vec![button(at + wobble, false)], 0.1 + held);
            assert!(clicked, "wobble {wobble:?}, held {held} s");
        }
    }

    /// A list of `rows` rows `row_height` tall in a 600 px view, scrolled by
    /// one notch through the window's habits: the points it moved.
    fn notch_in_list(row_height: f32, factor: f32, notches: f32, modifiers: Modifiers) -> f32 {
        let ctx = egui::Context::default();
        let habits = Habits::default();
        habits.apply(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 600.0));
        let run = |events: Vec<Event>| -> f32 {
            let mut offset = 0.0;
            let mut raw = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let notches = habits.rewrite_wheel(&mut raw);
            caspar_common::wheel::mark_notches(&ctx, notches);
            let mut output = ctx.run_ui(raw, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let out = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .animated(false)
                    .wheel_scroll_multiplier(caspar_common::wheel::multiplier(ui.ctx(), factor))
                    .show_rows_qt(ui, row_height, 500, |ui, range| {
                        for row in range {
                            ui.add_sized(
                                [200.0, row_height],
                                egui::Label::new(format!("row {row}")),
                            );
                        }
                    });
                offset = out.state.clamped_offset().y;
            });
            output.textures_delta.clear();
            offset
        };
        run(vec![egui::Event::PointerMoved(egui::pos2(100.0, 300.0))]);
        let first = run(vec![egui::Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: Vec2::new(0.0, -notches),
            phase: egui::TouchPhase::Move,
            modifiers,
            source: egui::MouseWheelSource::Wheel,
        }]);
        // Qt moves at once: one more frame moves nothing further.
        let settled = run(Vec::new());
        assert_eq!(first, settled, "eased over frames");
        settled
    }

    /// Item 282, per list: rows per notch as Qt's `scrollByDelta` gives them
    /// in a 600 px view, wheelScrollLines 3.
    #[test]
    fn each_list_scrolls_a_notch_as_qt() {
        use caspar_common::wheel::{list_factor, per_item_factor};
        // (list, row height, factor, Qt's pixels for one notch)
        let lists = [
            ("rundown", 36.0, list_factor(36.0), 3.0 * 35.0),
            ("rundown, compact view", 21.0, list_factor(21.0), 3.0 * 20.0),
            ("Library media", 19.0, list_factor(19.0), 3.0 * 18.0),
            ("Library tools", 17.0, list_factor(17.0), 3.0 * 16.0),
            ("Settings sections", 20.0, per_item_factor(20.0), 3.0 * 20.0),
        ];
        for (name, row, factor, qt) in lists {
            let moved = notch_in_list(row, factor, 1.0, Modifiers::NONE);
            assert!((moved - qt).abs() <= 1.0, "{name}: moved {moved}, Qt {qt}");
            let two = notch_in_list(row, factor, 2.0, Modifiers::NONE);
            assert!((two - 2.0 * qt).abs() <= 2.0, "{name}: two notches {two}");
        }
    }

    /// A touchpad's pixels move a list by the pixels, whatever its rows
    /// (Qt scrolls `pixelDelta` as it is): no list factor.
    #[test]
    fn touchpad_pixels_are_not_scaled_per_list() {
        let ctx = egui::Context::default();
        let habits = Habits::default();
        let mut raw = RawInput {
            events: vec![egui::Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -5.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Unknown,
            }],
            ..Default::default()
        };
        assert!(!habits.rewrite_wheel(&mut raw));
        caspar_common::wheel::mark_notches(&ctx, false);
        assert_eq!(
            caspar_common::wheel::multiplier(&ctx, 0.5),
            Vec2::splat(1.0)
        );
        caspar_common::wheel::mark_notches(&ctx, true);
        assert_eq!(
            caspar_common::wheel::multiplier(&ctx, 0.5),
            Vec2::splat(0.5)
        );
    }

    /// Shift with a fraction of a notch (a high-resolution wheel) pages in
    /// proportion, as `scrollByDelta` does, and never more than a page.
    #[test]
    fn shift_wheel_pages_in_proportion() {
        let moved = notch_in_list(36.0, 1.0, 0.1, Modifiers::SHIFT);
        assert!((moved - 60.0).abs() <= 1.0, "moved {moved}");
        let moved = notch_in_list(36.0, 0.5, 5.0, Modifiers::SHIFT);
        assert!((moved - 600.0).abs() <= 10.0, "moved {moved}");
    }

    /// Shift+wheel pages down (Qt's `pageStep`); egui pages the window.
    // difference: ui/shift-wheel-pages-window-height
    #[test]
    fn shift_wheel_pages_a_list() {
        let moved = notch_in_list(36.0, 1.0, 1.0, Modifiers::SHIFT);
        assert!(moved >= 590.0, "moved {moved}");
    }
}
