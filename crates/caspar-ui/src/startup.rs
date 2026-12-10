//! The startup crash check of `src/Shell/Main.cpp` (`Common/StartupGuard.h`):
//! did the last start finish, and did the last session close?
//!
//! Two markers in the data folder say. `main` reads them before anything
//! else is opened ([`StartupGuard::judge`]), asks for a safe start when the
//! last start never got as far as its window ([`safe_start_box`], shown by
//! [`crate::app::Starting`]), and writes
//! `starting.marker` ([`StartupGuard::begin`]). The window swaps it for
//! `running.marker` once it has been on screen five seconds
//! ([`StartupGuard::started`]), and a normal close removes both
//! ([`StartupGuard::closed`]). The rules themselves are
//! `caspar_common::startup_guard`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use caspar_common::startup_guard::{self, Last, Marker};

/// How long the window is on screen before the start counts as finished
/// (`QTimer::singleShot(5000, ...)`).
pub const STARTED_AFTER: Duration = Duration::from_millis(5000);

/// When the safe start and did-not-close notices go to the status bar
/// (`QTimer::singleShot(1500, ...)`).
pub const NOTICE_AFTER: Duration = Duration::from_millis(1500);

/// The two marker files, and what goes in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupGuard {
    starting: PathBuf,
    running: PathBuf,
    pid: u32,
    build: String,
}

impl StartupGuard {
    /// The markers in `data_folder` (`~/.CasparCG/Client`), which is made
    /// when it is not there (`QDir().mkpath(dataFolder)`).
    pub fn new(data_folder: &Path) -> Self {
        let _ = std::fs::create_dir_all(data_folder);
        Self {
            starting: data_folder.join(startup_guard::starting_name()),
            running: data_folder.join(startup_guard::running_name()),
            pid: std::process::id(),
            build: crate::shell::version::DEV_BUILD_ID.to_string(),
        }
    }

    /// Another process id and build, for tests.
    pub fn with_identity(mut self, pid: u32, build: &str) -> Self {
        self.pid = pid;
        self.build = build.to_string();
        self
    }

    /// The marker written while starting.
    pub fn starting_path(&self) -> &Path {
        &self.starting
    }

    /// The marker written once running.
    pub fn running_path(&self) -> &Path {
        &self.running
    }

    /// `StartupGuard::judge` over the markers on disk. `alive` says whether
    /// another process with that id is running the client now; this
    /// process's own id never counts as alive.
    pub fn judge(&self, alive: impl Fn(u32) -> bool) -> Last {
        let own = self.pid;
        startup_guard::judge(
            &read_marker(&self.starting),
            &read_marker(&self.running),
            |pid| pid != own && alive(pid),
        )
    }

    /// Before the database and the window: the running marker goes and the
    /// starting marker is written.
    pub fn begin(&self) {
        let _ = std::fs::remove_file(&self.running);
        self.write_marker(&self.starting);
    }

    /// The window has been on screen [`STARTED_AFTER`]: from now on a marker
    /// left behind means the session did not close normally.
    pub fn started(&self) {
        let _ = std::fs::remove_file(&self.starting);
        self.write_marker(&self.running);
    }

    /// Closed normally.
    pub fn closed(&self) {
        let _ = std::fs::remove_file(&self.starting);
        let _ = std::fs::remove_file(&self.running);
    }

    /// `writeMarker`: nothing is said when the file cannot be written.
    fn write_marker(&self, path: &Path) {
        let now = chrono::Local::now().naive_local();
        let text = startup_guard::marker_text(self.pid, Some(now), &self.build);
        let _ = std::fs::write(path, text);
    }
}

/// `readMarker`: a marker that cannot be opened is not there. The client
/// writes them in ASCII; a damaged one decodes lossily (Qt gives one U+FFFD
/// per bad byte, which only changes the `build` text of a marker that is
/// already junk).
fn read_marker(path: &Path) -> Marker {
    match std::fs::read(path) {
        Ok(bytes) => startup_guard::parse_marker(&String::from_utf8_lossy(&bytes)),
        Err(_) => Marker::default(),
    }
}

/// The question's informative text.
pub fn safe_start_question() -> String {
    format!(
        "Start safely? A safe start leaves off:\n\n- {}\n\nNo setting is changed, and the next start is a \
         normal one. Holding Shift while the client starts asks for a safe start too.",
        startup_guard::safe_start_skips().join("\n- ")
    )
}

/// The status bar line of a safe start, shown for 30 seconds.
pub fn safe_start_notice() -> String {
    format!(
        "SAFE START: {} are off. Start the client normally to have them back.",
        startup_guard::safe_start_skips().join(", ")
    )
}

/// The status bar line after a session that did not close, shown for 20
/// seconds.
pub const DID_NOT_CLOSE_NOTICE: &str = "The client did not close normally last time. Help > Collect a Bug Report includes what Windows recorded about it.";

/// The warning `main` logs for a safe start.
pub fn safe_start_log_line() -> String {
    format!(
        "Safe start: {} are off",
        startup_guard::safe_start_skips().join(", ")
    )
}

/// The text of `main`'s question.
pub const QUESTION_TEXT: &str = "The client did not finish starting last time.";

/// The index of "Safe Start" among the question's buttons.
pub const SAFE_START_BUTTON: usize = 0;

/// The window's size before the question has laid itself out: the C++ box
/// on a 96 dpi screen (443 x 252).
pub const QUESTION_SIZE: eframe::egui::Vec2 = eframe::egui::vec2(443.0, 252.0);

