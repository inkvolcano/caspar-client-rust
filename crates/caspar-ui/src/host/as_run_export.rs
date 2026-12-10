//! File > Export As-Run Log... (`MainWindow::exportAsRunLog`): a day of the
//! as-run log, copied wherever the operator wants it. The log itself is
//! written as things go to air ([`caspar_ops::as_run_writer`], fed by
//! [`crate::host::ops`]); this only picks a day out.
//!
//! The original's three boxes, in order:
//!
//! 1. no `AsRun_*.csv` with a real date in the as-run folder: an information
//!    box saying there is nothing to export, and that is all;
//! 2. `QInputDialog::getItem`, "Day to export:", the days newest first, the
//!    newest chosen;
//! 3. `QFileDialog::getSaveFileName` in the home folder with the day's file
//!    name, "CSV files (*.csv)".
//!
//! The file is copied unless the operator picked the log file itself; a file
//! already at the target is removed first (`QFile::copy` does not
//! overwrite). A failed copy is a warning box; a good one is a status bar
//! line for 4 seconds.

use std::path::{Path, PathBuf};

use caspar_common::as_run_log;
use eframe::egui::{self, Align2};

use crate::shell::StatusMessage;

/// The title of every box.
pub const TITLE: &str = "Export As-Run Log";

/// The save dialog's filter (`QFileDialog::getSaveFileName`).
pub const FILTER: &str = "CSV files (*.csv)";

/// The information box when there is nothing to export.
pub const NOTHING_YET: &str =
    "Nothing has gone to air yet, so there is no as-run log to export.\n\n\
Every play, stop, next and clear sent to a server is written to it as it happens, one file a day, \
kept for 30 days.";

/// The days the as-run folder has a log for, "yyyy-MM-dd", newest first:
/// `entryList("AsRun_*.csv", Files, Name | Reversed)` keeping the names
/// `AsRun::dateOf` reads a valid date from.
pub fn days(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    names.reverse();
    names
        .iter()
        .filter_map(|name| as_run_log::date_of(name))
        .map(|date| date.format("%Y-%m-%d").to_string())
        .collect()
}

/// The file the save box suggests: the day's file name in `home`.
pub fn suggested_target(home: &Path, day: &str) -> PathBuf {
    home.join(source_name(day))
}

fn source_name(day: &str) -> String {
    chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .map(as_run_log::file_name)
        .unwrap_or_default()
}

/// Copies `day`'s log out of `folder` to `target`. `Ok` is the status bar
/// line, `Err` the warning box's text.
pub fn export(folder: &Path, day: &str, target: &Path) -> Result<String, String> {
    let source = folder.join(source_name(day));
    let absolute = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    if absolute(target) != absolute(&source) {
        if target.exists() {
            let _ = std::fs::remove_file(target);
        }
        // QFile::copy refuses to overwrite: whatever could not be removed
        // stays and the copy fails.
        let copied = !target.exists() && std::fs::copy(&source, target).is_ok();
        if !copied {
            return Err(format!("Could not write {}.", target.display()));
        }
    }
    Ok(format!(
        "As-run log for {day} saved to {}",
        target.display()
    ))
}

/// Which box is up.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
enum State {
    #[default]
    Closed,
    NothingYet,
    Picking {
        days: Vec<String>,
        chosen: usize,
    },
    Warning(String),
}

/// The boxes of Export As-Run Log, between frames.
#[derive(Debug, Default)]
pub struct AsRunExport {
    state: State,
    folder: PathBuf,
}

impl AsRunExport {
    /// The menu entry: reads the folder and puts up the first box.
    pub fn start(&mut self, folder: &Path) {
        self.folder = folder.to_path_buf();
        let days = days(folder);
        self.state = if days.is_empty() {
            State::NothingYet
        } else {
            State::Picking { days, chosen: 0 }
        };
    }

    /// Whether a box is up (they are modal in the original).
    pub fn is_open(&self) -> bool {
        self.state != State::Closed
    }

