//! Preset import and export (`LibraryWidget::importPreset`, `exportPreset`) and
//! the Save Preset dialog (`src/Widgets/PresetDialog`).
//!
//! The file dialogs are the shell's: it asks for a path and hands it here.

use caspar_common::os_window::OsWindow;
use std::fs;
use std::io;
use std::path::Path;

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
    let text = qtcompat::from_utf8(&bytes);
    if text.is_empty() {
        return Ok(None);
    }
    Ok(Some((
        qtcompat::file_info::base_name(&path.to_string_lossy()).to_string(),
        text,
    )))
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
/// How the Save Preset dialog closed.
pub enum PresetDialogResult {
    /// OK with this name.
    Accepted(String),
    /// Cancelled.
    Rejected,
}

impl PresetDialog {
    /// A closed dialog.
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens the dialog with an empty name.
    pub fn open(&mut self) {
        self.name.clear();
        self.open = true;
    }

    /// Whether the dialog is showing.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// `getName()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Sets the name field.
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

    /// `reject()`: closes without a name.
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
        // PresetDialog.ui: fixed 290x98, `exec()`ed.
        let window = OsWindow::new("Save Preset")
            .behaviour(&caspar_common::dialog_behaviour::PRESET)
            .show(ctx, |ui| {
                // PresetDialog.ui's grid: the 48 px Preset picture, "Name" and
                // the field on the first row, OK under the field on the right.
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                // The dialog is fixed at 98 px, so the first row gets what
                // the OK row leaves, at most the picture's 48 (44 with
                // Curve's 26 px buttons).
                let button =
                    caspar_common::dialog::push_button_metrics(ui.ctx()).map_or(23.0, |m| m.height);
                let row_height = (98.0 - 2.0 * 11.0 - 6.0 - button).clamp(22.0, 48.0);
                let width = ui.available_width();
                ui.allocate_ui_with_layout(
                    egui::vec2(width, row_height),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_height(row_height);
                        // labelLogo: Preset.png, 48 wide (fixed size policy),
                        // scaledContents to the row's height, left of Name.
                        if let Some(texture) =
                            caspar_common::images::texture(ui.ctx(), PRESET_PICTURE)
                        {
                            let size = egui::vec2(texture.resolution_vec2().x, row_height);
                            ui.add(egui::Image::new((texture.id(), size)).fit_to_exact_size(size));
                        }
                        ui.label("Name");
                        let response = ui.add(
                            caspar_common::text_field::TextField::singleline(&mut self.name)
                                .desired_width(ui.available_width()),
                        );
                        if self.name.is_empty() {
                            ui.painter().rect_stroke(
                                response.rect,
                                2.0,
                                egui::Stroke::new(1.0, FIREBRICK),
                                egui::StrokeKind::Outside,
                            );
                        }
                        // PresetDialog: the name has the focus when it opens.
                        if caspar_common::os_window::opening(ui.ctx()) {
                            response.request_focus();
                        }
                    },
                );
                // "&OK" is Qt::NoFocus in PresetDialog.ui, so the dialog has no
                // default button: Enter in the name does nothing, Alt+O and a
                // click accept, Esc rejects.
                let row = caspar_common::button_box::FixedRow::new()
                    .stretch()
                    .no_focus_button("&OK");
                let r = caspar_common::dialog::fixed_row(ui, &row, &|_| true, true, true);
                if r.clicked.is_some() {
                    result = self.accept();
                } else if r.rejected {
                    result = Some(self.reject());
                }
            });
        if window.close_requested && result.is_none() {
            result = Some(self.reject());
        }
        result
    }
}

/// The Save Preset dialog's picture (`labelLogo`).
pub const PRESET_PICTURE: &str = "Preset.png";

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

    /// Item 362: Preset.png at its own 48x48 left of the name, as
    /// PresetDialog.ui's labelLogo.
    #[test]
    fn the_dialog_shows_the_preset_picture() {
        let ctx = egui::Context::default();
        let mut dialog = PresetDialog::new();
        dialog.open();
        let mut shown = Vec::new();
        for _ in 0..2 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let _ = dialog.show(ui.ctx());
            });
            output.textures_delta.clear();
            shown = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Rect(r) if r.fill_texture_id() != egui::TextureId::default() => {
                        Some(r.rect.size())
                    }
                    egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                        Some(m.calc_bounds().size())
                    }
                    _ => None,
                })
                .collect();
        }
        // 48 wide; 47 high, as Qt squeezes it into the fixed 98 px dialog
        // above a 23 px OK row.
        assert_eq!(shown, vec![egui::vec2(48.0, 47.0)]);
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

#[cfg(test)]
mod tab_order_tests {
    use super::*;

    #[test]
    fn preset_tab_order_is_qts() {
        // Only the name: OK is Qt::NoFocus (dialog_behaviour.golden).
        let mut dialog = PresetDialog::new();
        dialog.open();
        let ctx = egui::Context::default();
        let chain = caspar_common::focus::tab_chain(
            &ctx,
            |ui| {
                dialog.show(ui.ctx());
            },
            20,
        );
        assert_eq!(chain.len(), 1, "{chain:?}");
    }
}
