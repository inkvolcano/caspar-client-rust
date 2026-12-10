//! Preset import and export (`LibraryWidget::importPreset`, `exportPreset`) and
//! the Save Preset dialog (`src/Widgets/PresetDialog`).
//!
//! The file dialogs are the shell's: it asks for a path and hands it here.

use std::fs;
use std::io;
use std::path::Path;

use crate::qt::base_name;

/// What importing a file stores: the preset name (`QFileInfo::baseName`, the
/// file name up to its first dot) and its text. `None` when the file is empty,
/// which the original skips silently.
///
/// The file is read in Qt's text mode, which drops every carriage return, and
/// decoded as UTF-8 with a leading byte order mark removed and invalid bytes
/// replaced, as `QString(QByteArray)` does (checked by the oracle).
pub fn read_preset_file(path: &Path) -> io::Result<Option<(String, String)>> {
    let bytes = fs::read(path)?;
    let bytes: Vec<u8> = bytes.into_iter().filter(|b| *b != b'\r').collect();
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    if text.is_empty() {
        return Ok(None);
    }
    Ok(Some((base_name(path), text)))
}

/// Exporting writes the preset's text as UTF-8 without a byte order mark,
/// replacing any file already there. An empty preset leaves an empty file.
pub fn write_preset_file(path: &Path, data: &str) -> io::Result<()> {
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::write(path, data.as_bytes())
}

/// The Save Preset dialog: one name field, an OK button that does nothing
/// while the name is empty, and Escape to cancel. The field has a firebrick
/// border while it is empty.
#[derive(Debug, Default, Clone)]
pub struct PresetDialog {
    name: String,
    open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresetDialogResult {
    Accepted(String),
    Rejected,
}

impl PresetDialog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(&mut self) {
        self.name.clear();
        self.open = true;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// `getName()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_string();
    }

    /// `accept()`: refused while the name is empty.
    pub fn accept(&mut self) -> Option<PresetDialogResult> {
        if self.name.is_empty() {
            return None;
        }
        self.open = false;
        Some(PresetDialogResult::Accepted(self.name.clone()))
    }

    pub fn reject(&mut self) -> PresetDialogResult {
        self.open = false;
        PresetDialogResult::Rejected
    }

    /// Draws the dialog while open. Returns the outcome on the frame it closes.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<PresetDialogResult> {
        if !self.open {
            return None;
        }

        let mut result = None;
        egui::Window::new("Save Preset")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name");
                    let response =
                        ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(220.0));
                    if self.name.is_empty() {
                        ui.painter().rect_stroke(
                            response.rect,
                            2.0,
                            egui::Stroke::new(1.0, FIREBRICK),
                            egui::StrokeKind::Outside,
                        );
                    }
                    response.request_focus();
                    if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        result = self.accept();
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("OK").clicked() {
                        result = self.accept();
                    }
                });
            });

        if result.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            result = Some(self.reject());
        }
        result
    }
}

/// Qt's `firebrick`.
pub const FIREBRICK: egui::Color32 = egui::Color32::from_rgb(178, 34, 34);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ok_does_nothing_while_the_name_is_empty() {
        let mut dialog = PresetDialog::new();
        dialog.open();
        assert_eq!(dialog.accept(), None);
        assert!(dialog.is_open());

        dialog.set_name("Opening");
        assert_eq!(
            dialog.accept(),
            Some(PresetDialogResult::Accepted("Opening".into()))
        );
        assert!(!dialog.is_open());
    }

    #[test]
    fn a_reopened_dialog_starts_empty() {
        let mut dialog = PresetDialog::new();
        dialog.open();
        dialog.set_name("x");
        dialog.reject();
        dialog.open();
        assert_eq!(dialog.name(), "");
    }

    #[test]
    fn export_replaces_and_import_reads_back() {
        let dir = std::env::temp_dir().join(format!("caspar-presets-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Opening.v2.xml");
        fs::write(&path, "old and longer content").unwrap();

        write_preset_file(&path, "<items/>").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"<items/>");
        assert_eq!(
            read_preset_file(&path).unwrap(),
            Some(("Opening".into(), "<items/>".into()))
        );

        write_preset_file(&path, "").unwrap();
        assert_eq!(read_preset_file(&path).unwrap(), None);

        fs::remove_dir_all(&dir).unwrap();
    }
}
