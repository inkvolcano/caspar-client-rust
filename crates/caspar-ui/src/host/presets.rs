//! File > Import Preset..., Export Preset... and Save as Preset... in the
//! window, and the rundown's own "Save as Preset..." entry.
//!
//! | Entry | Original | Here |
//! |---|---|---|
//! | Import Preset... | `ImportPresetEvent`; `LibraryWidget::importPreset`: open dialog "Import Preset" in the home folder, "Preset (*.xml)"; a non-empty file becomes a preset named by its base name | [`PresetHost::import`]: the same dialog, then `LibraryPanel::import_preset` |
//! | Export Preset... | `ExportPresetEvent`; `LibraryWidget::exportPreset`: nothing without a selected preset, else save dialog "Export Preset" starting on the preset's name | [`PresetHost::export`]: the same, then `LibraryPanel::export_preset` |
//! | Save as Preset... (File menu and the rundown's menu) | `SaveAsPresetEvent`; `RundownTreeWidget::saveAsPreset`: `copySelectedItems` (the selection's XML goes on the clipboard), the Save Preset dialog, `insertPreset` and `PresetChangedEvent` | [`PresetHost::save_as`] and [`PresetHost::ui`]: the same steps; the rows are written as the window's file writes them |

use caspar_panel_library::{PresetDialog, PresetDialogResult};
use caspar_rundown_io::FileDialog;

use super::one_rundown::OneRundown;
use super::rundown_file::FileDialogs;
use crate::hosted::Library;
use crate::rundown_vm::CoreRundownVm;

/// The file type both preset dialogs offer.
pub const PRESET_FILTER: &str = "Preset (*.xml)";

/// The Save Preset dialog and the rows it is saving.
#[derive(Default)]
pub struct PresetHost {
    dialog: PresetDialog,
    /// What `copySelectedItems` gave when the dialog opened.
    xml: String,
}

impl PresetHost {
    /// Whether the Save Preset dialog is up.
    pub fn is_open(&self) -> bool {
        self.dialog.is_open()
    }

    /// File > Import Preset...
    pub fn import(&mut self, library: &mut Library, dialogs: &mut dyn FileDialogs, home: &str) {
        let path = dialogs.open(&FileDialog {
            title: "Import Preset",
            directory: home.to_string(),
            filter: PRESET_FILTER,
        });
        if path.is_empty() {
            return;
        }
        // A file that cannot be read adds nothing, as `QFile::open` failing did.
        let _ = library.import_preset(std::path::Path::new(&path));
    }

    /// File > Export Preset...
    pub fn export(&mut self, library: &mut Library, dialogs: &mut dyn FileDialogs) {
        let Some(name) = library.export_preset_name() else {
            return;
        };
        let path = dialogs.save(&FileDialog {
            title: "Export Preset",
            directory: name,
            filter: PRESET_FILTER,
        });
        if path.is_empty() {
            return;
        }
        let _ = library.export_preset(std::path::Path::new(&path));
    }

    /// Save as Preset...: the selection's XML, which the caller also puts on
    /// the clipboard, and the name dialog opens.
    pub fn save_as(&mut self, one: &mut OneRundown, vm: &mut CoreRundownVm) -> String {
        self.xml = one.copy_selected_xml(vm);
        self.dialog.open();
        self.xml.clone()
    }

    /// The dialog's outcome, once accepted or cancelled.
    pub fn finish(&mut self, result: PresetDialogResult, library: &mut Library) {
        if let PresetDialogResult::Accepted(name) = result {
            library.save_preset(&name, &self.xml);
        }
        self.xml.clear();
    }

    /// Draws the Save Preset dialog while it is up.
    pub fn ui(&mut self, ctx: &eframe::egui::Context, library: &mut Library) {
        if let Some(result) = self.dialog.show(ctx) {
            self.finish(result, library);
        }
    }

