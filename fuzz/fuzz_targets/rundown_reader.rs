//! The full rundown reader: a file's bytes through File > Open (text mode,
//! `read_xml`, every item type's `readProperties`, bank settling), then File >
//! Save, the undo snapshot, a preset drop and an auto-save restore.
//!
//! Besides "no panic": what the client saves opens and saves to the same
//! bytes again after one round (the first save may normalise: numbers,
//! defaults, a carriage return inside a value that text mode drops on the
//! next open), and an undo snapshot restores exactly the rows it took.
#![no_main]

use std::collections::HashSet;

use caspar_commands::rundown_file;
use caspar_commands::rundown_xml;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let opened = rundown_file::open_rundown(data);
    let first = opened.save();

    // Whatever was read, saving it twice settles, except that a value which
    // still starts with a byte order mark loses one on each read, as
    // `QString::fromStdWString` drops it in the original.
    let second = rundown_file::open_rundown(&first).save();
    let third = rundown_file::open_rundown(&second).save();
    assert!(
        String::from_utf8_lossy(&third)
            == String::from_utf8_lossy(&second).replace(">\u{FEFF}", ">"),
        "saving a saved rundown again changed it"
    );

    // The undo snapshot gives back the rows it was taken from.
    let snapshot = rundown_xml::serialize_tree(&opened.read.items);
    let restored = rundown_xml::read_items(&snapshot);
    assert!(restored.error.is_none(), "a snapshot does not read: {:?}", restored.error);
    assert!(
        rundown_xml::serialize_tree(&restored.items) == snapshot.replace(">\u{FEFF}", ">")
    );

    // The same bytes as a preset dropped on a rundown, and as a recovery copy.
    let text = rundown_file::read_text(data);
    let _ = rundown_xml::copy_items(&rundown_file::paste(&text, false, &mut HashSet::new()).items);
    let _ = rundown_file::open_auto_save(data).map(|r| r.save());
});
