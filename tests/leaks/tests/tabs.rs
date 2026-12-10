//! The rundown tabs (`caspar_rundown_tabs::Workspace` on real commands): a
//! thousand times, open a rundown file with a row of every item type into a
//! new tab, add an empty New Rundown tab beside it, split the view, then
//! close both tabs and the split. The host's duties are done as the shell
//! does them: the file is read into the tab `Out::OpenFile` names, a close
//! request is finished, and the outbox and every rundown's effects are
//! drained each round.

use caspar_commands::Command;
use caspar_leaks::{cycle, cycles, Limits, Scenario};
use caspar_rundown::{file, ItemData, TriggerBanks};
use caspar_rundown_tabs::clipboard::MemoryClipboard;
use caspar_rundown_tabs::{Document, Out, Workspace, XmlCodec};

const EVERY_TYPE: &str =
    include_str!("../../../crates/caspar-commands/tests/compat/rundowns/everything.xml");

/// The codec the shell uses, over `caspar_rundown::file`.
struct Codec;

impl XmlCodec<Command> for Codec {
    fn read(&self, xml: &str) -> Result<Document<Command>, String> {
        let read = file::read(xml);
        Ok(Document {
            items: read.items,
            allow_remote_triggering: read.allow_remote_triggering,
            error: read.error,
        })
    }

    fn write_items(&self, items: &[ItemData<Command>]) -> String {
        caspar_commands::rundown_xml::copy_items(&rows(items))
    }

    fn write_rundown(
        &self,
        items: &[ItemData<Command>],
        allow_remote_triggering: bool,
        hard_out: &str,
    ) -> Vec<u8> {
        caspar_commands::rundown_xml::serialise_rundown(
            &rows(items),
            allow_remote_triggering,
            hard_out,
        )
    }
}

fn rows(items: &[ItemData<Command>]) -> Vec<caspar_commands::rundown_xml::ItemData> {
    items.iter().cloned().map(Into::into).collect()
}

struct Tabs {
    workspace: Workspace<Command>,
    file: std::path::PathBuf,
}

impl Tabs {
    /// What the shell does with the outbox each frame.
    fn host(&mut self) {
        loop {
            let out = self.workspace.take_out();
            if out.is_empty() {
                break;
            }
            for out in out {
                match out {
                    Out::OpenFile { tab, path, .. } => {
                        let xml = std::fs::read_to_string(&path).expect("the rundown file");
                        let rundown = &mut self.workspace.tab_mut(tab).expect("the tab").rundown;
                        rundown.open_xml(&xml).expect("the rundown reads");
                    }
                    Out::CloseRequested { tab } => self.workspace.finish_close(tab),
                    _ => {}
                }
            }
        }
        let ids = self.workspace.tab_order();
        for id in ids {
            if let Some(tab) = self.workspace.tab_mut(id) {
                tab.rundown.take_effects();
            }
        }
    }
}

impl Scenario for Tabs {
    fn cycle(&mut self, n: usize) {
        let path = self.file.to_string_lossy().into_owned();
        self.workspace.open_rundown(&path);
        self.host();
        self.workspace.create_new_rundown();
        self.host();
        self.workspace.split_horizontal();
        self.host();
        if n == 0 {
            assert_eq!(self.workspace.total_tab_count(), 3);
            let rows: usize = self.workspace.tabs().map(|t| t.rundown.tree().len()).sum();
            assert!(rows > 20, "the file opened with {rows} rows");
        }
        self.workspace.close_split_view();
        self.host();
        self.workspace.close_current_rundown();
        self.host();
        self.workspace.close_current_rundown();
        self.host();
        assert_eq!(self.workspace.total_tab_count(), 1, "cycle {n}");
    }
}

#[test]
fn opening_and_closing_tabs_gives_everything_back() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("every-type.xml");
    std::fs::write(&file, EVERY_TYPE).unwrap();
    let mut scenario = Tabs {
        workspace: Workspace::new(
            Box::new(Codec),
            Box::new(MemoryClipboard::new()),
            TriggerBanks::new(),
        ),
        file,
    };
    scenario.host();
    cycle(
        "tabs-open-split-close",
        cycles(),
        Limits::default(),
        &mut scenario,
    );
}