    /// The day chosen in the list box when it was accepted, as
    /// [`AsRunExport::ui`] does without drawing.
    fn accept(&mut self) -> Option<String> {
        match std::mem::take(&mut self.state) {
            State::Picking { days, chosen } => days.get(chosen).cloned(),
            _ => None,
        }
    }

    /// The save box and the copy, once a day was chosen. `pick` gets the
    /// suggested path and returns the one chosen, `None` when cancelled.
    pub fn save(
        &mut self,
        day: &str,
        home: &Path,
        pick: impl FnOnce(&Path) -> Option<PathBuf>,
    ) -> Option<StatusMessage> {
        let target = pick(&suggested_target(home, day))?;
        match export(&self.folder, day, &target) {
            Ok(line) => Some(StatusMessage::timed(line, 4000)),
            Err(warning) => {
                self.state = State::Warning(warning);
                None
            }
        }
    }

    /// Draws the box that is up. Returns the day once the list box is
    /// accepted; the caller then asks for the file ([`AsRunExport::save`]).
    pub fn ui(&mut self, ctx: &egui::Context) -> Option<String> {
        let mut close = false;
        let mut accepted = false;
        match &mut self.state {
            State::Closed => return None,
            State::NothingYet | State::Warning(_) => {
                // QMessageBox::information (nothing yet) / ::warning (could not
                // write): OK; Enter and Esc close it.
                use caspar_common::button_box::MessageSpec;
                let warning = matches!(self.state, State::Warning(_));
                let text = match &self.state {
                    State::Warning(w) => w.clone(),
                    _ => NOTHING_YET.to_string(),
                };
                let id = egui::Id::unique("as-run-export-box").with(warning);
                close = caspar_common::dialog::message_box(ctx, id, || {
                    if warning {
                        MessageSpec::warning(TITLE, text)
                    } else {
                        MessageSpec::information(TITLE, text)
                    }
                })
                .is_some();
            }
            State::Picking { days, chosen } => {
                let mut open = true;
                // QInputDialog lays out label, combo box and buttons in one
                // column at its size hint (200 px at 100 %, less the 9 px
                // margins): the combo box takes the whole width.
                let window = boxed(ctx).open(&mut open).max_width(INPUT_WIDTH);
                window.show(ctx, |ui| {
                    ui.set_width(INPUT_WIDTH);
                    ui.label("Day to export:");
                    caspar_widgets::ComboBox::from_id_salt("as-run-day")
                        .width(ui.available_width())
                        .selected_text(days.get(*chosen).cloned().unwrap_or_default())
                        .show_ui(ui, |ui| {
                            for (i, day) in days.iter().enumerate() {
                                ui.selectable_value(chosen, i, day);
                            }
                        });
                    ui.add_space(6.0);
                    // QInputDialog::getItem: OK | Cancel in the platform's
                    // order; the combo box has focus, Enter is OK, Esc cancels.
                    use caspar_common::button_box::{ButtonBoxSpec, StandardButton};
                    let spec = ButtonBoxSpec::new(&[StandardButton::Ok, StandardButton::Cancel]);
                    let r = caspar_common::dialog::ButtonBox::new(&spec)
                        .field_first(true)
                        .show(ui);
                    accepted = r.accepted;
                    close = r.rejected;
                });
                close |= !open;
            }
        }
        if accepted {
            return self.accept();
        }
        if close {
            self.state = State::Closed;
        }
        None
    }
}

/// The day picker's content width: `QInputDialog`'s 200 px size hint less
/// its margins (Fusion, 100 %).
const INPUT_WIDTH: f32 = 182.0;

