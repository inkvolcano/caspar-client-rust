//! The text-level readers of a saved rundown that exist so far: the hard out
//! it carries, the XML escapes, and the undo snapshot (pictures swapped for
//! keys, then `qCompress`ed).
//!
//! The full rundown reader (`caspar-core`'s command deserialisation) joins
//! here once it is on main.
#![no_main]

use caspar_common::{rundown_timing, undo_snapshot, xml};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);

    let _ = rundown_timing::hard_out_in(&text);
    let _ = rundown_timing::parse_hard_out(&text);

    let _ = xml::decode(&text);
    let encoded = xml::encode(&text);
    // Encoding leaves no character that decoding would turn into markup.
    assert!(!encoded.contains(['<', '>', '"', '\'', '\n', '\r', '\t']));

    // An undo step gives back exactly the rundown it took, except a leading
    // byte-order mark: `QString::fromUtf8` drops it in the original too, and a
    // rundown the client writes never starts with one.
    let taken = text.trim_start_matches('\u{FEFF}');
    assert!(undo_snapshot::unpack(&undo_snapshot::pack(taken)) == taken);

    // A damaged snapshot reads as something, never a crash. Kept small: zlib
    // inflates up to ~1000:1 and the input is attacker-sized.
    if data.len() <= 4096 {
        let _ = undo_snapshot::unpack(data);
    }
});
