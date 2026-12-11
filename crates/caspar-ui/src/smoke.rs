//! The packaged-build smoke test's hook (`tests/smoke`, work item 118).
//!
//! The release workflows start the installed client headless, with a fake
//! AMCP server, and need it to quit the way an operator quits it, then say
//! what it had open. With `CASPAR_SMOKE_QUIT_FILE` set, the window looks for
//! that file a few times a second; once it is there, one log line says which
//! rundown is open, how many items it has and which servers are connected,
//! and the window closes through the normal close path (as the window's
//! close button would); menu commands the file names (`Save`) run first.
//! `CASPAR_SMOKE_COMMANDS` runs menu commands once the window is up. Without
//! the variables this does nothing and costs
//! nothing: the C++ client has no such hook.

use std::path::PathBuf;
use std::time::Duration;

/// The variable naming the file whose appearance closes the window.
pub const QUIT_FILE_VAR: &str = "CASPAR_SMOKE_QUIT_FILE";

/// The variable naming menu commands to run once the window is up, comma
/// separated, by their [`Command`](crate::menu::Command) names
/// (`ArmTimeTriggers`): for the window soak (`caspar-soak window`), which
/// must arm the time triggers with nobody at the menu.
pub const COMMANDS_VAR: &str = "CASPAR_SMOKE_COMMANDS";

/// The menu commands [`COMMANDS_VAR`] names, in its order; names that are
/// no menu command are logged and left out. Empty when it is unset.
pub fn start_commands_from_env() -> Vec<crate::menu::Command> {
    commands_named(&std::env::var(COMMANDS_VAR).unwrap_or_default())
}

fn commands_named(list: &str) -> Vec<crate::menu::Command> {
    fn walk(entries: &[crate::menu::Entry], out: &mut Vec<crate::menu::Command>) {
        for entry in entries {
            match entry {
                crate::menu::Entry::Action { command, .. } => out.push(*command),
                crate::menu::Entry::Submenu { entries, .. } => walk(entries, out),
                crate::menu::Entry::Separator | crate::menu::Entry::OpenRecent => {}
            }
        }
    }
    let names: Vec<&str> = list
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    if names.is_empty() {
        return Vec::new();
    }
    let mut all = Vec::new();
    for menu in crate::menu::menu_bar() {
        walk(&menu.entries, &mut all);
    }
    names
        .iter()
        .filter_map(|name| {
            let found = all.iter().find(|c| format!("{c:?}") == *name).copied();
            match found {
                Some(_) => log::info!("Smoke test: runs {name} once the window is up"),
                None => log::warn!("Smoke test: no menu command {name}"),
            }
            found
        })
        .collect()
}

/// How often the window looks for the file.
const POLL: Duration = Duration::from_millis(200);

/// The first words of the log line, which `tests/smoke/smoke.py` looks for.
pub const REPORT_PREFIX: &str = "Smoke test: closing";

/// What the window had when it was told to close.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The active rundown's path, "New Rundown" when it has none.
    pub rundown: String,
    /// Items in it, at every level.
    pub items: usize,
    /// Each server: name, connected, version it reported.
    pub servers: Vec<(String, bool, String)>,
}

impl Report {
    /// The log line, e.g. `Smoke test: closing; rundown "/tmp/a.xml" with 3
    /// items; server "Localhost" connected 2.4.0 Stable`.
    pub fn line(&self) -> String {
        let mut line = format!(
            "{REPORT_PREFIX}; rundown {:?} with {} items",
            self.rundown, self.items
        );
        for (name, connected, version) in &self.servers {
            let state = if *connected {
                "connected"
            } else {
                "disconnected"
            };
            line.push_str(&format!("; server {name:?} {state} {version}"));
            line.truncate(line.trim_end().len());
        }
        line
    }
}

/// The hook, when the variable is set.
#[derive(Debug)]
pub struct Smoke {
    quit_file: PathBuf,
    ran_commands: bool,
    closing: bool,
}

