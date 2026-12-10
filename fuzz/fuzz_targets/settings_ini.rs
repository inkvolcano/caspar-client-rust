//! QSettings INI files as caspar-settings reads and writes them (the C++
//! client's settings, Push tool settings, imported legacy INI), and the
//! `@Variant(...)` payloads inside them (`QDataStream`).
//!
//! Besides "no panic": what `write` produces reads back to text that writes
//! the same again, with either line ending, and a variant payload settles
//! after one decode and encode.
#![no_main]

use caspar_settings::{datastream, ini};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let parsed = ini::parse(data);
    for key in ["General/a", "a/b/c", "", "%U0041"] {
        let _ = ini::section_for_key(parsed.sections.iter().map(|s| s.name.as_str()), key);
    }
    // Writing what was read may change a file once or a few times before it
    // settles, exactly as Qt's writeIniFile/readIniSection do:
    // - a key with a leading "/" (`[/a]`; readIniSection does not normalise)
    //   loses one slash per round, because writing splits at the first one;
    // - a section named "general" in any case is written `[%General]` and
    //   reads back as "General";
    // - a U+FEFF in a value is written as itself, and reading decodes each
    //   run between escapes with QString::fromUtf8, which drops one at the
    //   start of a run.
    // So: it settles within a few rounds, and a file whose keys are all
    // normalised (as setValue makes them) reads back with no format error.
    let slashes = parsed
        .map
        .keys()
        .map(|k| k.0.chars().take_while(|&c| c == '/').count())
        .max()
        .unwrap_or(0);
    let normalised = parsed.map.keys().all(|k| ini::normalized_key(&k.0) == k.0);
    for eol in ["\n", "\r\n"] {
        let mut text = ini::write(&parsed.map, eol);
        if normalised {
            let again = ini::parse(&text);
            assert!(
                !again.file_format_error && !again.section_format_error,
                "written INI does not read cleanly:\n{}",
                String::from_utf8_lossy(&text)
            );
        }
        let mut rounds = 0;
        loop {
            let next = ini::write(&ini::parse(&text).map, eol);
            if next == text {
                break;
            }
            rounds += 1;
            assert!(
                rounds <= slashes + 3,
                "writing what was read does not settle:\n{}\n---\n{}",
                String::from_utf8_lossy(&text),
                String::from_utf8_lossy(&next)
            );
            text = next;
        }
    }

    // QDataStream variants, as `@Variant(...)` holds them.
    let value = datastream::decode(data);
    let encoded = datastream::encode(&value);
    let again = datastream::encode(&datastream::decode(&encoded));
    assert!(encoded == again, "encode(decode(x)) does not settle");

    // Key escaping.
    let text = String::from_utf8_lossy(data);
    let mut escaped = Vec::new();
    ini::escape_key(&text, &mut escaped);
    let mut back = Vec::new();
    ini::unescape_key(&escaped, &mut back);
    assert!(
        back == text.encode_utf16().collect::<Vec<_>>(),
        "unescape(escape({text:?})) != itself"
    );
});
