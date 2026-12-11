//! "Recover Rundowns": `MainWindow::offerAutoSaveRecovery()`.
//!
//! Recovery copies only survive a launch that did not shut down cleanly, so
//! finding any at startup means the last session ended badly. The shell asks
//! half a second after the window is up and before the What's New dialog,
//! because losing work outranks news - and not in a safe start: the copies
//! stay where they are, for the next normal one.

use std::fs;

use crate::autosave;
use crate::file::Recovered;

/// One recovery copy on offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryEntry {
    /// The copy, in the AutoSave folder.
    pub path: String,
    /// [`autosave::original_path`] of it: the rundown it was made for.
    pub original: Option<String>,
    /// How the prompt names it.
    pub name: String,
}

/// The three answers. Three, because No was doing two jobs: it deleted every
/// copy, and the dialog had not said it would. Deleting is its own button
/// and says so; Escape and the close box keep the files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryChoice {
    /// "Open", the default button: each copy in a new tab, marked unsaved.
    Open,
    /// "Delete": removes the copies for good.
    Delete,
    /// "Not Now", also Escape and the close box: keeps the copies and asks
    /// again at the next start.
    NotNow,
}

/// The buttons, in the order they are added; none takes keyboard focus.
pub const BUTTONS: [(&str, RecoveryChoice); 3] = [
    ("Open", RecoveryChoice::Open),
    ("Delete", RecoveryChoice::Delete),
    ("Not Now", RecoveryChoice::NotNow),
];

/// The prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryOffer {
    /// "Recover Rundowns"
    pub title: &'static str,
    /// The message, naming each rundown.
    pub text: String,
    /// The smaller text under it.
    pub informative: &'static str,
    /// The copies, in the order they are named and opened.
    pub entries: Vec<RecoveryEntry>,
}

impl RecoveryOffer {
    /// The offer to make, or `None` when no recovery copies are waiting.
    pub fn pending(home: &str) -> Option<RecoveryOffer> {
        let pending = autosave::pending(home);
        if pending.is_empty() {
            return None;
        }

        // Name the rundowns rather than counting them: "Recover 2 rundowns?"
        // does not tell an operator whether the one they care about is in
        // there.
        let entries: Vec<RecoveryEntry> = pending
            .into_iter()
            .map(|path| {
                let original = autosave::original_path(&path);
                let name = match original.as_deref() {
                    Some(original) if !original.is_empty() => {
                        qtcompat::file_info::file_name(original).to_string()
                    }
                    _ => format!(
                        "{} (never saved)",
                        qtcompat::file_info::complete_base_name(&path)
                    ),
                };
                RecoveryEntry {
                    path,
                    original,
                    name,
                }
            })
            .collect();

        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        Some(RecoveryOffer {
            title: "Recover Rundowns",
            text: format!(
                "The client did not shut down cleanly. Unsaved changes were auto-saved for:\n\n{}\n\n\
                 Nothing is written to the original files until you save.",
                names.join("\n")
            ),
            informative: "Not Now keeps the copies and asks again at the next start. \
                          Delete removes them for good.",
            entries,
        })
    }

    /// Acts on the answer.
    ///
    /// For [`RecoveryChoice::Open`], `open` is called for each copy in turn:
    /// it makes a new rundown tab (`NewRundownEvent`) and calls
    /// [`RundownFile::open_auto_save_copy`](crate::RundownFile::open_auto_save_copy)
    /// on it with the entry's `path` and `original`, returning what that
    /// returned. Afterwards the copies that are now on screen are removed,
    /// along with any half-written `.part` files: the recovered work is
    /// marked unsaved, so they have done their job, and leaving them would
    /// offer the same rundowns again next launch. A copy that could not be
    /// opened is kept (DIFFERENCES.md).
    pub fn resolve(
        &self,
        choice: RecoveryChoice,
        home: &str,
        mut open: impl FnMut(&RecoveryEntry) -> Recovered,
    ) {
        match choice {
            RecoveryChoice::NotNow => {}
            RecoveryChoice::Delete => autosave::clear_offered(home),
            RecoveryChoice::Open => {
                for entry in &self.entries {
                    if open(entry) == Recovered::Opened {
                        let _ = fs::remove_file(&entry.path);
                    }
                }
                let directory = autosave::directory(home);
                let held = crate::session::held_by_others(home);
                for name in qtcompat::dir::entry_list(&directory, &[".xml.part"]) {
                    if !crate::session::is_held(&held, &name) {
                        let _ = fs::remove_file(format!("{directory}/{name}"));
                    }
                }
            }
        }
    }
}
