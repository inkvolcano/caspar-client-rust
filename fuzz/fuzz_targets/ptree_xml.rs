//! `boost::property_tree::read_xml` (RapidXML) as caspar-commands ports it:
//! rundowns, presets, clipboard and linked-clone XML all go through it, and
//! a ptree's typed getters (`get<int>`, `get<bool>`, ...).
//!
//! Besides "no panic": an error names a line inside the text, and every
//! getter answers on every node.
#![no_main]

use caspar_commands::ptree::{self, Ptree, PtreeError};
use libfuzzer_sys::fuzz_target;

fn walk(tree: &Ptree, depth: usize) {
    for key in ["", "type", "label", "<xmlattr>", "a.b", "items.item"] {
        let _ = tree.count(key);
        let _ = tree.get_str(key, "");
        let _ = tree.get_i32(key, 0);
        let _ = tree.get_bool(key, false);
        let _ = tree.get_f32(key, 0.0);
        let _ = tree.get_f64(key, 0.0);
        let _ = tree.try_i32(key);
        let _ = tree.try_bool(key);
    }
    let _ = ptree::parse_i32(&tree.data);
    let _ = ptree::parse_bool(&tree.data);
    let _ = ptree::parse_f32(&tree.data);
    let _ = ptree::parse_f64(&tree.data);
    if depth < 64 {
        for (_, child) in &tree.children {
            walk(child, depth + 1);
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    match ptree::read_xml(&text) {
        Ok(tree) => walk(&tree, 0),
        Err(PtreeError::Parse { message, line }) => {
            // Boost counts newlines in RapidXML's buffer after it expanded
            // character references in place, so `&#10;` before the error
            // adds a line, and the bytes left behind an expansion are
            // counted again. The port keeps that; the bound allows for it.
            let lines = 2 * (text.matches('\n').count() + text.matches('&').count()) + 1;
            assert!(!message.is_empty());
            assert!(line >= 1 && line <= lines, "error line {line} of {lines}");
        }
        Err(other) => panic!("read_xml failed with {other:?}"),
    }
});
