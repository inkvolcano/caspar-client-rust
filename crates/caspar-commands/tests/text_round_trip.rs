//! Labels in any script survive the clipboard and the rundown file exactly,
//! UTF-16 unit for UTF-16 unit (item 276): right-to-left text, bidi controls,
//! emoji ZWJ sequences, flags and tag sequences, skin tones, variation
//! selectors, stacked combining marks and conjuncts. The C++ client keeps
//! them as QString; the copied XML (`QClipboard::setText`) and the saved file
//! are UTF-8 of the same units. The random differential
//! (crates/caspar-rundown/tests/differential_xml.rs) holds the same strings
//! against the C++ reader and writer.

use caspar_commands::rundown_xml::{self, ItemData};

const TEXTS: &[&str] = &[
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} 123",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} \u{661}\u{662}",
    "Intro \u{5d0}\u{5d1}\u{5d2} (1) outro",
    "\u{202e}override\u{202c} \u{200f}rlm\u{200e} \u{2067}isolate\u{2069}",
    "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}",
    "\u{1f1f3}\u{1f1f1}\u{1f1fa}\u{1f1f8} \u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
    "\u{1f44d}\u{1f3fd} \u{2764}\u{fe0f} \u{263a}\u{fe0e}",
    "e\u{301}\u{302}\u{323} Z\u{36b}\u{36c} caf\u{e9} cafe\u{301}",
    "\u{915}\u{94d}\u{937} \u{e01}\u{e49}\u{e33} \u{d55c}\u{1100}\u{1161}\u{11a8}",
];

fn row(text: &str) -> ItemData {
    let mut item = ItemData::new("MOVIE").expect("MOVIE");
    item.label = text.to_string();
    item.name = text.to_string();
    item.device_name = "Studio A".into();
    item
}

fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[test]
fn every_script_survives_copy_and_paste() {
    let items: Vec<ItemData> = TEXTS.iter().map(|t| row(t)).collect();
    let copied = rundown_xml::copy_items(&items);
    let pasted = rundown_xml::read_items(&copied);
    assert_eq!(pasted.error, None);
    assert_eq!(pasted.items.len(), TEXTS.len());
    for (text, item) in TEXTS.iter().zip(&pasted.items) {
        assert_eq!(units(&item.label), units(text), "label {text:?}");
        assert_eq!(units(&item.name), units(text), "name {text:?}");
    }
}

#[test]
fn every_script_survives_save_and_open() {
    let items: Vec<ItemData> = TEXTS.iter().map(|t| row(t)).collect();
    let saved = rundown_xml::serialise_rundown(&items, false, "");
    let text = String::from_utf8(saved).expect("UTF-8");
    let opened = rundown_xml::read_items(&text);
    assert_eq!(opened.error, None);
    for (want, item) in TEXTS.iter().zip(&opened.items) {
        assert_eq!(units(&item.label), units(want), "label {want:?}");
    }
    // And again: a second save is the same file.
    let again = rundown_xml::serialise_rundown(&opened.items, false, "");
    assert_eq!(String::from_utf8(again).unwrap(), text);
}