impl Smoke {
    /// From the environment; `None` (the normal case) when the variable is
    /// unset or empty.
    pub fn from_env() -> Option<Self> {
        Self::new(std::env::var_os(QUIT_FILE_VAR).map(PathBuf::from))
    }

    fn new(quit_file: Option<PathBuf>) -> Option<Self> {
        let quit_file = quit_file.filter(|p| !p.as_os_str().is_empty())?;
        log::info!("Smoke test: closes when {} appears", quit_file.display());
        Some(Self {
            quit_file,
            ran_commands: false,
            closing: false,
        })
    }

    /// What the window should do now. The first frame after the file
    /// appears: run the menu commands the file names (one per line or comma
    /// separated, such as `Save`), when it names any; the frame after (or
    /// at once, when it names none): close, once. Until the file appears,
    /// asks for a frame again shortly, so an idle window keeps looking.
    pub fn due(&mut self, ctx: &eframe::egui::Context) -> Option<Step> {
        if self.closing {
            return None;
        }
        if self.quit_file.exists() {
            if !self.ran_commands {
                self.ran_commands = true;
                let text = std::fs::read_to_string(&self.quit_file).unwrap_or_default();
                let commands = commands_named(&text.replace(['\n', '\r'], ","));
                if !commands.is_empty() {
                    ctx.request_repaint();
                    return Some(Step::Run(commands));
                }
            }
            self.closing = true;
            return Some(Step::Close);
        }
        ctx.request_repaint_after(POLL);
        None
    }
}

/// What [`Smoke::due`] asks of the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Run these menu commands (the quit file named them), then ask again.
    Run(Vec<crate::menu::Command>),
    /// Log the report and close.
    Close,
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: ui/caspar-smoke-quit-file-closes-window
    #[test]
    fn unset_or_empty_is_off() {
        assert!(Smoke::new(None).is_none());
        assert!(Smoke::new(Some(PathBuf::new())).is_none());
    }

    // difference: ui/caspar-smoke-quit-file-closes-window
    #[test]
    fn due_once_after_the_file_appears() {
        let dir = std::env::temp_dir().join(format!("caspar-smoke-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("quit");
        let _ = std::fs::remove_file(&file);
        let mut smoke = Smoke::new(Some(file.clone())).unwrap();
        let ctx = eframe::egui::Context::default();
        assert_eq!(smoke.due(&ctx), None);
        std::fs::write(&file, b"").unwrap();
        assert_eq!(smoke.due(&ctx), Some(Step::Close));
        assert_eq!(smoke.due(&ctx), None, "only once");
        // A file naming commands runs them first, then closes.
        let mut smoke = Smoke::new(Some(file.clone())).unwrap();
        std::fs::write(&file, b"Save\n").unwrap();
        assert_eq!(
            smoke.due(&ctx),
            Some(Step::Run(vec![crate::menu::Command::Save]))
        );
        assert_eq!(smoke.due(&ctx), Some(Step::Close));
        assert_eq!(smoke.due(&ctx), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // difference: ui/caspar-smoke-quit-file-closes-window
    #[test]
    fn commands_by_their_names() {
        use crate::menu::Command;
        assert_eq!(commands_named(""), Vec::<Command>::new());
        assert_eq!(
            commands_named("ArmTimeTriggers, NoSuchThing,Save"),
            vec![Command::ArmTimeTriggers, Command::Save]
        );
    }

    #[test]
    fn report_line() {
        let report = Report {
            rundown: "/tmp/smoke.xml".into(),
            items: 3,
            servers: vec![
                ("Localhost".into(), true, "2.4.0 Stable".into()),
                ("Spare".into(), false, String::new()),
            ],
        };
        assert_eq!(
            report.line(),
            "Smoke test: closing; rundown \"/tmp/smoke.xml\" with 3 items; \
             server \"Localhost\" connected 2.4.0 Stable; server \"Spare\" disconnected"
        );
    }
}
