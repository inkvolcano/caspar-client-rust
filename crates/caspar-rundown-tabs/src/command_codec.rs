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
        let expected = rundown_xml::serialise_rundown(
            &rundown_xml::read_items(TWO).items,
            true,
            "12:00:00",
        );
        assert_eq!(saved, expected);
    }
}
