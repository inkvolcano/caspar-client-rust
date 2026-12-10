//! A panel that panics does not take the client down.
//!
//! In the C++ client a crash in any widget ends the process, and with it
//! every timer, autoplay chain and server connection. Here each panel is
//! drawn under [`caspar_log::crash::catch`]: a panic is written to the log
//! (a `[C]` entry with the backtrace, and a dump on Windows), the panel shows
//! what went wrong in place of its contents, and the rest of the window, the
//! on-air engine (`caspar-onair`, on its own tokio task) and the server
//! connections (`caspar-amcp`, on the runtime's worker threads) carry on.
//!
//! A panel that panicked is not drawn again until the operator presses
//! *Try again*: its state may be half changed, and a panel that fails on
//! every frame would otherwise panic sixty times a second.
//!
//! The same guard covers the rest of a frame ([`FRAME`]), so a panic in the
//! menus or a dialog skips that frame instead of ending the process.
//!
//! This needs `panic = "unwind"`; the workspace's profiles all use it, and
//! `caspar-client` refuses to build with `abort` (see
//! `docs/panics.md`).

use std::collections::BTreeMap;

use caspar_log::crash::{self, Caught};
use chrono::{DateTime, Local};
use eframe::egui::{self, Color32, RichText, Ui};

/// The key [`PanelGuard`] files a panic outside any panel under.
pub const FRAME: &str = "<window>";

/// The key a panic in a playout pass is filed under: the GPI pulses, OSC
/// triggers, item timers and gateway hand-overs the window runs before and
/// after each frame, and while hidden.
pub const PLAYOUT: &str = "<playout>";

/// A panic a panel hit.
#[derive(Clone, Debug)]
pub struct Crash {
    /// What panicked, and where.
    pub caught: Caught,
    /// When.
    pub at: DateTime<Local>,
    /// How many times this panel has panicked in this run.
    pub times: usize,
}

/// The panels that panicked, by key.
#[derive(Debug, Default)]
pub struct PanelGuard {
    crashed: BTreeMap<String, Crash>,
    counts: BTreeMap<String, usize>,
}

impl PanelGuard {
    /// Nothing has panicked.
    pub fn new() -> Self {
        Self::default()
    }

    /// Draws a panel with `draw`, unless it panicked before and the operator
    /// has not asked for it again. `key` tells panels apart, `name` is what
    /// the operator calls it (`Library`).
    pub fn show(&mut self, ui: &mut Ui, key: &str, name: &str, draw: impl FnOnce(&mut Ui)) {
        if let Some(crash) = self.crashed.get(key) {
            if error_box(ui, name, crash) {
                caspar_log::write(
                    caspar_log::Level::Info,
                    &format!("The {name} panel was started again after an error."),
                );
                self.crashed.remove(key);
                ui.ctx().request_repaint();
            }
            return;
        }
        let context = format!("the {name} panel");
        // A child Ui, so whatever the panel left open when it panicked is
        // dropped with it and the error box starts on a clean layout.
        let result = crash::catch(&context, || {
            ui.scope(draw);
        });
        if let Err(caught) = result {
            self.record(key, caught);
            ui.ctx().request_repaint();
        }
    }

    /// Files a panic under `key`: [`FRAME`] for one outside the panels,
    /// caught by the window around the whole frame.
    pub fn record(&mut self, key: &str, caught: Caught) {
        // `Application::notify`'s line for an exception out of an event
        // handler, the original's counterpart of a panic caught here. The
        // full report (place, backtrace) is the crash line before it.
        log::error!("Exception thrown: {}", caught.message);
        let times = self.counts.entry(key.to_string()).or_default();
        *times += 1;
        self.crashed.insert(
            key.to_string(),
            Crash {
                caught,
                at: Local::now(),
                times: *times,
            },
        );
    }

    /// The panic a panel hit, while it is showing the error.
    pub fn crash(&self, key: &str) -> Option<&Crash> {
        self.crashed.get(key)
    }

    /// Every panel showing an error.
    pub fn crashed(&self) -> impl Iterator<Item = (&str, &Crash)> {
        self.crashed.iter().map(|(k, c)| (k.as_str(), c))
    }

    /// Forgets the panic filed under `key` (the operator dismissed it).
    pub fn clear(&mut self, key: &str) {
        self.crashed.remove(key);
    }

    /// A line over the window for a panic outside the panels, with a button
    /// to dismiss it.
    pub fn window_banner(&mut self, ctx: &egui::Context) {
        let mut y = 28.0;
        for key in [FRAME, PLAYOUT] {
            if self.banner(ctx, key, y) {
                y += 36.0;
            }
        }
    }

    /// One banner; whether it is showing.
    fn banner(&mut self, ctx: &egui::Context, key: &str, y: f32) -> bool {
        let Some(crash) = self.crashed.get(key) else {
            return false;
        };
        let text = if key == PLAYOUT {
            playout_banner_text(crash)
        } else {
            banner_text(crash)
        };
        let mut dismiss = false;
        egui::Area::new(egui::Id::unique(("panel-guard-banner", key)))
            .anchor(egui::Align2::CENTER_TOP, [0.0, y])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(Color32::from_rgb(120, 30, 30))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(text).color(Color32::WHITE));
                            dismiss = ui.button("Dismiss").clicked();
                        });
                    });
            });
        if dismiss {
            self.clear(key);
        }
        true
    }
}

