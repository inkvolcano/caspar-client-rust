//! The rundown XML of the real command types (`caspar_commands::Command`),
//! through `caspar_rundown::file`.

use caspar_commands::rundown_xml::{self, ItemData as FileItem};
use caspar_commands::Command;
use caspar_rundown::{file, ItemData};

use crate::codec::{Document, XmlCodec};

/// [`XmlCodec`] for a workspace of real commands: the format the C++ client
/// reads and writes.
#[derive(Clone, Copy, Debug, Default)]
pub struct CommandCodec;

fn file_rows(items: &[ItemData<Command>]) -> Vec<FileItem> {
    items.iter().cloned().map(FileItem::from).collect()
}

impl XmlCodec<Command> for CommandCodec {
    fn read(&self, xml: &str) -> Result<Document<Command>, String> {
        let read = file::read(xml);
        // Text that is not rundown XML reads as no rows and the "not
        // rundown data" error: nothing to paste and nothing to say.
        if read.items.is_empty() {
            if let Some(error) = read.error {
                return Err(error);
            }
        }
        Ok(Document {
            items: read.items,
            allow_remote_triggering: read.allow_remote_triggering,
            error: read.error,
        })
    }

    fn write_items(&self, items: &[ItemData<Command>]) -> String {
        rundown_xml::copy_items(&file_rows(items))
    }

    /// The original edits the clipboard's own XML through Boost and writes
    /// it back with `write_xml`: one line, no indentation.
    fn relink_clipboard(
        &self,
        text: &str,
        items: &[ItemData<Command>],
        ids: &[Option<String>],
    ) -> String {
        rundown_xml::relink_clipboard(text, |n| ids.get(n).cloned().flatten())
            .unwrap_or_else(|_| self.write_items(items))
    }

    fn write_rundown(
        &self,
        items: &[ItemData<Command>],
        allow_remote_triggering: bool,
        hard_out: &str,
    ) -> Vec<u8> {
        rundown_xml::serialise_rundown(&file_rows(items), allow_remote_triggering, hard_out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<items>
    <allowremotetriggering>true</allowremotetriggering>
    <item>
        <type>MOVIE</type>
        <devicename>Local</devicename>
        <label>Bumper</label>
        <name>AMB</name>
    </item>
    <item>
        <type>STILL</type>
        <devicename>Local</devicename>
        <label>Card</label>
        <name>CARD</name>
    </item>
</items>
"#;

    #[test]
    fn reads_rows_and_the_remote_triggering_flag() {
        let document = CommandCodec.read(TWO).unwrap();
        assert_eq!(document.items.len(), 2);
        assert_eq!(document.items[0].item.label, "Bumper");
        assert_eq!(document.allow_remote_triggering, Some(true));
        assert_eq!(document.error, None);
    }

    #[test]
    fn ordinary_text_is_not_a_rundown() {
        assert!(CommandCodec.read("just some text").is_err());
        assert!(CommandCodec.read("<notitems/>").is_err());
    }

    #[test]
    fn what_copy_writes_reads_back_as_the_same_rows() {
        let rows = CommandCodec.read(TWO).unwrap().items;
        let copied = CommandCodec.write_items(&rows);
        assert_eq!(CommandCodec.read(&copied).unwrap().items, rows);
    }

    #[test]
    fn what_save_writes_is_the_formats_own_bytes() {
        let rows = CommandCodec.read(TWO).unwrap().items;
        let saved = CommandCodec.write_rundown(&rows, true, "12:00:00");
        let expected =
            rundown_xml::serialise_rundown(&rundown_xml::read_items(TWO).items, true, "12:00:00");
        assert_eq!(saved, expected);
    }

    // Paste as Linked Clones writes the clipboard as the original does (Boost).
    #[test]
    fn paste_as_linked_clones_writes_the_clipboard_back_through_boost() {
        let rows = CommandCodec.read(TWO).unwrap().items;
        let ids = [Some("g1".to_string()), None];
        let written = CommandCodec.relink_clipboard(TWO, &rows, &ids);
        // Boost's write_xml: its own declaration, then no indentation.
        assert!(written.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<items>"));
        assert!(!written.contains("\n        <type>"));
        assert_eq!(
            written.matches("<clonegroupid>g1</clonegroupid>").count(),
            1
        );
        assert_eq!(written.matches("<clonegroupid>").count(), 1);
        let back = CommandCodec.read(&written).unwrap().items;
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].item.command.clone_group_id(), "g1");
        // Text that Boost cannot read falls back to the copy format.
        assert_eq!(
            CommandCodec.relink_clipboard("<items>", &rows, &ids),
            CommandCodec.write_items(&rows)
        );
    }
}
