//! Rundown files on disk: what File > Open reads, what File > Save writes, the
//! auto-save recovery copy, and preset files.
//!
//! [`rundown_xml`] is the `<items>` format itself; this is
//! the file around it, as `RundownTreeWidget::openRundown`, `saveRundown`,
//! `autoSaveTo` and `openAutoSaveCopy` and `LibraryWidget::importPreset` and
//! `exportPreset` handle it. The rundown file compatibility corpus in
//! `tests/compat` (written by `oracle/rundown`) checks every function here
//! against the original's bytes.
//!
//! Two things a file goes through on the way in that are easy to miss:
//!
//! * The original opens rundowns and presets in Qt's text mode, which drops
//!   every carriage return before anything parses it. A value saved with a
//!   carriage return in it (from `&#13;` in a hand-edited file) is written
//!   raw, so it is gone again the next time the file opens.
//! * Pasting rows settles trigger banks: the first row to carry a bank keeps
//!   it and a later row with the same bank loses it, looking at top-level rows
//!   and their children only (a row inside an inner group keeps its number).

use std::collections::HashSet;

use caspar_common::auto_save_naming;
use caspar_common::global::trigger_bank::BANK_COUNT;
use caspar_common::rundown_timing;

use crate::rundown_xml::{self, ItemData, ReadItems};

/// `QFile::open(ReadOnly | Text)` then `readAll` as UTF-8: every carriage
/// return dropped, a leading byte order mark dropped, and each byte that is
/// not valid UTF-8 one U+FFFD (`QString::fromUtf8`).
pub fn read_text(bytes: &[u8]) -> String {
    let without_cr: Vec<u8> = bytes.iter().copied().filter(|&b| b != b'\r').collect();
    let text = qtcompat::utf8::from_utf8(&without_cr);
    // openRundown removes one more, as the QTextStream it replaced did.
    match text.strip_prefix('\u{FEFF}') {
        Some(rest) => rest.to_string(),
        None => text,
    }
}

/// An open rundown tab: its rows, its remote triggering switch and its hard
/// out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OpenedRundown {
    /// The rows that were read, and why reading stopped if it did.
    pub read: ReadItems,
    /// The hard out the timing bar shows, normalised (`HH:MM:SS`), or empty.
    pub hard_out: String,
}

impl OpenedRundown {
    /// Whether the original reports the file as opened (`pasteXml` returned
    /// true). Rows read before a failure are still in the tab.
    pub fn loaded(&self) -> bool {
        self.read.error.is_none()
    }

    /// The tab's "allow remote triggering" switch: what the file said, or off
    /// in a new tab when it said nothing.
    pub fn allow_remote_triggering(&self) -> bool {
        self.read.allow_remote_triggering.unwrap_or(false)
    }

    /// `serialiseRundown`: the bytes File > Save writes for this tab.
    pub fn save(&self) -> Vec<u8> {
        rundown_xml::serialise_rundown(
            &self.read.items,
            self.allow_remote_triggering(),
            &self.hard_out,
        )
    }
}

/// `openRundown`: a rundown file's bytes as an empty tab reads them. Banks are
/// settled as in a client that has no other bank held.
///
/// The original's `TriggerBankRegistry` is one map for the whole client, so a
/// file opened while another tab holds bank 3 loses bank 3 on its own row.
/// A host with other tabs open must read with [`paste`]`(text, true, &mut
/// held_by_other_tabs)` (and [`read_text`] for the text) instead.
pub fn open_rundown(bytes: &[u8]) -> OpenedRundown {
    open_rundown_text(&read_text(bytes))
}

/// [`open_rundown`] once the file is text: `pasteXml` with clone links kept,
/// then the hard out from the text.
pub fn open_rundown_text(text: &str) -> OpenedRundown {
    OpenedRundown {
        read: paste(text, true, &mut HashSet::new()),
        hard_out: rundown_timing::hard_out_in(text),
    }
}

