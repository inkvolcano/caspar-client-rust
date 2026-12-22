//! The main window's own state and rules, apart from drawing: the title, the
//! preview and lock borders, the hotkey toggles, the panic double-Esc and what
//! each menu command does to the shell.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::appearance::Appearance;
use crate::color::Rgba;
use crate::config::Config;
use crate::menu::Command;
use crate::theme::{self, Theme};

/// `Version.h`: the version this build calls itself everywhere (title, About,
/// `--version`, the updater, the relay check-in, the startup markers).
///
/// The numbers continue the C++ client's, so the updater orders C++ and Rust
/// builds in one sequence: `DEV_BUILD_ID` counts on from the C++ client's
/// (321 when the port was made) and a C++ venue is only offered a Rust build
/// numbered above the one it runs. Each release takes the next free number,
/// whichever client it is; see docs/releasing.md. The release workflow and
/// caspar-client's build script read these lines as text, so keep each on one
/// line as `pub const NAME: type = value;`.
pub mod version {
    /// Major version.
    pub const MAJOR: u32 = 2;
    /// Minor version.
    pub const MINOR: u32 = 3;
    /// Revision.
    pub const REVISION: u32 = 1;
    /// The build number.
    pub const DEV_BUILD_ID: &str = "323";
    /// The database schema version.
    pub const DATABASE_VERSION: &str = "262";
    /// The last build of the C++ client when this port took over its numbers.
    /// Rust builds are numbered above it, so C++ venues are offered them.
    pub const LAST_CPP_BUILD: u32 = 321;
    /// `BUILD_VERSION`: the commit, `git rev-parse --short=10`, or "N/A".
    pub const BUILD_VERSION: &str = env!("CASPAR_GIT_VERSION");
    /// `BUILD_TIMESTAMP`: the commit's date (`git log --format=%ai`), or "".
    pub const BUILD_TIMESTAMP: &str = env!("CASPAR_GIT_TIMESTAMP");

    /// `QCoreApplication::applicationVersion()`, as `Main.cpp` sets it:
    /// `"2.3.1.<commit>"`. `--version` prints it after the application name.
    pub fn application_version() -> String {
        format!("{MAJOR}.{MINOR}.{REVISION}.{BUILD_VERSION}")
    }
}

/// Put after the version in the window title so the Rust client can be told
/// from the C++ one at a glance, now that the two look the same.
pub const RUST_TITLE_MARK: &str = " - RUST";

/// The window title's first part (`MainWindow.ui` `windowTitle`).
pub const APPLICATION_NAME: &str = "CasparCG Client";

/// `MainWindow` constructor: "CasparCG Client v2.3.1 build 323", then
/// [`RUST_TITLE_MARK`] (not in the C++), and " - SAFE START" after it in a
/// safe start.
pub fn window_title(safe_start: bool) -> String {
    let mut title = format!(
        "{APPLICATION_NAME} v{}.{}.{} build {}",
        version::MAJOR,
        version::MINOR,
        version::REVISION,
        version::DEV_BUILD_ID
    );
    title.push_str(RUST_TITLE_MARK);
    if safe_start {
        title.push_str(" - SAFE START");
    }
    title
}

/// `StatusbarEvent`'s default timeout: a message with none given stays three
/// seconds.
pub const DEFAULT_STATUS_TIMEOUT_MS: u64 = 3000;

/// A status bar message (`StatusbarEvent`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusMessage {
    /// The text.
    pub text: String,
    /// How long it stays; `None` until replaced.
    pub timeout: Option<Duration>,
    /// Drawn as a warning.
    pub important: bool,
}

impl StatusMessage {
    /// `StatusbarEvent(message)`: up for the default three seconds.
    pub fn new(text: impl Into<String>) -> Self {
        Self::timed(text, DEFAULT_STATUS_TIMEOUT_MS)
    }

    /// `StatusbarEvent(message, 0)`: up until the next message replaces it.
    pub fn sticky(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            timeout: None,
            important: false,
        }
    }

    /// A message with the timeout a `StatusbarEvent` carries: 0 or less stays
    /// until replaced.
    pub fn with_timeout_ms(text: impl Into<String>, ms: i64) -> Self {
        if ms > 0 {
            Self::timed(text, ms as u64)
        } else {
            Self::sticky(text)
        }
    }

    /// A message that goes after `ms` milliseconds.
    pub fn timed(text: impl Into<String>, ms: u64) -> Self {
        Self {
            text: text.into(),
            timeout: Some(Duration::from_millis(ms)),
            important: false,
        }
    }

    /// Drawn as a warning.
    pub fn important(mut self) -> Self {
        self.important = true;
        self
    }
}

