//! Rundown XML for a rundown of real commands: File > Open and Save, the
//! clipboard text and the undo snapshot text.
//!
//! The format itself is `caspar_commands::rundown_xml` (checked byte for
//! byte against the C++ client by `oracle/commands`). This module is the
//! joint between it and the tree: a file row
//! (`caspar_commands::rundown_xml::ItemData`) and a tree row
//! ([`ItemData<Command>`]) carry the same things, and convert both ways
//! without loss.

use caspar_commands::rundown_xml::{self, ItemData as FileItem};
use caspar_commands::Command;

use crate::clipboard::PasteOptions;
use crate::edit::Place;
use crate::item::{Item, ItemData};
use crate::rundown::Rundown;

/// One open rundown of the client: the tree with `Core/Commands` on its rows.
pub type CommandRundown = Rundown<Command>;

impl From<FileItem> for ItemData<Command> {
    fn from(row: FileItem) -> Self {
        ItemData {
            item: Item {
                type_name: row.item_type,
                label: row.label,
                name: row.name,
                device_name: row.device_name,
                color: row.color,
                timecode: row.timecode,
                command: row.command,
            }
            .into(),
            expanded: row.expanded,
            children: row.children.into_iter().map(ItemData::from).collect(),
        }
    }
}

impl From<ItemData<Command>> for FileItem {
    fn from(row: ItemData<Command>) -> Self {
        let item = row.item.into_inner();
        FileItem {
            item_type: item.type_name,
            device_name: item.device_name,
            label: item.label,
            name: item.name,
            color: item.color,
            timecode: item.timecode,
            expanded: row.expanded,
            command: item.command,
            children: row.children.into_iter().map(FileItem::from).collect(),
        }
    }
}

/// A new row of a type with its command's defaults and the colour its
/// widget starts with; `None` for a type the client does not know.
pub fn new_item(item_type: &str) -> Option<Item<Command>> {
    Some(ItemData::from(FileItem::new(item_type)?).item.into_inner())
}

/// A new row for a Library item, as `RundownTreeWidget::insertRundownItem`
/// makes it: `RundownItemFactory::createWidget` (see
/// [`caspar_commands::item_factory::create`]), then the Library panel's drop
/// channel and layer (`LibraryWidget::dropChannel`), which a gateway does
/// not take. `None` for `GROUP` and a type the factory does not know.
pub fn library_item(
    item: &caspar_commands::item_factory::LibraryItem,
    settings: caspar_commands::item_factory::FactorySettings,
    channel: i32,
    videolayer: i32,
) -> Option<Item<Command>> {
    let row = caspar_commands::item_factory::create(item, settings)?;
    let mut row = ItemData::from(row).item.into_inner();
    if !row.kind().is_gateway() {
        row.command.base_mut().set_channel(channel);
        row.command.base_mut().set_videolayer(videolayer);
    }
    Some(row)
}

/// What reading rundown XML gives.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    /// The rows read before any error.
    pub items: Vec<ItemData<Command>>,
    /// `<allowremotetriggering>` of the document, when it has one.
    pub allow_remote_triggering: Option<bool>,
    /// Why reading stopped early, in the original's words.
    pub error: Option<String>,
}

/// Reads a rundown file, clipboard text or preset.
pub fn read(xml: &str) -> Document {
    let read = rundown_xml::read_items(xml);
    Document {
        items: read.items.into_iter().map(ItemData::from).collect(),
        allow_remote_triggering: read.allow_remote_triggering,
        error: read.error,
    }
}

fn file_rows(rows: Vec<ItemData<Command>>) -> Vec<FileItem> {
    rows.into_iter().map(FileItem::from).collect()
}