/// `pasteXml` into an empty tree: the rows of a rundown, a paste or a preset
/// dropped on a rundown. Without `preserve_clone_links` (a paste or a preset)
/// every row read leaves its clone group, as an independent copy. Banks are
/// then settled against `held` (see [`settle_trigger_banks`]).
pub fn paste(text: &str, preserve_clone_links: bool, held: &mut HashSet<i32>) -> ReadItems {
    let mut read = rundown_xml::read_items(text);
    if !preserve_clone_links {
        for item in read.items.iter_mut() {
            leave_clone_groups(item);
        }
    }
    // pasteXml leaves before settling banks when reading fails part-way.
    if read.error.is_none() {
        settle_trigger_banks(&mut read.items, held);
    }
    read
}

fn leave_clone_groups(item: &mut ItemData) {
    item.command.base_mut().set_clone_group_id("");
    item.command.take_signals();
    for child in item.children.iter_mut() {
        leave_clone_groups(child);
    }
}

/// The end of `pasteXml`: each top-level row and then its children, in
/// order, takes its bank if no row holds it yet and loses it (bank 0) if one
/// does. Rows inside an inner group are not looked at. `TriggerBankRegistry`
/// ignores banks outside `1..=BANK_COUNT`, so those are never held and never
/// cleared. `held` is the banks rows elsewhere hold already; it gains the
/// banks taken here.
pub fn settle_trigger_banks(items: &mut [ItemData], held: &mut HashSet<i32>) {
    let mut settle = |item: &mut ItemData| {
        let bank = item.command.base().trigger_bank();
        if bank <= 0 {
            return;
        }
        if !held.contains(&bank) {
            if (1..=BANK_COUNT).contains(&bank) {
                held.insert(bank);
            }
        } else {
            item.command.base_mut().set_trigger_bank(0);
            item.command.take_signals();
        }
    };
    for item in items.iter_mut() {
        settle(item);
        for child in item.children.iter_mut() {
            settle(child);
        }
    }
}

/// `autoSaveTo`: the marker line naming the rundown's own path, then the
/// rundown exactly as File > Save would write it.
pub fn auto_save_payload(active_rundown: &str, rundown: &[u8]) -> Vec<u8> {
    let mut payload = auto_save_naming::marker_line_for(active_rundown);
    payload.push(b'\n');
    payload.extend_from_slice(rundown);
    payload
}

/// `openAutoSaveCopy`: the rundown in a recovery copy, its marker line
/// dropped. `None` when the copy starts with the marker but has no line
/// break (the original gives up on it).
pub fn auto_save_rundown(bytes: &[u8]) -> Option<&[u8]> {
    if !bytes.starts_with(auto_save_naming::marker()) {
        return Some(bytes);
    }
    let newline = bytes.iter().position(|&b| b == b'\n')?;
    Some(&bytes[newline + 1..])
}

/// `openAutoSaveCopy`, then `openRundown` on what is left.
pub fn open_auto_save(bytes: &[u8]) -> Option<OpenedRundown> {
    auto_save_rundown(bytes).map(open_rundown)
}

/// `importPreset`: what the preset table holds after importing a file.
/// (`None` for an empty file, which the original skips.)
pub fn import_preset(bytes: &[u8]) -> Option<String> {
    let text = read_text(bytes);
    (!text.is_empty()).then_some(text)
}

/// `exportPreset`: a preset's text as the file holds it (UTF-8, no byte
/// order mark).
pub fn export_preset(preset: &str) -> Vec<u8> {
    preset.as_bytes().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_mode_drops_every_carriage_return_and_one_bom() {
        assert_eq!(read_text(b"\xEF\xBB\xBFa\r\nb\rc"), "a\nbc");
        assert_eq!(read_text(b"a\xFFb"), "a\u{FFFD}b");
    }

    #[test]
    fn a_marker_without_a_line_break_is_refused() {
        let mut bytes = auto_save_naming::marker().to_vec();
        bytes.extend_from_slice(b"x -->");
        assert_eq!(auto_save_rundown(&bytes), None);
        assert_eq!(auto_save_rundown(b"<items/>"), Some(&b"<items/>"[..]));
    }

    #[test]
    fn only_a_file_read_to_the_end_counts_as_loaded() {
        assert!(open_rundown(b"<items></items>").loaded());
        assert!(!open_rundown(b"<other/>").loaded());
        assert!(!open_rundown(b"<items><item>").loaded());
    }
}