/// What the window must do after a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Nothing.
    None,
    /// Close the window.
    Quit,
    /// Go in or out of full screen.
    ToggleFullscreen,
    /// Build the panel layout again.
    RebuildLayout,
    /// Apply the theme and fonts again.
    Restyle,
    /// Open Settings.
    ShowSettings,
    /// Open About.
    ShowAbout,
}

/// A server and its channels, as the panic clear sees them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanicTarget {
    /// The server's name.
    pub name: String,
    /// Whether it is connected.
    pub connected: bool,
    /// How many channels it has.
    pub channels: i32,
}

/// Whether a lock list (`Shell::locked`) holds `channel` for `server` or for
/// every server ("All").
pub fn locked_in(locked: &BTreeMap<i32, Vec<String>>, server: &str, channel: i32) -> bool {
    locked
        .get(&channel)
        .is_some_and(|by| by.iter().any(|s| s == server || s == "All"))
}

/// The window's own state: settings, appearance, modes, locks and status messages (`MainWindow`).
pub struct Shell {
    /// The settings.
    pub config: Config,
    /// Settings > Appearance.
    pub appearance: Appearance,
    /// The theme.
    pub theme: Theme,
    /// The font size in pixels.
    pub font_px: f32,
    /// This start is a safe start.
    pub safe_start: bool,
    /// Show a border around preview items.
    pub show_preview_border: bool,
    /// PVW mode is on.
    pub preview_mode: bool,
    /// The preview modifier key is held.
    pub preview_modifier_held: bool,
    /// STEP mode is on.
    pub autostep: bool,
    /// Ticked state of the checkable menu entries.
    pub checked: BTreeSet<Command>,
    /// Locked channels: channel -> servers ("All" for a lock on every server).
    pub locked: BTreeMap<i32, Vec<String>>,
    /// Commands for the parts of the client that are not ported yet.
    pub queued: Vec<Command>,
    /// Status bar messages, oldest first.
    pub status: Vec<StatusMessage>,
    /// `QMessageBox::information` boxes to show, oldest first: (title, text).
    pub notices: Vec<(String, String)>,
    panic_armed_at: Option<u64>,
}

impl Shell {
    /// A shell over `config`.
    pub fn new(config: Config, safe_start: bool) -> Self {
        let mut shell = Self {
            appearance: Appearance::load(&config),
            theme: Theme::from_config(config.get("Theme")),
            font_px: theme::font_size(config.get("FontSize")),
            show_preview_border: {
                let v = config.get("ShowPreviewBorder");
                v.is_empty() || v == "true"
            },
            config,
            safe_start,
            preview_mode: false,
            preview_modifier_held: false,
            autostep: false,
            checked: BTreeSet::new(),
            locked: BTreeMap::new(),
            queued: Vec::new(),
            status: Vec::new(),
            notices: Vec::new(),
            panic_armed_at: None,
        };
        if shell.config.get("SimpleMode") == "true" {
            shell.checked.insert(Command::SimpleMode);
        }
        shell
    }

    /// The window title.
    pub fn title(&self) -> String {
        window_title(self.safe_start)
    }

    /// `AppearanceSettings::load` again, and the font size, after Settings
    /// changed them. The theme is not: the C++ client loads its style sheet
    /// once, at start (`Theme` is one of SettingsDialog's restart keys, and
    /// OK offers to restart), so a changed theme shows after a restart.
    pub fn reload_appearance(&mut self) {
        self.appearance = Appearance::load(&self.config);
        self.font_px = theme::font_size(self.config.get("FontSize"));
        let v = self.config.get("ShowPreviewBorder");
        self.show_preview_border = v.is_empty() || v == "true";
    }

    /// The configured theme, now. Only the window without a database (the
    /// example's own small Settings) switches theme while running.
    pub fn switch_theme(&mut self) {
        self.theme = Theme::from_config(self.config.get("Theme"));
    }