/// The banner's text for a panic in a playout pass: unlike a skipped frame,
/// what the rest of that pass would have played (other tabs' GPI pulses,
/// due timers) did not go out.
pub fn playout_banner_text(crash: &Crash) -> String {
    format!(
        "Playout hit an error at {} and skipped one pass; the error is in the client log. {}",
        crash.at.format("%H:%M:%S"),
        crash.caught
    )
}

/// The banner's text for a panic outside the panels.
pub fn banner_text(crash: &Crash) -> String {
    format!(
        "The window hit an error at {} and skipped a frame. Playout carries on. {}",
        crash.at.format("%H:%M:%S"),
        crash.caught
    )
}

/// The lines the error box shows for a panel.
pub fn error_lines(name: &str, crash: &Crash) -> [String; 3] {
    let again = if crash.times > 1 {
        format!(" ({} times)", crash.times)
    } else {
        String::new()
    };
    [
        format!(
            "The {name} panel stopped after an error at {}{again}.",
            crash.at.format("%H:%M:%S")
        ),
        "Playout, timers and server connections carry on. The error is in the client log."
            .to_string(),
        crash.caught.to_string(),
    ]
}

/// Draws the error in place of a panel; true when *Try again* was pressed.
fn error_box(ui: &mut Ui, name: &str, crash: &Crash) -> bool {
    let [what, carry_on, detail] = error_lines(name, crash);
    let mut again = false;
    egui::Frame::group(ui.style())
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(200, 60, 60)))
        .show(ui, |ui| {
            ui.label(
                RichText::new(what)
                    .strong()
                    .color(Color32::from_rgb(230, 90, 90)),
            );
            ui.label(carry_on);
            ui.label(RichText::new(detail).small().monospace().weak());
            again = ui.button("Try again").clicked();
        });
    again
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(ctx: &egui::Context, f: impl FnMut(&mut Ui)) {
        let mut f = f;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| f(ui));
        output.textures_delta.clear();
    }

    #[test]
    fn a_panel_that_panics_shows_an_error_and_others_go_on() {
        let ctx = egui::Context::default();
        let mut guard = PanelGuard::new();
        let mut drawn = 0;
        for frame in 0..4 {
            run(&ctx, |ui| {
                guard.show(ui, "Library", "Library", |_| {
                    if frame == 1 {
                        panic!("injected");
                    }
                });
                guard.show(ui, "Clock", "Clock", |_| drawn += 1);
            });
        }
        assert_eq!(drawn, 4);
        let crash = guard.crash("Library").expect("the panic is filed");
        assert_eq!(crash.caught.message, "injected");
        assert_eq!(crash.times, 1);
        assert!(guard.crash("Clock").is_none());
        let [what, carry_on, detail] = error_lines("Library", crash);
        assert!(what.starts_with("The Library panel stopped after an error at "));
        assert!(carry_on.starts_with("Playout, timers and server connections carry on."));
        assert!(detail.starts_with("injected"));
    }

    #[test]
    fn try_again_draws_the_panel_again() {
        let ctx = egui::Context::default();
        let mut guard = PanelGuard::new();
        run(&ctx, |ui| guard.show(ui, "x", "X", |_| panic!("once")));
        assert!(guard.crash("x").is_some());
        guard.clear("x");
        let mut drawn = false;
        run(&ctx, |ui| guard.show(ui, "x", "X", |_| drawn = true));
        assert!(drawn);
        run(&ctx, |ui| guard.show(ui, "x", "X", |_| panic!("twice")));
        assert_eq!(guard.crash("x").unwrap().times, 2);
        assert!(error_lines("X", guard.crash("x").unwrap())[0].contains("(2 times)"));
    }

    // difference: ui/exception-thrown-after-panic-report
    #[test]
    fn a_frame_that_panics_is_filed_under_the_window() {
        let mut guard = PanelGuard::new();
        let caught = crash::catch("the window", || panic!("menu")).unwrap_err();
        caspar_log::capture::start();
        guard.record(FRAME, caught);
        // `Application::notify`'s line.
        assert_eq!(caspar_log::capture::taken(), ["[C] Exception thrown: menu"]);
        let crash = guard.crash(FRAME).unwrap();
        assert!(banner_text(crash).contains("Playout carries on. menu"));
    }

    #[test]
    fn a_playout_pass_that_panics_says_a_pass_was_skipped() {
        let mut guard = PanelGuard::new();
        let caught = crash::catch("the window's playout", || panic!("gpi")).unwrap_err();
        guard.record(PLAYOUT, caught);
        assert!(guard.crash(FRAME).is_none());
        let text = playout_banner_text(guard.crash(PLAYOUT).unwrap());
        assert!(text.contains("skipped one pass"), "{text}");
        assert!(text.ends_with("gpi"), "{text}");
        // Each banner is dismissed on its own.
        guard.clear(PLAYOUT);
        assert!(guard.crash(PLAYOUT).is_none());
    }
}