impl Rundown<Command> {
    /// `pasteXml(xml, repositoryRundown, preserveCloneLinks)`: the rows of
    /// the document land at `place` as one undo step. When reading stops at
    /// an error the rows read before it have still landed, as in the
    /// original, and the error is returned for the message box.
    pub fn paste_xml(
        &mut self,
        xml: &str,
        place: Place,
        mut options: PasteOptions,
    ) -> Result<(), String> {
        // Every rundown that is opened, pasted, dropped or restored is built
        // here; a slow build is logged with its item count, as
        // `RundownTreeBaseWidget::pasteXml` logs it (build 269).
        let build_clock = std::time::Instant::now();
        let document = read(xml);
        if document.items.is_empty() {
            if let Some(error) = document.error {
                return Err(error);
            }
        }
        options.allow_remote_triggering = document.allow_remote_triggering;
        match document.error {
            Some(error) => {
                // pasteXml leaves from its catch before settling banks.
                self.paste_unsettled(&document.items, place, options);
                Err(error)
            }
            None => {
                self.paste(&document.items, place, options);
                let built = build_clock.elapsed().as_millis();
                if built >= 150 {
                    log::debug!(
                        "Building {} rundown items took {built} ms",
                        self.last_paste_count
                    );
                }
                Ok(())
            }
        }
    }

    /// File > Open and Open from URL: the document's rows are added with
    /// their clone links kept (`pasteXml(data, false, true)`).
    pub fn open_xml(&mut self, xml: &str) -> Result<(), String> {
        self.paste_xml(
            xml,
            Place::AfterCurrent,
            PasteOptions {
                preserve_clone_links: true,
                ..PasteOptions::default()
            },
        )
    }

    /// `serialiseRundown`: the bytes File > Save writes. `hard_out` is the
    /// timing bar's hard out, written when not empty.
    pub fn save_xml(&self, allow_remote_triggering: bool, hard_out: &str) -> Vec<u8> {
        rundown_xml::serialise_rundown(
            &file_rows(self.tree().snapshot()),
            allow_remote_triggering,
            hard_out,
        )
    }

