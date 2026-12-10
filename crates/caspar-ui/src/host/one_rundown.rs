//! The shell's one rundown tab as [`RundownTabs`], until the tab port
//! replaces it.
//!
//! With one tab there is no room for a second: File > New Rundown and Open
//! Rundown... close the tab first, with the same "Close Rundown" prompt a
//! closing tab gets, then reuse it ([`NewTab::CloseFirst`]); a recovery
//! offer of several rundowns opens the first and keeps the other copies for
//! the next start.
//!
//! The rows are `caspar_rundown::BasicCommand` until the real commands are
//! joined on, so a row read from a file keeps what it was read as (its
//! [`ItemData`]) and is written back from that, with what the shell can
//! change (label, colour, channel, layer, and the other common properties)
//! laid over it. A row made in the shell is written with its type's
//! defaults.

use std::collections::HashMap;

use caspar_commands::rundown_xml::{self, ItemData};
use caspar_rundown::{ItemId, PasteOptions, Place};
use caspar_rundown_io::{RundownFile, Tab};

use super::rundown_file::{NewTab, RundownTabs};
use crate::rundown_vm::{CoreRundownVm, NEW_RUNDOWN, TAB};

/// What the shell keeps for its one tab besides the rundown itself.
#[derive(Default)]
pub struct OneRundown {
    /// The tab's file: path, modified flag and auto-save.
    pub file: RundownFile,
    rows: Rows,
}

/// The rows as they were read, by the item they became.
#[derive(Default)]
struct Rows {
    read: HashMap<ItemId, ItemData>,
    allow_remote_triggering: bool,
}

/// The tab's rows, as `caspar_rundown_io` sees them.
pub struct OneTabRows<'a> {
    vm: &'a mut CoreRundownVm,
    rows: &'a mut Rows,
}

/// [`RundownTabs`] over the one tab, for the length of a call.
pub struct OneTab<'a> {
    file: &'a mut RundownFile,
    tab: OneTabRows<'a>,
    /// The tab was closed (and is now a new, empty one): whatever the
    /// window kept for the old rundown (its repository source) goes.
    pub removed: bool,
}

impl<'a> OneTab<'a> {
    /// `repository` says whether the rundown came from the repository: such
    /// a rundown can be neither saved nor auto-saved.
    pub fn new(state: &'a mut OneRundown, vm: &'a mut CoreRundownVm, repository: bool) -> Self {
        if repository && !state.file.is_repository_rundown() {
            let url = vm.path().to_string();
            state.file.opened_from_url(&url, "");
        }
        OneTab {
            file: &mut state.file,
            tab: OneTabRows {
                vm,
                rows: &mut state.rows,
            },
            removed: false,
        }
    }
}

impl OneRundown {
    /// Keeps what each row a preset put in was read as
    /// ([`CoreRundownVm::take_pasted`]), so saving writes the preset's
    /// settings and not the type's defaults. Call once a frame.
    pub fn absorb_pasted(&mut self, vm: &mut CoreRundownVm) {
        for (ids, read) in vm.take_pasted() {
            OneTabRows {
                vm: &mut *vm,
                rows: &mut self.rows,
            }
            .remember(&ids, &read);
        }
    }

    /// `copySelectedItems`: the selected rows as the text the original puts
    /// on the clipboard, each row as it was read with the shell's changes
    /// laid over it. Nothing selected is an empty `<items>` document, as in
    /// the original.
    pub fn copy_selected_xml(&mut self, vm: &mut CoreRundownVm) -> String {
        self.absorb_pasted(vm);
        let selected = vm.rundown().selected().to_vec();
        let tab = OneTabRows {
            vm,
            rows: &mut self.rows,
        };
        let items: Vec<ItemData> = selected.iter().filter_map(|&id| tab.row(id)).collect();
        rundown_xml::copy_items(&items)
    }
}

/// `RundownWidget::activeRundownChanged`'s tab text: the file's base name,
/// the last part of a URL, the lock mark in front of a locked rundown.
pub fn tab_text(path: &str, locked: bool) -> String {
    let text = if path.starts_with("http") {
        path.rsplit('/').next().unwrap_or_default().to_string()
    } else if path == NEW_RUNDOWN {
        NEW_RUNDOWN.to_string()
    } else {
        // QFileInfo::baseName: the file name up to its first dot.
        let name = qtcompat::file_info::file_name(path);
        name.split('.').next().unwrap_or_default().to_string()
    };
    if locked {
        format!("\u{1f512} {text}")
    } else {
        text
    }
}