    /// `shouldPreviewRedirect()` (and the Shotbox's `previewRequested()`):
    /// the PVW toggle is on, or the configured preview modifier is held.
    pub fn preview_redirect(&self) -> bool {
        self.preview_mode || self.preview_modifier_held
    }

    /// `updatePreviewBorder`: the colour of the border round the window while
    /// preview mode is on (or its modifier held), if it is drawn.
    pub fn preview_border(&self) -> Option<Rgba> {
        (self.preview_redirect() && self.show_preview_border)
            .then(|| self.appearance.preview_border_color())
    }

    /// `updateLockBorder`: the label over the red border, "🔒 Locked: Ch1, Ch3",
    /// or `None` when nothing is locked.
    pub fn lock_label(&self) -> Option<String> {
        if self.locked.is_empty() {
            return None;
        }
        let parts: Vec<String> = self.locked.keys().map(|ch| format!("Ch{ch}")).collect();
        Some(format!("\u{1f512} Locked: {}", parts.join(", ")))
    }

    /// Whether a checkable menu entry is ticked.
    pub fn is_checked(&self, command: Command) -> bool {
        self.checked.contains(&command)
    }

    pub(crate) fn set_checked(&mut self, command: Command, on: bool) {
        if on {
            self.checked.insert(command);
        } else {
            self.checked.remove(&command);
        }
    }

    /// `PanicDoubleEscMs`, 500 unless set between 200 and 3000.
    pub fn panic_window_ms(&self) -> u64 {
        match qtcompat::to_int(self.config.get("PanicDoubleEscMs")) {
            Some(ms) if (200..=3000).contains(&ms) => ms as u64,
            _ => 500,
        }
    }

    /// Esc with Settings > Hotkeys > double Esc on (`PanicDoubleEsc`).
    pub fn panic_enabled(&self) -> bool {
        self.config.get("PanicDoubleEsc") == "true"
    }

    /// The first Esc of the panic clear was pressed and the second is
    /// awaited (the window may have run out since).
    pub fn panic_is_armed(&self) -> bool {
        self.panic_armed_at.is_some()
    }

    /// `panicClearAll`, at `now_ms`. The first Esc arms it; a second within the
    /// window clears every channel of every connected server that is not
    /// locked. Returns the channels to clear as (server, channel), in the
    /// order of `targets`.
    ///
    /// `is_locked` answers `DeviceManager::isChannelLocked` (per server, on
    /// every server or timed); [`Shell::locked_by_shell`] answers it from the
    /// window's own lock list when there is no device manager.
    pub fn panic(
        &mut self,
        now_ms: u64,
        targets: &[PanicTarget],
        is_locked: &dyn Fn(&str, i32) -> bool,
    ) -> Vec<(String, i32)> {
        let window = self.panic_window_ms();
        let armed = self
            .panic_armed_at
            .filter(|&at| now_ms.saturating_sub(at) <= window);
        let Some(_) = armed else {
            self.panic_armed_at = Some(now_ms);
            self.status.push(StatusMessage::timed(
                "Press Esc again to CLEAR ALL outputs",
                2000,
            ));
            return Vec::new();
        };
        self.panic_armed_at = None;

        let mut kept = Vec::new();
        let mut cleared = Vec::new();
        for target in targets.iter().filter(|t| t.connected) {
            for ch in 1..=target.channels {
                if is_locked(&target.name, ch) {
                    kept.push(format!("{} channel {}", target.name, ch));
                } else {
                    cleared.push((target.name.clone(), ch));
                }
            }
        }
        let text = if kept.is_empty() {
            "PANIC: Cleared all outputs".to_string()
        } else {
            format!(
                "PANIC: Cleared all outputs except the locked {}",
                kept.join(", ")
            )
        };
        self.status
            .push(StatusMessage::timed(text, 5000).important());
        cleared
    }

    /// Whether the window's own lock list holds `channel` for `server` or
    /// for every server ("All"): the locks when no database is open.
    pub fn locked_by_shell(&self, server: &str, channel: i32) -> bool {
        locked_in(&self.locked, server, channel)
    }

