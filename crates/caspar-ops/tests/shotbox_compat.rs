//! Item 310: the Shotbox reads and writes its copies through the client's
//! own item factory (`caspar_ops::shotbox::CommandFactory`, i.e.
//! `RundownItemFactory` with `readProperties` / `writeProperties`), so a
//! copy of every item type keeps every property the C++ client wrote.
//!
//! The inputs are the C++ client's own saved rundowns, one per item type
//! (`caspar-commands/tests/compat/rundowns/types`, written by the C++ app).
//! Each one goes into the Shotbox as a drop of rundown XML, is stored and
//! read back, and the stored `<item>` must be the C++ client's `<item>`
//! element, property for property.

use std::path::Path;

use caspar_common::shotbox_rules;
use caspar_ops::host::MemoryConfig;
use caspar_ops::shotbox::{CommandFactory, Shotbox, SETTING};

fn compat_types() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../caspar-commands/tests/compat/rundowns/types")
}

/// The top-level `<item>` elements of a document, with the line breaks and
/// indentation between elements taken out (the rundown file is written
/// indented, the stored Shotbox document is not; text values keep theirs).
fn items(xml: &str) -> Vec<String> {
    let mut compact = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find('>') {
        compact.push_str(&rest[..=at]);
        rest = &rest[at + 1..];
        let blank = rest.len() - rest.trim_start().len();
        if rest[..blank].contains('\n') && rest[blank..].starts_with('<') {
            rest = &rest[blank..];
        }
    }
    compact.push_str(rest);
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    let mut at = 0;
    while at < compact.len() {
        let tail = &compact[at..];
        if tail.starts_with("<item>") {
            if depth == 0 {
                start = at;
            }
            depth += 1;
            at += "<item>".len();
        } else if tail.starts_with("</item>") {
            depth -= 1;
            at += "</item>".len();
            if depth == 0 {
                out.push(compact[start..at].to_string());
            }
        } else {
            at += tail.chars().next().unwrap().len_utf8();
        }
    }
    out
}

#[test]
fn every_type_the_shotbox_takes_keeps_the_cpp_clients_item() {
    let factory = CommandFactory::from_config(&MemoryConfig::default());
    let mut checked = 0;
    let mut entries: Vec<_> = std::fs::read_dir(compat_types())
        .expect("the compat corpus")
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        let item_type = path.file_stem().unwrap().to_str().unwrap().to_string();
        let cpp = std::fs::read_to_string(&path).unwrap();
        let mut shotbox = Shotbox::new();
        let counts = shotbox.add_from_rundown_xml(&cpp, &factory);
        if !shotbox_rules::accepts(&item_type) {
            assert_eq!(counts.added, 0, "{item_type} is refused");
            continue;
        }
        assert_eq!(
            counts.added, counts.offered,
            "{item_type}: every copy is made"
        );
        let mut config = MemoryConfig::default();
        shotbox.save(&mut config, &factory);
        let stored = config.0.get(SETTING).cloned().unwrap_or_default();
        assert_eq!(
            items(&stored),
            items(&cpp),
            "{item_type}: stored as the C++ client wrote it"
        );

        // And back: a load and a second save change nothing.
        let back = Shotbox::load(&config, &factory);
        assert_eq!(back.rows.len(), shotbox.rows.len(), "{item_type}");
        let mut again = MemoryConfig::default();
        back.save(&mut again, &factory);
        assert_eq!(
            again.0.get(SETTING),
            Some(&stored),
            "{item_type}: load and save"
        );
        checked += 1;
    }
    // Every type but groups and gateways (see caspar-ui tests/shotbox_types.rs).
    assert_eq!(checked, 42);
}