    /// For tests: the dialog accepted with `name`.
    #[cfg(test)]
    pub(crate) fn accept_with(&mut self, name: &str, library: &mut Library) {
        self.dialog.set_name(name);
        if let Some(result) = self.dialog.accept() {
            self.finish(result, library);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_panel_library::mock::MockViewModel;
    use caspar_panel_library::{LibraryPanel, LibraryViewModel, Page};
    use caspar_rundown::{BasicCommand, Item, Place};

    /// Answers each dialog with a fixed path and records what was asked.
    #[derive(Default)]
    struct Answers {
        path: String,
        asked: Vec<(String, String, String)>,
    }

    impl FileDialogs for Answers {
        fn open(&mut self, dialog: &FileDialog) -> String {
            self.asked
                .push(("open".into(), dialog.title.into(), dialog.directory.clone()));
            self.path.clone()
        }
        fn save(&mut self, dialog: &FileDialog) -> String {
            self.asked
                .push(("save".into(), dialog.title.into(), dialog.directory.clone()));
            self.path.clone()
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
        PresetHost::default().import(&mut library, &mut answers, "/home/op");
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
        let mut host = PresetHost::default();
        host.import(&mut library, &mut Answers::default(), "/home/op");
        let mut missing = Answers {
            path: "/no/such/file.xml".into(),
            ..Answers::default()
        };
        host.import(&mut library, &mut missing, "/home/op");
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
        let mut host = PresetHost::default();
        host.export(&mut library, &mut answers);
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
        host.export(&mut library, &mut answers);
        assert_eq!(name, "Lower third");
        assert_eq!(
            answers.asked,
            [("save".into(), "Export Preset".into(), name)]
        );
        assert_eq!(std::fs::read_to_string(&out).unwrap(), value);
    }

    #[test]
    fn save_as_preset_stores_the_selection_under_the_name_given() {
        let mut vm = CoreRundownVm::default();
        vm.edit(|r| {
            let a = r.insert_item(
                Item::new("MOVIE", "Opener", "AMB", "Studio", BasicCommand::default()),
                Place::AfterCurrent,
            );
            r.insert_item(
                Item::new("STILL", "Logo", "LOGO", "Studio", BasicCommand::default()),
                Place::AfterCurrent,
            );
            r.select(Some(a), &[a]);
        });
        let mut one = OneRundown::default();
        let mut library = library();
        let before = presets(&library).len();
        let mut host = PresetHost::default();
        let xml = host.save_as(&mut one, &mut vm);
        assert!(host.is_open());
        assert!(xml.contains("<label>Opener</label>"), "{xml}");
        assert!(!xml.contains("Logo"), "only the selection: {xml}");
        host.accept_with("Show open", &mut library);
        deliver(&mut library);
        assert!(!host.is_open());
        let all = presets(&library);
        assert_eq!(all.len(), before + 1);
        assert!(all.contains(&("Show open".to_string(), xml)));
    }

    /// A preset put in and saved again as a preset keeps what it carried
    /// beyond what the shell's rows hold (here the colour and the clip).
    #[test]
    fn a_preset_round_trips_through_the_window() {
        let preset = "<items><item><type>MOVIE</type><label>p1</label><name>AMB</name>\
                      <color>Sienna</color><seek>25</seek></item></items>";
        let mut vm = CoreRundownVm::default();
        vm.add_preset(preset);
        let mut one = OneRundown::default();
        one.absorb_pasted(&mut vm);
        let p1 = vm.rundown().tree().top_level()[0];
        vm.edit(|r| r.select(Some(p1), &[p1]));
        let xml = PresetHost::default().save_as(&mut one, &mut vm);
        assert!(xml.contains("<color>Sienna</color>"), "{xml}");
        assert!(xml.contains("<seek>25</seek>"), "{xml}");
    }

    #[test]
    fn save_as_preset_cancelled_stores_nothing() {
        let mut vm = CoreRundownVm::default();
        let mut one = OneRundown::default();
        let mut library = library();
        let before = presets(&library).len();
        let mut host = PresetHost::default();
        host.save_as(&mut one, &mut vm);
        host.finish(PresetDialogResult::Rejected, &mut library);
        deliver(&mut library);
        assert_eq!(presets(&library).len(), before);
    }
}
