//! The rundown tabs as the file host sees them ([`RundownTabs`]): every tab
//! of the workspace with its file state.
//!
//! The rows are the tabs' own (`caspar_rundown_tabs::Tab` reads and writes
//! rundown XML through `caspar_rundown::file`); what is kept here is each
//! tab's [`RundownFile`]: its path, what was last saved, its recovery copy.

use std::collections::HashMap;

use caspar_core::events::{ActiveRundownChangedEvent, Event};
use caspar_rundown_io::{RundownFile, Tab};
use caspar_rundown_tabs::TabId;

use super::rundown_file::{NewTab, RundownTabs};
use crate::rundown_vm::CoreRundownVm;

/// The file state of every open tab.
pub type TabFiles = HashMap<TabId, RundownFile>;

/// [`RundownTabs`] over the workspace, for the length of a call.
pub struct WorkspaceTabs<'a> {
    files: &'a mut TabFiles,
    vm: &'a mut CoreRundownVm,
}

impl<'a> WorkspaceTabs<'a> {
    /// Every open tab gets its file state, closed tabs lose theirs, and a
    /// tab that was opened from the repository is marked so: such a rundown
    /// can be neither saved nor auto-saved.
    pub fn new(files: &'a mut TabFiles, vm: &'a mut CoreRundownVm) -> Self {
        let open = vm.tab_ids();
        files.retain(|id, _| open.contains(id));
        for id in open {
            let file = files.entry(id).or_default();
            if let Some(tab) = vm.workspace().tab(id) {
                if tab.is_repository_rundown() && !file.is_repository_rundown() {
                    file.opened_from_url(tab.active_rundown(), "");
                }
            }
        }
        WorkspaceTabs { files, vm }
    }
}