    /// Runs a command that belongs to the window; queues the rest.
    pub fn run(&mut self, command: Command) -> Effect {
        use Command::*;
        match command {
            Quit => Effect::Quit,
            ToggleFullscreen => Effect::ToggleFullscreen,
            Settings => Effect::ShowSettings,
            About => Effect::ShowAbout,
            SimpleMode => {
                let on = !self.is_checked(SimpleMode);
                self.set_checked(SimpleMode, on);
                self.config
                    .set("SimpleMode", if on { "true" } else { "false" });
                Effect::RebuildLayout
            }
            CompactView
            | AllowRemoteTriggering
            | LockRundown
            | ArmTimeTriggers
            | DisableCommands
            | SheetCacheBypass => {
                let on = !self.is_checked(command);
                self.set_checked(command, on);
                self.queued.push(command);
                Effect::None
            }
            TogglePreviewMode => {
                let current = self.preview_mode;
                self.preview_mode = !current;
                // QString::arg(bool) takes the int overload: 0 and 1.
                self.status.push(StatusMessage::new(format!(
                    "PVW toggle: {} \u{2192} {}",
                    i32::from(current),
                    i32::from(!current)
                )));
                Effect::None
            }
            ToggleAutostepMode => {
                let current = self.autostep;
                self.autostep = !current;
                self.status.push(StatusMessage::new(format!(
                    "STEP toggle: {} \u{2192} {}",
                    i32::from(current),
                    i32::from(!current)
                )));
                Effect::None
            }
            other => {
                self.queued.push(other);
                Effect::None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell() -> Shell {
        Shell::new(Config::schema_defaults(), false)
    }

    // difference: ui/title-says-rust
    #[test]
    fn title_carries_version_and_build() {
        // The build number is read, not spelled, so raising it is one edit.
        let build = version::DEV_BUILD_ID;
        assert_eq!(
            window_title(false),
            format!("CasparCG Client v2.3.1 build {build} - RUST")
        );
        assert_eq!(
            window_title(true),
            format!("CasparCG Client v2.3.1 build {build} - RUST - SAFE START")
        );
    }

    #[test]
    fn rust_builds_are_numbered_above_the_cpp_ones() {
        let build: u32 = version::DEV_BUILD_ID.parse().unwrap();
        assert!(build > version::LAST_CPP_BUILD);
    }

    #[test]
    fn the_database_version_is_caspar_dbs() {
        assert_eq!(
            version::DATABASE_VERSION,
            caspar_db::DATABASE_VERSION.to_string()
        );
    }

    #[test]
    fn the_crate_version_is_the_client_version() {
        assert_eq!(
            env!("CARGO_PKG_VERSION"),
            format!(
                "{}.{}.{}",
                version::MAJOR,
                version::MINOR,
                version::REVISION
            )
        );
    }

    #[test]
    fn application_version_ends_with_the_commit() {
        let v = version::application_version();
        assert_eq!(v, format!("2.3.1.{}", version::BUILD_VERSION));
        assert!(!version::BUILD_VERSION.is_empty());
    }

    #[test]
    fn preview_border_follows_mode_modifier_and_setting() {
        let mut s = shell();
        assert_eq!(s.preview_border(), None);
        s.preview_modifier_held = true;
        assert_eq!(s.preview_border(), Some(Rgba::new(230, 200, 40, 220)));
        s.show_preview_border = false;
        assert_eq!(s.preview_border(), None);
    }

    #[test]
    fn an_unset_preview_border_setting_means_on() {
        let s = Shell::new(Config::new(), false);
        assert!(s.show_preview_border);
    }

    #[test]
    fn lock_label_lists_channels_in_order() {
        let mut s = shell();
        assert_eq!(s.lock_label(), None);
        s.locked.insert(3, vec!["Studio A".into()]);
        s.locked.insert(1, vec!["All".into()]);
        assert_eq!(
            s.lock_label().as_deref(),
            Some("\u{1f512} Locked: Ch1, Ch3")
        );
    }

    #[test]
    fn preview_toggle_reports_like_the_cpp() {
        let mut s = shell();
        s.run(Command::TogglePreviewMode);
        assert!(s.preview_mode);
        assert_eq!(
            s.status.last().map(|m| m.text.as_str()),
            Some("PVW toggle: 0 \u{2192} 1")
        );
        s.run(Command::ToggleAutostepMode);
        assert_eq!(
            s.status.last().map(|m| m.text.as_str()),
            Some("STEP toggle: 0 \u{2192} 1")
        );
        // StatusbarEvent's default: both go after three seconds, as in the
        // original, rather than staying until the next message.
        assert!(s
            .status
            .iter()
            .all(|m| m.timeout == Some(Duration::from_millis(3000)) && !m.important));
    }

    #[test]
    fn a_message_without_a_timeout_stays_three_seconds() {
        assert_eq!(
            StatusMessage::new("Opening rundown...").timeout,
            Some(Duration::from_millis(DEFAULT_STATUS_TIMEOUT_MS))
        );
        assert_eq!(StatusMessage::with_timeout_ms("x", 0).timeout, None);
        assert_eq!(StatusMessage::with_timeout_ms("x", -1).timeout, None);
        assert_eq!(
            StatusMessage::with_timeout_ms("x", 4000).timeout,
            Some(Duration::from_millis(4000))
        );
    }

    #[test]
    fn simple_mode_is_stored_and_rebuilds() {
        let mut s = shell();
        assert_eq!(s.run(Command::SimpleMode), Effect::RebuildLayout);
        assert_eq!(s.config.get("SimpleMode"), "true");
        assert_eq!(s.run(Command::SimpleMode), Effect::RebuildLayout);
        assert_eq!(s.config.get("SimpleMode"), "false");
    }

    // difference: ui/window-follows-database-after-ok
    #[test]
    fn reload_appearance_takes_font_and_border_from_the_configuration() {
        let mut s = shell();
        assert_eq!(s.theme, Theme::Flat);
        s.config.set("Theme", "Light");
        s.config.set("FontSize", "16");
        s.config.set("ShowPreviewBorder", "false");
        s.reload_appearance();
        assert_eq!(s.font_px, 16.0);
        assert!(!s.show_preview_border);
        // The theme is read when the client starts (SettingsDialog's
        // restartKeys).
        assert_eq!(s.theme, Theme::Flat);
        s.switch_theme();
        assert_eq!(s.theme, Theme::Light);
    }

    #[test]
    fn panic_window_is_clamped() {
        let mut s = shell();
        assert_eq!(s.panic_window_ms(), 500);
        s.config.set("PanicDoubleEscMs", "1500");
        assert_eq!(s.panic_window_ms(), 1500);
        s.config.set("PanicDoubleEscMs", "100");
        assert_eq!(s.panic_window_ms(), 500);
    }

    fn targets() -> Vec<PanicTarget> {
        vec![
            PanicTarget {
                name: "A".into(),
                connected: true,
                channels: 2,
            },
            PanicTarget {
                name: "B".into(),
                connected: false,
                channels: 2,
            },
        ]
    }

    #[test]
    fn panic_needs_two_presses_inside_the_window() {
        let mut s = shell();
        let unlocked = |_: &str, _: i32| false;
        assert!(s.panic(1000, &targets(), &unlocked).is_empty());
        assert_eq!(
            s.status.last().map(|m| m.text.as_str()),
            Some("Press Esc again to CLEAR ALL outputs")
        );
        // Too late: arms again instead.
        assert!(s.panic(1600, &targets(), &unlocked).is_empty());
        assert_eq!(
            s.panic(1900, &targets(), &unlocked),
            vec![("A".to_string(), 1), ("A".to_string(), 2)]
        );
        assert_eq!(
            s.status.last().map(|m| m.text.as_str()),
            Some("PANIC: Cleared all outputs")
        );
    }

    #[test]
    fn panic_leaves_locked_channels() {
        let mut s = shell();
        s.locked.insert(2, vec!["A".into()]);
        let lists = s.locked.clone();
        let locked = |server: &str, ch: i32| locked_in(&lists, server, ch);
        s.panic(0, &targets(), &locked);
        assert_eq!(
            s.panic(100, &targets(), &locked),
            vec![("A".to_string(), 1)]
        );
        assert_eq!(
            s.status.last().map(|m| m.text.as_str()),
            Some("PANIC: Cleared all outputs except the locked A channel 2")
        );
    }

    #[test]
    fn commands_for_other_parts_are_queued() {
        let mut s = shell();
        assert_eq!(s.run(Command::Play), Effect::None);
        assert_eq!(s.queued, [Command::Play]);
        assert_eq!(s.run(Command::Quit), Effect::Quit);
    }
}