impl RundownTabs for OneTab<'_> {
    type Key = caspar_panel_rundown::model::TabId;

    fn keys(&self) -> Vec<Self::Key> {
        vec![TAB]
    }

    fn active(&self) -> Option<Self::Key> {
        Some(TAB)
    }

    fn tab_text(&self, key: &Self::Key) -> Option<String> {
        (*key == TAB).then(|| tab_text(self.tab.vm.path(), self.tab.vm.rundown().is_locked()))
    }

    fn file(&mut self, key: &Self::Key) -> Option<(&mut RundownFile, &mut dyn Tab)> {
        (*key == TAB).then_some((&mut *self.file, &mut self.tab as &mut dyn Tab))
    }

    fn files(&mut self) -> Vec<(&mut RundownFile, &dyn Tab)> {
        vec![(&mut *self.file, &self.tab as &dyn Tab)]
    }

    fn new_tab(&mut self) -> NewTab<Self::Key> {
        let empty = self.file.is_untitled()
            && !self.file.is_repository_rundown()
            && self.tab.top_level_count() == 0;
        if empty {
            NewTab::Ready(TAB)
        } else {
            NewTab::CloseFirst(TAB)
        }
    }

    fn remove_tab(&mut self, key: &Self::Key) {
        if *key != TAB {
            return;
        }
        self.tab.vm.reset();
        *self.file = RundownFile::new();
        *self.tab.rows = Rows::default();
        self.removed = true;
    }

    fn active_rundown_changed(&mut self, path: &str) {
        self.tab.vm.set_path(path);
    }

    fn clear_for_reload(&mut self, key: &Self::Key) {
        if *key == TAB {
            self.tab.vm.edit(|rundown| rundown.remove_all_items());
            self.tab.rows.read.clear();
        }
    }

    fn set_recent(&mut self, recent: &[String]) {
        self.tab.vm.set_recent(recent.to_vec());
    }
}

impl OneTabRows<'_> {
    /// One row as the file has it.
    fn row(&self, id: ItemId) -> Option<ItemData> {
        let tree = self.vm.rundown().tree();
        let item = tree.item(id);
        let mut data = self
            .rows
            .read
            .get(&id)
            .filter(|read| read.item_type == item.type_name)
            .cloned()
            .or_else(|| ItemData::new(&item.type_name))?;
        data.label = item.label.clone();
        if !data.is_group() {
            data.name = item.name.clone();
            data.device_name = item.device_name.clone();
        }
        if let Some(color) = self.vm.color(id) {
            data.color = color.to_string();
        }
        data.expanded = tree.to_data(id).expanded;

        let command = &item.command;
        let base = data.command.base_mut();
        if base.base_channel() != command.channel {
            base.set_channel(command.channel);
        }
        base.set_videolayer(command.videolayer);
        base.set_duration(command.duration);
        base.set_allow_gpi(command.allow_gpi);
        base.set_disabled(command.disabled);
        base.set_clone_group_id(&command.clone_group_id);
        base.set_trigger_bank(command.trigger_bank);
        base.set_story_id(&command.story_id);
        base.set_note(&command.note);
        base.set_allow_remote_triggering(command.allow_remote_triggering);
        base.set_remote_trigger_id(&command.remote_trigger_id);
        data.command.take_signals();

        data.children = tree
            .children(Some(id))
            .iter()
            .filter_map(|&child| self.row(child))
            .collect();
        Some(data)
    }

    /// Remembers what each new row was read as, walking the rows and the
    /// read items side by side.
    fn remember(&mut self, ids: &[ItemId], read: &[ItemData]) {
        for (&id, data) in ids.iter().zip(read) {
            let children = self.vm.rundown().tree().children(Some(id)).to_vec();
            self.remember(&children, &data.children);
            self.vm.set_color(id, &data.color);
            let mut data = data.clone();
            data.children.clear();
            self.rows.read.insert(id, data);
        }
    }
}

