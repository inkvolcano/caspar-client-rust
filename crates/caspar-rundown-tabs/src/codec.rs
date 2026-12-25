//! Rundown XML in and out.
//!
//! The rows of a rundown are `caspar_rundown::ItemData<C>`; the XML they are
//! saved and copied as belongs to the command types. Whoever joins the two
//! implements [`XmlCodec`]: for `caspar_commands::Command` that is
//! `caspar_commands::rundown_xml` (`read_items`, `copy_items`,
//! `serialise_rundown`).

use caspar_rundown::{ItemData, Share};

/// What reading rundown XML gives.
#[derive(Debug, PartialEq)]
pub struct Document<C> {
    /// The rows read, in order. When reading stopped at a damaged row these
    /// are the rows before it.
    pub items: Vec<ItemData<C>>,
    /// `<allowremotetriggering>` of the `<items>` element, when it has one.
    pub allow_remote_triggering: Option<bool>,
    /// Why reading stopped early (a value of the wrong type inside an item):
    /// the text the original shows as `lastParseError()`.
    pub error: Option<String>,
}

impl<C: Share> Clone for Document<C> {
    fn clone(&self) -> Self {
        Document {
            items: self.items.clone(),
            allow_remote_triggering: self.allow_remote_triggering,
            error: self.error.clone(),
        }
    }
}

impl<C> Default for Document<C> {
    fn default() -> Self {
        Document {
            items: Vec::new(),
            allow_remote_triggering: None,
            error: None,
        }
    }
}

/// The rundown file and clipboard format for one command type.
pub trait XmlCodec<C> {
    /// `parseRundownXml` and the reading half of `pasteXml`. `Err` is text
    /// that is not XML or has no `<items>` element: nothing is pasted and
    /// nothing is announced, which is what Ctrl+V over ordinary text does.
    fn read(&self, xml: &str) -> Result<Document<C>, String>;

    /// `copySelectedItems`: the text Copy puts on the clipboard for these
    /// rows.
    fn write_items(&self, items: &[ItemData<C>]) -> String;

    /// `pasteItemsAsLinkedClones` writing the clipboard back: `text`, the
    /// clipboard as it was read, with `ids[n]` put into the n-th copied row
    /// where it is `Some` (top-level rows in order, each followed by the rows
    /// directly inside it). `items` are those rows with the ids in. The
    /// default writes `items` in the copy format.
    fn relink_clipboard(
        &self,
        text: &str,
        items: &[ItemData<C>],
        ids: &[Option<String>],
    ) -> String {
        let _ = (text, ids);
        self.write_items(items)
    }

    /// `RundownTreeWidget::serialiseRundown`: the bytes File > Save writes.
    fn write_rundown(
        &self,
        items: &[ItemData<C>],
        allow_remote_triggering: bool,
        hard_out: &str,
    ) -> Vec<u8>;
}