impl RundownTabs for WorkspaceTabs<'_> {
    type Key = TabId;

    fn keys(&self) -> Vec<TabId> {
        self.vm.tab_ids()
    }

    fn active(&self) -> Option<TabId> {
        self.vm.active_tab()
    }

    fn tab_text(&self, key: &TabId) -> Option<String> {
        Some(self.vm.workspace().tab(*key)?.text().to_string())
    }

    fn file(&mut self, key: &TabId) -> Option<(&mut RundownFile, &mut dyn Tab)> {
        let file = self.files.get_mut(key)?;
        let tab = self.vm.workspace_mut().tab_mut(*key)?;
        Some((file, tab as &mut dyn Tab))
    }

    fn files(&mut self) -> Vec<(&mut RundownFile, &dyn Tab)> {
        let mut by_tab: HashMap<TabId, &mut RundownFile> = self
            .files
            .iter_mut()
            .map(|(id, file)| (*id, file))
            .collect();
        let workspace = self.vm.workspace();
        workspace
            .tab_order()
            .into_iter()
            .filter_map(|id| Some((by_tab.remove(&id)?, workspace.tab(id)? as &dyn Tab)))
            .collect()
    }

    /// `NewRundownEvent`: a new, empty tab in the focused pane, unless
    /// `Rundown::MAX_NUMBER_OF_RUNDONWS` are open.
    fn new_tab(&mut self) -> NewTab<TabId> {
        if !self.vm.workspace().menu().new_rundown_enabled {
            return NewTab::Full;
        }
        let before = self.vm.tab_ids();
        self.vm.workspace_mut().create_new_rundown();
        self.vm.settle();
        match self.vm.active_tab().filter(|tab| !before.contains(tab)) {
            Some(tab) => {
                self.files.insert(tab, RundownFile::new());
                NewTab::Ready(tab)
            }
            None => NewTab::Full,
        }
    }

    fn remove_tab(&mut self, key: &TabId) {
        self.vm.finish_close(*key);
        if self.vm.workspace().tab(*key).is_none() {
            self.files.remove(key);
        }
    }

    /// `ActiveRundownChangedEvent`: the tab is named after the path, and
    /// the path is the rundown's own from now on.
    fn active_rundown_changed(&mut self, path: &str) {
        if let Some(tab) = self.vm.active_tab() {
            if let Some(entry) = self.vm.workspace_mut().tab_mut(tab) {
                entry.set_active_rundown(path);
            }
        }
        self.vm
            .handle_event(&Event::from(ActiveRundownChangedEvent::new(path)));
    }

    fn make_active(&mut self, key: &TabId) {
        let workspace = self.vm.workspace_mut();
        if let Some((pane, index)) = workspace.locate(*key) {
            workspace.set_focused_pane(pane);
            workspace.select_tab_index(pane, index);
        }
        self.vm.settle();
    }

    fn clear_for_reload(&mut self, key: &TabId) {
        if let Some(rundown) = self.vm.rundown_of_mut(*key) {
            rundown.remove_all_items();
        }
        self.vm.settle();
    }

    fn current_first_after_reload(&mut self, key: &TabId) {
        if let Some(tab) = self.vm.workspace_mut().tab_mut(*key) {
            tab.select_first();
        }
        self.vm.settle();
    }

    fn set_recent(&mut self, recent: &[String]) {
        self.vm.set_recent(recent.to_vec());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::rundown_file::{FileDialogs, NoStore, RundownFiles};
    use caspar_panel_rundown::RundownViewModel;
    use caspar_rundown_io::FileDialog;

    struct Answers(Vec<String>);

    impl FileDialogs for Answers {
        fn open(&mut self, _: &FileDialog) -> std::task::Poll<String> {
            std::task::Poll::Ready(self.0.pop().unwrap_or_default())
        }
        fn save(&mut self, _: &FileDialog) -> std::task::Poll<String> {
            std::task::Poll::Ready(self.0.pop().unwrap_or_default())
        }
    }

    const RUNDOWN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<items>
    <allowremotetriggering>false</allowremotetriggering>
    <hardout>21:00:00</hardout>
    <item>
        <type>MOVIE</type>
        <devicename>Local</devicename>
        <label>Bumper</label>
        <name>AMB</name>
    </item>
</items>
"#;

    fn files(home: &std::path::Path) -> RundownFiles<TabId> {
        RundownFiles::new(
            home.to_string_lossy().replace('\\', "/"),
            false,
            false,
            std::time::Instant::now(),
        )
    }

    #[test]
    fn open_adds_a_tab_named_after_the_file_and_save_writes_it_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Evening News.xml");
        std::fs::write(&path, RUNDOWN).unwrap();
        let path = path.to_string_lossy().replace('\\', "/");

        let mut vm = CoreRundownVm::in_memory();
        let mut state = TabFiles::new();
        let mut host = files(dir.path());
        let first = vm.active_tab().unwrap();
        {
            let mut tabs = WorkspaceTabs::new(&mut state, &mut vm);
            host.open(&mut tabs, &NoStore, &mut Answers(Vec::new()), &path);
        }
        // The original opens a file in a tab of its own, in front.
        assert_eq!(vm.tab_ids().len(), 2);
        let opened = vm.active_tab().unwrap();
        assert_ne!(opened, first);
        let tab = vm.workspace().tab(opened).unwrap();
        assert_eq!(tab.text(), "Evening News");
        assert_eq!(tab.active_rundown(), path);
        assert_eq!(tab.hard_out, "21:00:00");
        assert_eq!(vm.rundown().tree().top_level().len(), 1);
        assert_eq!(vm.view().panes[0].tabs[1].path, path);

        // Save As to another file: the tab follows the new name.
        let copy = dir
            .path()
            .join("Late.xml")
            .to_string_lossy()
            .replace('\\', "/");
        {
            let mut tabs = WorkspaceTabs::new(&mut state, &mut vm);
            host.save(&mut tabs, &NoStore, &mut Answers(vec![copy.clone()]), true);
        }
        let written = std::fs::read_to_string(&copy).unwrap();
        assert!(written.contains("<label>Bumper</label>"), "{written}");
        assert!(written.contains("<hardout>21:00:00</hardout>"), "{written}");
        assert_eq!(vm.workspace().tab(opened).unwrap().text(), "Late");

        // Closing it takes the tab and its file state away.
        {
            let mut tabs = WorkspaceTabs::new(&mut state, &mut vm);
            host.close_tab(&mut tabs, &NoStore, opened);
        }
        assert_eq!(vm.tab_ids(), [first]);
        assert!(!state.contains_key(&opened));
    }

    /// kill -9 recovery with every tab but the empty start tab in use: the
    /// last copy is read into the start tab, which comes to the front first
    /// (as a new tab would), so it takes the rundown's name and path and the
    /// tab that was in front keeps its own (deep review of #374).
    #[test]
    fn recovery_into_the_empty_start_tab_names_that_tab() {
        use crate::host::rundown_file::{Reply, RECOVERY_AFTER};
        use caspar_common::global::rundown::MAX_NUMBER_OF_RUNDONWS;
        use caspar_rundown_io::autosave;
        use caspar_rundown_io::recovery::RecoveryChoice;

        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        let start = std::time::Instant::now();
        let mut host = RundownFiles::new(home.clone(), true, false, start);
        let mut vm = CoreRundownVm::in_memory();
        let mut state = TabFiles::new();
        let first = vm.active_tab().unwrap();
        for n in 1..MAX_NUMBER_OF_RUNDONWS {
            let path = format!("{home}/Show {n}.xml");
            std::fs::write(&path, RUNDOWN).unwrap();
            let mut tabs = WorkspaceTabs::new(&mut state, &mut vm);
            host.open(&mut tabs, &NoStore, &mut Answers(Vec::new()), &path);
        }
        assert_eq!(vm.tab_ids().len(), MAX_NUMBER_OF_RUNDONWS as usize);
        let front = vm.active_tab().unwrap();
        assert_ne!(front, first);
        let front_path = vm
            .workspace()
            .tab(front)
            .unwrap()
            .active_rundown()
            .to_string();

        let original = format!("{home}/Late.xml");
        let directory = autosave::directory(&home);
        std::fs::create_dir_all(&directory).unwrap();
        let mut payload = caspar_common::auto_save_naming::marker_line_for(&original);
        payload.push(b'\n');
        payload.extend_from_slice(RUNDOWN.as_bytes());
        let stem = caspar_rundown_io::auto_save_stem_for(&original);
        std::fs::write(format!("{directory}/{stem}.xml"), payload).unwrap();

        {
            let mut tabs = WorkspaceTabs::new(&mut state, &mut vm);
            host.frame(&mut tabs, &NoStore, start + RECOVERY_AFTER);
            host.answer(
                Reply::Recovery(RecoveryChoice::Open),
                &mut tabs,
                &NoStore,
                &mut Answers(Vec::new()),
            );
        }
        let read = vm.workspace().tab(first).unwrap();
        assert_eq!(read.active_rundown(), original);
        assert_eq!(read.text(), "Late");
        assert_eq!(vm.rundown_of(first).unwrap().tree().top_level().len(), 1);
        let kept = vm.workspace().tab(front).unwrap();
        assert_eq!(kept.active_rundown(), front_path);
        assert_eq!(vm.active_tab(), Some(first));
    }

    #[test]
    fn every_open_tab_has_file_state_in_tab_order() {
        let mut vm = CoreRundownVm::in_memory();
        let mut state = TabFiles::new();
        let mut tabs = WorkspaceTabs::new(&mut state, &mut vm);
        assert!(matches!(tabs.new_tab(), NewTab::Ready(_)));
        assert!(matches!(tabs.new_tab(), NewTab::Ready(_)));
        let keys = tabs.keys();
        assert_eq!(keys.len(), 3);
        assert_eq!(tabs.files().len(), 3);
        assert_eq!(tabs.active(), keys.last().copied());
        assert_eq!(tabs.tab_text(&keys[0]).as_deref(), Some("New Rundown"));
    }
}