/// The box's background. It comes before `loadStyleSheets`, so the C++ box
/// is the plain Fusion style: its palette's window colour, with black text.
pub const QUESTION_FILL: eframe::egui::Color32 = eframe::egui::Color32::from_rgb(0xef, 0xef, 0xef);

/// The `QMessageBox` of `main`: a warning with "Safe Start" (the default)
/// and "Start Normally" (Esc, or closing the box).
pub fn safe_start_box() -> caspar_common::dialog::MessageBox {
    use caspar_common::button_box::{ButtonRole, Icon, MessageSpec};
    let mut spec = MessageSpec::new(crate::shell::APPLICATION_NAME)
        .icon(Icon::Warning)
        .text(QUESTION_TEXT)
        .informative(safe_start_question());
    let safe = spec.add_button("Safe Start", ButtonRole::Accept);
    spec.add_button("Start Normally", ButtonRole::Reject);
    spec.default = Some(safe);
    caspar_common::dialog::MessageBox::new(spec)
}

/// Fusion's light look for the question: the client's own theme is not
/// loaded yet, as the C++ style sheet is not.
pub fn style_question(ctx: &eframe::egui::Context) {
    use eframe::egui;
    if ctx.global_style().visuals.panel_fill == QUESTION_FILL {
        return;
    }
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = QUESTION_FILL;
    visuals.window_fill = QUESTION_FILL;
    visuals.override_text_color = Some(egui::Color32::BLACK);
    // Fusion's push buttons, measured off the C++ box: a grey frame over a
    // near-white face; the default button's frame is the highlight blue.
    let frame = egui::Stroke::new(1.0, egui::Color32::from_gray(171));
    let face = egui::Color32::from_gray(246);
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
    ] {
        widget.bg_fill = face;
        widget.weak_bg_fill = face;
        widget.bg_stroke = frame;
        widget.corner_radius = egui::CornerRadius::same(2);
        widget.expansion = 0.0;
    }
    visuals.widgets.hovered.weak_bg_fill = egui::Color32::from_gray(250);
    visuals.widgets.active.weak_bg_fill = egui::Color32::from_gray(225);
    visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(38, 112, 158));
    ctx.options_mut(|o| o.theme_preference = egui::ThemePreference::Light);
    ctx.set_visuals_of(egui::Theme::Light, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Dark, visuals);
    ctx.set_fonts(crate::theme::fonts());
    ctx.all_styles_mut(|style| {
        // QApplication's default font: 9 pt, 12 px at 96 dpi.
        for font in style.text_styles.values_mut() {
            font.size = 12.0;
        }
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "caspar-startup-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_start_that_never_finished_offers_a_safe_start() {
        let dir = folder();
        let first = StartupGuard::new(&dir).with_identity(100, "321");
        assert_eq!(first.judge(|_| false), Last::Clean);
        first.begin();
        let text = std::fs::read_to_string(first.starting_path()).unwrap();
        assert!(text.starts_with("pid=100\nwhen="), "{text}");
        assert!(text.ends_with("\nbuild=321\n"), "{text}");

        // The process died before its window: the next start sees it.
        let second = StartupGuard::new(&dir).with_identity(200, "321");
        assert_eq!(second.judge(|_| false), Last::StartFailed);
        // Unless that process is still running (a second client).
        assert_eq!(second.judge(|pid| pid == 100), Last::Clean);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_session_that_did_not_close_is_reported_and_a_closed_one_is_clean() {
        let dir = folder();
        let guard = StartupGuard::new(&dir).with_identity(100, "321");
        guard.begin();
        guard.started();
        assert!(!guard.starting_path().exists());
        assert!(guard.running_path().exists());

        let next = StartupGuard::new(&dir).with_identity(200, "321");
        assert_eq!(next.judge(|_| false), Last::DidNotClose);
        // This process's own id is never another client.
        let same = StartupGuard::new(&dir).with_identity(100, "321");
        assert_eq!(same.judge(|_| true), Last::DidNotClose);

        guard.closed();
        assert!(!guard.running_path().exists());
        assert_eq!(next.judge(|_| false), Last::Clean);

        // begin() clears a running marker left behind.
        guard.started();
        next.begin();
        assert!(!next.running_path().exists());
        assert!(next.starting_path().exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_question_is_main_cpp_s_box() {
        use caspar_common::button_box::{ButtonRole, Icon};
        let question = safe_start_box();
        let spec = &question.spec;
        assert_eq!(spec.title, "CasparCG Client");
        assert_eq!(spec.icon, Icon::Warning);
        assert_eq!(spec.text, QUESTION_TEXT);
        assert_eq!(spec.informative, safe_start_question());
        let names: Vec<&str> = spec.buttons.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(names, ["Safe Start", "Start Normally"]);
        assert_eq!(spec.buttons[SAFE_START_BUTTON].role, ButtonRole::Accept);
        assert_eq!(spec.default, Some(SAFE_START_BUTTON));
        // Esc and the window's close button: the reject button.
        assert_eq!(question.escape_answer().map(|a| a.index), Some(1));
    }

    #[test]
    fn texts_are_the_originals() {
        assert!(safe_start_question().starts_with(
            "Start safely? A safe start leaves off:\n\n- the offer to recover auto-saved rundowns"
        ));
        assert!(safe_start_notice().starts_with("SAFE START: the offer to recover"));
        assert!(safe_start_notice().ends_with(
            ", the HTML template preview are off. Start the client normally to have them back."
        ));
        assert!(safe_start_log_line().starts_with("Safe start: the offer"));
    }
}