    /// [`Rundown::save_xml`] in two halves: the rows are copied now, and the
    /// returned function writes them out, on any thread (auto-save, so ten
    /// 2,000-item rundowns are not serialised on the window's thread).
    pub fn save_xml_later(
        &self,
        allow_remote_triggering: bool,
        hard_out: &str,
    ) -> impl FnOnce() -> Vec<u8> + Send + 'static {
        let rows = self.tree().snapshot();
        let hard_out = hard_out.to_string();
        move || rundown_xml::serialise_rundown(&file_rows(rows), allow_remote_triggering, &hard_out)
    }

    /// `serializeTree`: the whole rundown as the unformatted text the
    /// original's undo steps hold.
    pub fn snapshot_xml(&self) -> String {
        rundown_xml::serialize_tree(&file_rows(self.tree().snapshot()))
    }

    /// `copySelectedItems`: the clipboard text for the selected rows.
    pub fn copy_xml(&self) -> String {
        rundown_xml::copy_items(&file_rows(self.copy_selected_items().items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::banks::TriggerBanks;
    use crate::item::RundownCommand;

    const RUNDOWN: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<items>
    <allowremotetriggering>true</allowremotetriggering>
    <item>
        <type>GROUP</type>
        <label>Opener</label>
        <expanded>true</expanded>
        <channel>1</channel>
        <videolayer>10</videolayer>
        <delay>0</delay>
        <duration>0</duration>
        <allowgpi>false</allowgpi>
        <allowremotetriggering>false</allowremotetriggering>
        <remotetriggerid></remotetriggerid>
        <storyid></storyid>
        <triggerbank>0</triggerbank>
        <notes></notes>
        <autostep>false</autostep>
        <autoplay>true</autoplay>
        <color>Transparent</color>
        <items>
            <item>
                <type>MOVIE</type>
                <devicename>Local</devicename>
                <label>Bumper</label>
                <name>AMB</name>
                <channel>2</channel>
                <videolayer>20</videolayer>
                <autoplay>true</autoplay>
                <clonegroupid>abc</clonegroupid>
                <color>#336699</color>
                <timecode>00:00:10:00</timecode>
            </item>
        </items>
    </item>
    <item>
        <type>STILL</type>
        <devicename>Local</devicename>
        <label>Card</label>
        <name>CARD</name>
    </item>
</items>
"##;

    #[test]
    fn a_file_row_and_a_tree_row_convert_without_loss() {
        let rows = rundown_xml::read_items(RUNDOWN).items;
        let back: Vec<FileItem> = rows
            .iter()
            .cloned()
            .map(ItemData::from)
            .map(FileItem::from)
            .collect();
        assert_eq!(back, rows);
    }

    #[test]
    fn open_builds_the_tree_with_colour_timecode_and_clone_links() {
        let mut rundown = CommandRundown::new(TriggerBanks::default());
        rundown.open_xml(RUNDOWN).unwrap();

        let tree = rundown.tree();
        let top = tree.top_level().to_vec();
        assert_eq!(top.len(), 2);
        let group = tree.item(top[0]);
        assert_eq!(group.type_name, "GROUP");
        assert_eq!(group.label, "Opener");
        assert!(group.command.auto_play());
        assert!(tree.node(top[0]).expanded);

        let movie = tree.item(tree.children(Some(top[0]))[0]);
        assert_eq!(
            (
                movie.label.as_str(),
                movie.name.as_str(),
                movie.device_name.as_str()
            ),
            ("Bumper", "AMB", "Local")
        );
        assert_eq!(movie.color, "#336699");
        assert_eq!(movie.timecode, "00:00:10:00");
        assert_eq!(RundownCommand::channel(&movie.command), 2);
        assert_eq!(RundownCommand::videolayer(&movie.command), 20);
        // A file keeps its clone links.
        assert_eq!(movie.command.clone_group_id(), "abc");

        assert!(rundown
            .take_effects()
            .contains(&crate::Effect::AllowRemoteTriggering { enabled: true }));
    }

    #[test]
    fn a_plain_paste_drops_the_clone_links() {
        let mut rundown = CommandRundown::new(TriggerBanks::default());
        rundown
            .paste_xml(RUNDOWN, Place::AfterCurrent, PasteOptions::default())
            .unwrap();
        let tree = rundown.tree();
        let movie = tree.children(Some(tree.top_level()[0]))[0];
        assert_eq!(tree.command(movie).clone_group_id(), "");
    }

    #[test]
    fn save_writes_what_the_format_writes_for_the_same_rows() {
        let mut rundown = CommandRundown::new(TriggerBanks::default());
        rundown.open_xml(RUNDOWN).unwrap();
        let saved = rundown.save_xml(true, "");
        let expected =
            rundown_xml::serialise_rundown(&rundown_xml::read_items(RUNDOWN).items, true, "");
        assert_eq!(saved, expected);

        // And what was saved opens to the same rows.
        let mut again = CommandRundown::new(TriggerBanks::default());
        again
            .open_xml(std::str::from_utf8(&saved).unwrap())
            .unwrap();
        assert_eq!(again.tree().snapshot(), rundown.tree().snapshot());
        assert_eq!(again.snapshot_xml(), rundown.snapshot_xml());
    }

    #[test]
    fn text_that_is_not_a_rundown_is_refused_and_adds_nothing() {
        let mut rundown = CommandRundown::new(TriggerBanks::default());
        assert_eq!(
            rundown.open_xml("<notitems/>"),
            Err(rundown_xml::NOT_RUNDOWN_DATA.to_string())
        );
        assert!(rundown.tree().is_empty());
        assert!(rundown.open_xml("just text").is_err());
    }

    #[test]
    fn a_new_item_starts_with_its_types_colour() {
        assert_eq!(
            new_item("SEPARATOR").unwrap().color,
            "rgba(150, 25, 25, 160)"
        );
        assert_eq!(new_item("MOVIE").unwrap().color, "Transparent");
        assert!(new_item("NOPE").is_none());
    }
}
