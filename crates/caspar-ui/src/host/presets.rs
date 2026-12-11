//! File > Import Preset..., Export Preset... and Save as Preset... in the
//! window, and the rundown's own "Save as Preset..." entry.
//!
//! | Entry | Original | Here |
//! |---|---|---|
//! | Import Preset... | `ImportPresetEvent`; `LibraryWidget::importPreset`: open dialog "Import Preset" in the home folder, "Preset (*.xml)"; a non-empty file becomes a preset named by its base name | [`PresetHost::import`]: the same dialog, then `LibraryPanel::import_preset` |
//! | Export Preset... | `ExportPresetEvent`; `LibraryWidget::exportPreset`: nothing without a selected preset, else save dialog "Export Preset" starting on the preset's name | [`PresetHost::export`]: the same, then `LibraryPanel::export_preset` |
//! | File > Save as Preset... | `SaveAsPresetEvent`, which the active tab answers as its own menu's entry | [`save_as_preset`]: the same event to the rundown tabs, whose preset dialog the window shows |

use std::task::Poll;

use caspar_rundown_io::FileDialog;

use super::rundown_file::FileDialogs;
use crate::hosted::Library;
use crate::rundown_vm::CoreRundownVm;

/// The file type both preset dialogs offer.
pub const PRESET_FILTER: &str = "Preset (*.xml)";

/// File > Save as Preset... (`MainWindow::saveAsPreset`): `SaveAsPresetEvent`,
/// which the active tab answers by copying its selection and asking for a
/// name (`CoreRundownVm::take_preset_dialog`).
pub fn save_as_preset(vm: &mut CoreRundownVm) {
    vm.handle_event(&caspar_core::events::SaveAsPresetEvent.into());
}

/// File > Import Preset... and Export Preset...
#[derive(Default)]
pub struct PresetHost;

impl PresetHost {
    /// File > Import Preset... [`Poll::Pending`] while the dialog is up:
    /// call again on a later pass.
    pub fn import(
        &mut self,
        library: &mut Library,
        dialogs: &mut dyn FileDialogs,
        home: &str,
    ) -> Poll<()> {
        let Poll::Ready(path) = dialogs.open(&FileDialog {
            title: "Import Preset",
            directory: home.to_string(),
            filter: PRESET_FILTER,
        }) else {
            return Poll::Pending;
        };
        if !path.is_empty() {
            // A file that cannot be read adds nothing, as `QFile::open`
            // failing did.
            let _ = library.import_preset(std::path::Path::new(&path));
        }
        Poll::Ready(())
    }

    /// File > Export Preset... [`Poll::Pending`] while the dialog is up.
    pub fn export(&mut self, library: &mut Library, dialogs: &mut dyn FileDialogs) -> Poll<()> {
        let Some(name) = library.export_preset_name() else {
            return Poll::Ready(());
        };
        let Poll::Ready(path) = dialogs.save(&FileDialog {
            title: "Export Preset",
            directory: name,
            filter: PRESET_FILTER,
        }) else {
            return Poll::Pending;
        };
        if !path.is_empty() {
            let _ = library.export_preset(std::path::Path::new(&path));
        }
        Poll::Ready(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_panel_library::mock::MockViewModel;
    use caspar_panel_library::{LibraryPanel, LibraryViewModel, Page};

    /// Answers each dialog with a fixed path and records what was asked.
    #[derive(Default)]
    struct Answers {
        path: String,
        asked: Vec<(String, String, String)>,
    }

    impl FileDialogs for Answers {
        fn open(&mut self, dialog: &FileDialog) -> Poll<String> {
            self.asked
                .push(("open".into(), dialog.title.into(), dialog.directory.clone()));
            Poll::Ready(self.path.clone())
        }
        fn save(&mut self, dialog: &FileDialog) -> Poll<String> {
            self.asked
                .push(("save".into(), dialog.title.into(), dialog.directory.clone()));
            Poll::Ready(self.path.clone())
        }
    }

    fn library() -> Library {
        let mut panel = LibraryPanel::new(MockViewModel::new());
        panel.load_library();
        MockViewModel::deliver(&mut panel);
        Library::Mock(panel)
    }

    fn presets(library: &Library) -> Vec<(String, String)> {
        let Library::Mock(panel) = library else {
            unreachable!()
        };
        panel
            .view_model()
            .presets()
            .into_iter()
            .map(|p| (p.name, p.value))
            .collect()
    }

    fn deliver(library: &mut Library) {
        library.pump(None);
    }

    #[test]
    fn import_reads_the_chosen_file_into_a_preset_named_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Opener.v2.xml");
        std::fs::write(&path, "<items><item><type>MOVIE</type></item></items>").unwrap();
        let mut library = library();
        let before = presets(&library).len();
        let mut answers = Answers {
            path: path.to_string_lossy().into_owned(),
            ..Answers::default()
        };
        assert!(PresetHost
            .import(&mut library, &mut answers, "/home/op")
            .is_ready());
        deliver(&mut library);
        assert_eq!(
            answers.asked,
            [("open".into(), "Import Preset".into(), "/home/op".into())]
        );
        let all = presets(&library);
        assert_eq!(all.len(), before + 1);
        // QFileInfo::baseName: up to the first dot.
        assert!(all.iter().any(|(name, value)| name == "Opener"
            && value == "<items><item><type>MOVIE</type></item></items>"));
    }

    #[test]
    fn import_cancelled_or_unreadable_adds_nothing() {
        let mut library = library();
        let before = presets(&library).len();
        let mut host = PresetHost;
        assert!(host
            .import(&mut library, &mut Answers::default(), "/home/op")
            .is_ready());
        let mut missing = Answers {
            path: "/no/such/file.xml".into(),
            ..Answers::default()
        };
        assert!(host
            .import(&mut library, &mut missing, "/home/op")
            .is_ready());
        deliver(&mut library);
        assert_eq!(presets(&library).len(), before);
    }

    #[test]
    fn export_needs_a_selected_preset_and_suggests_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.xml");
        let mut library = library();
        let mut answers = Answers {
            path: out.to_string_lossy().into_owned(),
            ..Answers::default()
        };
        let mut host = PresetHost;
        assert!(host.export(&mut library, &mut answers).is_ready());
        assert!(answers.asked.is_empty(), "no preset selected: no dialog");

        library.save_preset("Lower third", "<items>\n</items>\n");
        deliver(&mut library);
        let Library::Mock(panel) = &mut library else {
            unreachable!()
        };
        assert_eq!(panel.tree(Page::Preset).rows.len(), 1);
        panel.set_page(Page::Preset);
        panel.click(Page::Preset, 0, caspar_panel_library::Modifiers::NONE);
        let name = panel.export_preset_name().unwrap();
        let value = panel.tree(Page::Preset).rows[0]
            .text(caspar_panel_library::rows::col::PRESET_VALUE)
            .to_string();
        assert!(host.export(&mut library, &mut answers).is_ready());
        assert_eq!(name, "Lower third");
        assert_eq!(
            answers.asked,
            [("save".into(), "Export Preset".into(), name)]
        );
        assert_eq!(std::fs::read_to_string(&out).unwrap(), value);
    }
}