impl Tab for OneTabRows<'_> {
    fn top_level_count(&self) -> usize {
        self.vm.rundown().tree().top_level().len()
    }

    fn serialise(&self) -> Vec<u8> {
        let rows: Vec<ItemData> = self
            .vm
            .rundown()
            .tree()
            .top_level()
            .iter()
            .filter_map(|&id| self.row(id))
            .collect();
        rundown_xml::serialise_rundown(&rows, self.rows.allow_remote_triggering, self.vm.hard_out())
    }

    fn paste(&mut self, xml: &str) -> Result<(), String> {
        // pasteXml(data, false, true): clone links kept.
        let read = rundown_xml::read_items(xml);
        let rows: Vec<_> = read
            .items
            .iter()
            .map(super::repository::basic_row)
            .collect();
        let before = self.top_level_count();
        let added = self.vm.edit(|rundown| {
            rundown.paste(
                &rows,
                Place::AfterCurrent,
                PasteOptions {
                    repository_rundown: false,
                    preserve_clone_links: true,
                    allow_remote_triggering: read.allow_remote_triggering,
                },
            );
            let top = rundown.tree().top_level();
            top[before.min(top.len())..].to_vec()
        });
        self.remember(&added, &read.items);
        if let Some(allow) = read.allow_remote_triggering {
            self.rows.allow_remote_triggering = allow;
        }
        self.vm
            .set_hard_out(&caspar_common::rundown_timing::hard_out_in(xml));
        // The first row is current after opening.
        self.vm.edit(|rundown| {
            if let Some(&first) = rundown.tree().top_level().first() {
                rundown.select(Some(first), &[first]);
            }
        });
        match read.error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::rundown_file::{FileDialogs, NoStore, RundownFiles};
    use caspar_rundown_io::FileDialog;

    /// The rundowns the original saved after reading them
    /// (caspar-commands' golden file): (case, bytes, read cleanly).
    fn saved_by_the_original() -> Vec<(String, String, bool)> {
        let golden = include_str!("../../../caspar-commands/tests/golden/rundown.golden");
        golden
            .split("=== ")
            .skip(1)
            .map(|case| {
                let name = case.lines().next().unwrap_or_default().to_string();
                let clean = !case.contains("\nerror [");
                let saved = case
                    .split_once("--- saved\n")
                    .and_then(|(_, rest)| rest.split_once("\n--- snapshot"))
                    .map(|(saved, _)| saved.to_string())
                    .unwrap_or_default();
                (name, saved, clean)
            })
            .collect()
    }

    struct NoDialogs;

    impl FileDialogs for NoDialogs {
        fn open(&mut self, _: &FileDialog) -> String {
            String::new()
        }
        fn save(&mut self, _: &FileDialog) -> String {
            String::new()
        }
    }

    #[test]
    fn a_file_the_original_saved_opens_as_saved() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        let cases = saved_by_the_original();
        assert!(cases.len() > 10);
        for (name, saved, clean) in cases {
            if !clean || !saved.contains("<item>") {
                continue;
            }
            let path = format!("{home}/{name}.xml");
            std::fs::write(&path, &saved).unwrap();

            let mut vm = CoreRundownVm::default();
            let mut state = OneRundown::default();
            let mut files = RundownFiles::new(home.clone(), false, true, std::time::Instant::now());
            let mut tabs = OneTab::new(&mut state, &mut vm, false);
            files.open(&mut tabs, &NoStore, &mut NoDialogs, &path);

            let (file, tab) = tabs.file(&TAB).unwrap();
            assert_eq!(file.active_rundown(), path, "{name}");
            // Opened in text mode, as Qt's QIODevice::Text: every \r goes.
            assert_eq!(
                String::from_utf8(tab.serialise()).unwrap(),
                saved.replace('\r', ""),
                "{name}: written back as the original wrote it"
            );
            assert!(!file.check_for_save(tab), "{name}: nothing to save");
            assert_eq!(vm.path(), path);
        }
    }

    #[test]
    fn an_edit_is_unsaved_and_saving_writes_it() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        let (_, saved, _) = saved_by_the_original()
            .into_iter()
            .find(|(_, saved, clean)| *clean && saved.contains("<type>MOVIE</type>"))
            .unwrap();
        let path = format!("{home}/Show.xml");
        std::fs::write(&path, &saved).unwrap();

        let mut vm = CoreRundownVm::default();
        let mut state = OneRundown::default();
        let mut files = RundownFiles::new(home.clone(), false, true, std::time::Instant::now());
        {
            let mut tabs = OneTab::new(&mut state, &mut vm, false);
            files.open(&mut tabs, &NoStore, &mut NoDialogs, &path);
        }
        let first = vm.rundown().tree().top_level()[0];
        vm.set_color(first, "rgba(1, 2, 3, 4)");

        let mut tabs = OneTab::new(&mut state, &mut vm, false);
        {
            let (file, tab) = tabs.file(&TAB).unwrap();
            assert!(file.check_for_save(tab));
        }
        files.save(&mut tabs, &NoStore, &mut NoDialogs, false);
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("<color>rgba(1, 2, 3, 4)</color>"));
        let (file, tab) = tabs.file(&TAB).unwrap();
        assert!(!file.check_for_save(tab));
    }

    #[test]
    fn a_repository_rundown_is_never_unsaved_and_new_replaces_it() {
        let mut vm = CoreRundownVm::default();
        vm.set_path("http://repo/rundowns/Evening");
        vm.edit(|r| {
            r.insert_item(
                caspar_rundown::Item::new(
                    "MOVIE",
                    "Clip",
                    "Clip",
                    "",
                    caspar_rundown::BasicCommand::default(),
                ),
                Place::AfterCurrent,
            )
        });
        let mut state = OneRundown::default();
        let mut tabs = OneTab::new(&mut state, &mut vm, true);
        assert_eq!(tabs.tab_text(&TAB).as_deref(), Some("Evening"));
        {
            let (file, tab) = tabs.file(&TAB).unwrap();
            assert!(file.is_repository_rundown());
            assert!(!file.check_for_save(tab));
        }
        assert_eq!(tabs.new_tab(), NewTab::CloseFirst(TAB));
        tabs.remove_tab(&TAB);
        assert!(tabs.removed);
        assert_eq!(tabs.new_tab(), NewTab::Ready(TAB));
        assert_eq!(vm.path(), NEW_RUNDOWN);
        assert!(vm.rundown().tree().top_level().is_empty());
    }

    #[test]
    fn the_tab_text_is_the_base_name() {
        assert_eq!(tab_text("/shows/Evening.news.xml", false), "Evening");
        assert_eq!(tab_text(NEW_RUNDOWN, false), NEW_RUNDOWN);
        assert_eq!(tab_text("http://host/a/Morning", true), "\u{1f512} Morning");
    }
}
