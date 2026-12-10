//! `Common/UndoSnapshot.h`: a rundown as an undo step keeps it - compressed.
//!
//! Every structural edit - move, delete, drag, group, paste - stores the whole
//! rundown twice, before and after, and a tab keeps fifty such steps. Held as
//! text that is two copies of the rundown per step: for the largest real
//! rundown here (520 KB on disk) about 100 MB of undo history in one tab.
//! Rundown XML is extremely repetitive, so zlib at its fastest level takes a
//! copy to 14 KB in a couple of milliseconds.
//!
//! Reference images are the exception to "repetitive": a picture is 30-60 KB
//! of base64 that zlib barely shrinks, and a rundown of lower thirds can carry
//! twenty. So each picture is taken out of the step and held once, shared by
//! every step that has it, and the step keeps a short key in its place.
//! Pictures are not let go during the session - a rundown's worth is small
//! next to fifty copies of it.
//!
//! A packed step is `qCompress` format - the length as four big-endian bytes,
//! then a zlib stream at level 1 - so a step packed by either client unpacks
//! in the other (the oracle unpacks the original's own steps). The compressed
//! bytes themselves are not the original's: miniz_oxide at level 1 chooses its
//! blocks differently from Qt's zlib. A step never leaves memory, so nothing
//! on disk or on the wire depends on them.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Mutex, OnceLock};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

const OPEN: &str = "<referenceimage>";
const CLOSE: &str = "</referenceimage>";

/// Key -> picture, for every picture any step has held.
fn pictures() -> &'static Mutex<HashMap<String, String>> {
    static HELD: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    HELD.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Walks every complete `<referenceimage>...</referenceimage>`, handing the
/// content to `replace` and keeping everything else. A cut-off element at the
/// end is left as it is.
fn map_pictures(xml: &str, mut replace: impl FnMut(&str) -> String) -> String {
    let Some(mut at) = xml.find(OPEN) else {
        return xml.to_string();
    };

    let mut out = String::with_capacity(xml.len());
    let mut from = 0;
    loop {
        let start = at + OPEN.len();
        let Some(end) = xml[start..].find(CLOSE).map(|end| end + start) else {
            break;
        };

        out.push_str(&xml[from..start]);
        out.push_str(&replace(&xml[start..end]));
        from = end;
        match xml[end + CLOSE.len()..].find(OPEN) {
            Some(next) => at = next + end + CLOSE.len(),
            None => break,
        }
    }

    out.push_str(&xml[from..]);
    out
}

/// Each picture replaced by `"@"` and its SHA-1. A real picture starts with
/// `"data:"`, so a key can never be mistaken for one.
pub fn without_pictures(xml: &str) -> String {
    let mut held = pictures()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map_pictures(xml, |picture| {
        let key = format!("@{}", sha1_smol::Sha1::from(picture.as_bytes()).digest());
        held.insert(key.clone(), picture.to_string());
        key
    })
}

/// Each key put back as its picture. A key that was never held comes back
/// empty, as `QHash::value` gives it.
pub fn with_pictures(xml: &str) -> String {
    let held = pictures()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map_pictures(xml, |key| {
        if key.starts_with('@') {
            held.get(key).cloned().unwrap_or_default()
        } else {
            key.to_string()
        }
    })
}

/// `qCompress(data, level)`.
pub(crate) fn q_compress(data: &[u8], level: u32) -> Vec<u8> {
    if data.is_empty() {
        return vec![0; 4];
    }
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    let mut encoder = ZlibEncoder::new(&mut out, Compression::new(level));
    encoder
        .write_all(data)
        .expect("writing to memory cannot fail");
    encoder.finish().expect("writing to memory cannot fail");
    out
}

/// `qUncompress(data)`: empty when the data is not a `qCompress` block.
pub(crate) fn q_uncompress(data: &[u8]) -> Vec<u8> {
    if data.len() < 4 {
        return Vec::new();
    }
    let expected = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
    if expected == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(expected.min(64 << 20));
    match ZlibDecoder::new(&data[4..]).read_to_end(&mut out) {
        Ok(_) => out,
        Err(_) => Vec::new(),
    }
}

/// An undo step's rundown, packed.
pub fn pack(xml: &str) -> Vec<u8> {
    q_compress(without_pictures(xml).as_bytes(), 1)
}

/// An undo step's rundown, given back exactly.
pub fn unpack(packed: &[u8]) -> String {
    with_pictures(&crate::qt::from_utf8(&q_uncompress(packed)))
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-undosnapshot.cpp`: an undo step gives back
    //! exactly the rundown it took.
    //!
    //! A round trip that lost or changed anything would be an undo that
    //! quietly restores a different rundown, so the round trip is checked on
    //! the text a rundown actually holds: names in other scripts, XML escapes,
    //! line endings, and nothing at all.

    use super::*;

    fn round_trip(xml: &str, what: &str) {
        assert!(unpack(&pack(xml)) == xml, "{what}");
    }

    #[test]
    fn text_comes_back_exactly() {
        round_trip("", "the empty rundown");
        round_trip("<items></items>", "a rundown with no items");
        round_trip(
            "<items><item><label>S\u{e9}ville \u{2014} \u{6771}\u{4eac} \u{1f3ac}</label></item></items>",
            "names with accents, a dash, CJK and an emoji",
        );
        round_trip(
            "<items>\r\n<item><templatedata>&lt;b&gt; &amp; &quot;x&quot;</templatedata></item>\r\n</items>\n",
            "escapes and mixed line endings",
        );
    }

    #[test]
    fn a_large_rundown_is_small() {
        // A large, repetitive rundown, like a real one.
        let mut big = String::from("<items>");
        for i in 0..5000 {
            big += &format!(
                "<item><type>MOVIE</type><label>CLIP_{i}</label><devicename>Server A</devicename>\
                 <channel>1</channel><videolayer>10</videolayer><delay>0</delay></item>"
            );
        }
        big += "</items>";
        let packed = pack(&big);
        assert!(
            unpack(&packed) == big,
            "a 5,000-item rundown comes back exactly"
        );
        // The original measures memory as UTF-16: two bytes a character.
        let held = big.encode_utf16().count() * 2;
        assert!(
            packed.len() * 10 < held,
            "and is stored in under a tenth of the memory"
        );
    }

    #[test]
    fn reference_images_are_held_once() {
        let mut picture = String::from("data:image/jpeg;base64,");
        for i in 0..4000u32 {
            picture.push(char::from(b'A' + ((i * 7919) % 26) as u8));
        }
        let mut with_images = String::from("<items>");
        for i in 0..20 {
            with_images += &format!(
                "<item><label>LT {i}</label><referenceimage>{picture}{i}</referenceimage></item>"
            );
        }
        with_images += "</items>";
        round_trip(
            &with_images,
            "a rundown with twenty reference images comes back exactly",
        );
        let first = pack(&with_images);
        let again = pack(&with_images);
        assert!(
            q_uncompress(&first).len() < 20 * 200,
            "a step keeps keys, not the pictures"
        );
        assert!(first == again, "the same rundown packs the same way twice");
        round_trip(
            "<items><item><referenceimage></referenceimage></item></items>",
            "an empty picture element",
        );
        round_trip(
            "<items><item><referenceimage>data:image/png;base64,AAAA",
            "a cut-off picture element is left as it is",
        );
    }

    #[test]
    fn not_a_packed_step_is_nothing() {
        assert!(q_uncompress(b"").is_empty() && q_uncompress(b"\0\0\0\x05junk").is_empty());
        assert_eq!(q_compress(b"", 1), vec![0, 0, 0, 0]);
    }
}
