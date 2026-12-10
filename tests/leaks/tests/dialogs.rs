//! Every dialog and tool window the menus open, opened and closed with its
//! own button a thousand times in the real window: Settings, Find and
//! Replace, Check Before Going Live, Presenter View, Export As-Run Log, Open
//! Rundown from repository, Help, What's New, Show Log, Check for Updates
//! and About. The textures egui hands the renderer must come back to what
//! they were, as must the heap, threads and descriptors.
//!
//! Left out: Collect a Bug Report (writes a folder to the desktop each
//! time; it is a one-off) and Rundown Versions (needs a saved rundown; its
//! window is the same kind as Check Before Going Live).

use caspar_leaks::window::Window;
use caspar_leaks::{cycle, cycles, Limits, Scenario};
use caspar_ui::menu::Command;

/// How a dialog is closed.
#[derive(Clone, Copy)]
enum Close {
    /// Its button with this text.
    Button(&'static str),
    /// The close box of its title bar.
    TitleBar,
}

/// (menu entry, a text only the dialog paints, how it closes)
const DIALOGS: &[(Command, &str, Close)] = &[
    (
        Command::Settings,
        "Reset Section to Defaults...",
        Close::Button("Cancel"),
    ),
    (Command::FindAndReplace, "Find and Replace", Close::TitleBar),
    (
        Command::CheckBeforeGoingLive,
        "Check Before Going Live",
        Close::TitleBar,
    ),
    (
        Command::PresenterViewOnChannel,
        "Presenter View On A Channel",
        Close::Button("Close"),
    ),
    (
        Command::ExportAsRunLog,
        "Export As-Run Log",
        Close::Button("OK"),
    ),
    (
        Command::OpenRundownFromRepository,
        "Open Rundown from repository",
        Close::Button("OK"),
    ),
    (
        Command::ViewHelp,
        "Ctrl+H\nFunction: Help",
        Close::Button("OK"),
    ),
    (
        Command::WhatsNew,
        "Don't show on startup",
        Close::Button("OK"),
    ),
    (Command::ShowLog, "Client Log", Close::Button("Close")),
    (
        Command::CheckForUpdates,
        "Nothing has been checked yet.",
        Close::Button("Close"),
    ),
    // Closed by its title bar: in the embedded window the OK row at
    // AboutDialog.ui's y 245 falls under the drawn title (sent to item 400).
    (Command::About, "About", Close::TitleBar),
];

struct Dialogs {
    window: Window,
}

impl Dialogs {
    fn painted(&self, marker: &str) -> bool {
        self.window
            .texts()
            .iter()
            .any(|(text, _)| text == marker || text.contains(marker))
    }
}

impl Scenario for Dialogs {
    fn cycle(&mut self, n: usize) {
        for &(command, marker, close) in DIALOGS {
            self.window.command(command);
            self.window.frames(2);
            assert!(self.painted(marker), "cycle {n}: {command:?} did not open");
            let closed = match close {
                Close::Button(label) => self.window.click_text(label),
                Close::TitleBar => {
                    let title = marker;
                    self.window.close_window(title)
                }
            };
            assert!(closed, "cycle {n}: {command:?} has no way to close");
            self.window.frames(2);
            assert!(
                !self.painted(marker),
                "cycle {n}: {command:?} did not close"
            );
        }
    }

    fn settle(&mut self) -> Option<usize> {
        self.window.frames(2);
        Some(self.window.textures())
    }
}

#[test]
fn opening_and_closing_every_dialog_gives_everything_back() {
    let mut scenario = Dialogs {
        window: Window::open(),
    };
    cycle("shell-dialogs", cycles(), Limits::default(), &mut scenario);
}