fn boxed(_ctx: &egui::Context) -> egui::Window<'static> {
    egui::Window::new(TITLE)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_with(names: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for name in names {
            std::fs::write(dir.path().join(name), format!("{name}\n")).unwrap();
        }
        dir
    }

    #[test]
    fn days_are_the_dated_logs_newest_first() {
        let dir = folder_with(&[
            "AsRun_2026-12-08.csv",
            "AsRun_2026-12-10.csv",
            "AsRun_2026-02-30.csv",
            "AsRun_2026-12-09.txt",
            "asrun_2026-12-07.csv",
            "notes.csv",
            "AsRun_2025-12-31.csv",
        ]);
        std::fs::create_dir(dir.path().join("AsRun_2026-12-11.csv")).unwrap();
        assert_eq!(days(dir.path()), ["2026-12-10", "2026-12-08", "2025-12-31"]);
        assert!(days(&dir.path().join("missing")).is_empty());
    }

    // difference: ui/export-run-log-boxes-egui-windows
    #[test]
    fn nothing_to_export_says_so_and_asks_nothing_more() {
        let dir = folder_with(&["notes.csv"]);
        let mut export = AsRunExport::default();
        export.start(dir.path());
        assert_eq!(export.state, State::NothingYet);
        assert!(export.is_open());
        assert_eq!(export.accept(), None);
    }

    // difference: ui/export-run-log-boxes-egui-windows
    #[test]
    fn the_newest_day_is_chosen_and_copied_to_the_file_picked() {
        let dir = folder_with(&["AsRun_2026-12-09.csv", "AsRun_2026-12-10.csv"]);
        let home = tempfile::tempdir().unwrap();
        let mut export = AsRunExport::default();
        export.start(dir.path());
        let day = export.accept().unwrap();
        assert_eq!(day, "2026-12-10");
        assert!(!export.is_open());

        let mut suggested = PathBuf::new();
        let status = export
            .save(&day, home.path(), |s| {
                suggested = s.to_path_buf();
                Some(s.to_path_buf())
            })
            .unwrap();
        assert_eq!(suggested, home.path().join("AsRun_2026-12-10.csv"));
        assert_eq!(
            status.text,
            format!("As-run log for 2026-12-10 saved to {}", suggested.display())
        );
        assert_eq!(status.timeout, Some(std::time::Duration::from_millis(4000)));
        assert_eq!(
            std::fs::read_to_string(&suggested).unwrap(),
            "AsRun_2026-12-10.csv\n"
        );
    }

    #[test]
    fn an_existing_file_is_replaced_and_cancel_does_nothing() {
        let dir = folder_with(&["AsRun_2026-12-10.csv"]);
        let home = tempfile::tempdir().unwrap();
        let target = home.path().join("out.csv");
        std::fs::write(&target, "old").unwrap();
        assert!(export(dir.path(), "2026-12-10", &target).is_ok());
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "AsRun_2026-12-10.csv\n"
        );

        let mut export = AsRunExport::default();
        export.start(dir.path());
        let day = export.accept().unwrap();
        assert!(export.save(&day, home.path(), |_| None).is_none());
        assert!(!export.is_open());
    }

    #[test]
    fn picking_the_log_itself_copies_nothing_and_still_reports() {
        let dir = folder_with(&["AsRun_2026-12-10.csv"]);
        let source = dir.path().join("AsRun_2026-12-10.csv");
        let line = export(dir.path(), "2026-12-10", &source).unwrap();
        assert!(line.starts_with("As-run log for 2026-12-10 saved to "));
        assert_eq!(
            std::fs::read_to_string(&source).unwrap(),
            "AsRun_2026-12-10.csv\n"
        );
    }

    #[test]
    fn a_target_that_cannot_be_written_is_a_warning() {
        let dir = folder_with(&["AsRun_2026-12-10.csv"]);
        let home = tempfile::tempdir().unwrap();
        let target = home.path().join("no-such-folder").join("out.csv");
        let mut export = AsRunExport::default();
        export.start(dir.path());
        let day = export.accept().unwrap();
        assert!(export
            .save(&day, home.path(), |_| Some(target.clone()))
            .is_none());
        assert_eq!(
            export.state,
            State::Warning(format!("Could not write {}.", target.display()))
        );
    }
}
