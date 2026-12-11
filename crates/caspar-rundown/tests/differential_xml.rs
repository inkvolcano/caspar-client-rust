//! Differential test of rundown XML against the original C++ client (item 166).
//!
//! Random rundowns go through File > Open and File > Save in the Rust client
//! and in the original. A rundown is made from the item templates in
//! caspar-commands' compatibility corpus (every one of the 46 item types, each
//! with every property set, as the original wrote them), then changed at
//! random: values swapped for odd ones (numbers Boost refuses, `-0`, huge
//! numbers, whitespace, entities, character references, carriage returns,
//! emoji, invalid UTF-8), elements dropped, repeated or added, nested groups
//! (as deep as the original reads, and deeper), clone groups shared between
//! rows, trigger banks repeated or out of range, a hard out, and the text
//! written in different ways (indents, CRLF, CDATA, comments, attributes, a
//! byte order mark, no XML declaration). A few documents are broken on
//! purpose (a group without `<items>`, a truncated file).
//!
//! For each rundown it checks that:
//!
//! 1. the Rust client saves the same bytes as the original (and both report
//!    the same error when the file is unreadable);
//! 2. the original, opening what the Rust client saved, saves those bytes
//!    again: it reads the Rust output to the rows the Rust client has;
//! 3. the Rust client, opening what the original saved, reads the same rows
//!    as from its own save and saves the original's bytes again;
//! 4. the rundown the window holds (`Rundown<Command>::open_xml` / `save_xml`)
//!    saves the same bytes as the file layer (`rundown_file`), so the check
//!    covers the code path the app uses, not only the format crate.
//!
//! Without the C++ client the test replays a fixed seed against
//! `tests/golden/differential_xml.docs.gz`, which `oracle/rundown_diff/build.sh`
//! writes with the original. That script also runs the ignored test
//! `live_against_the_original` on thousands of fresh random rundowns:
//!
//! ```text
//! RUNDOWN_DIFF_ORACLE=oracle/rundown_diff/build/rundown_diff \
//! RUNDOWN_DIFF_CASES=5000 RUNDOWN_DIFF_SEED=42 \
//!   cargo test -p caspar-rundown --test differential_xml live -- --ignored --nocapture
//! ```
//!
//! A failure prints the seed and case and leaves the input and both outputs in
//! `target/rundown-diff-failures/`.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use caspar_commands::ptree::{self, Ptree};
use caspar_commands::rundown_file::{self, OpenedRundown};
use caspar_common::rundown_timing;
use caspar_rundown::{file, CommandRundown, TriggerBanks};

/// The fixed seed and size of the golden CI replays.
const GOLDEN_SEED: u64 = 0x1660_2026_1210;
const GOLDEN_CASES: usize = 400;

// ---------------------------------------------------------------- random

/// SplitMix64: small, fast and the same on every platform, so a seed names
/// the same rundown everywhere.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    /// True with probability `percent` / 100.
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

// ---------------------------------------------------------------- templates

/// Every item the original wrote in the compatibility corpus, by type: the
/// defaults and variants A and B of each of the 46 types.
fn templates() -> BTreeMap<String, Vec<Ptree>> {
    let compat =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../caspar-commands/tests/compat/rundowns");
    let mut files: Vec<PathBuf> = std::fs::read_dir(compat.join("types"))
        .expect("caspar-commands' compat corpus")
        .map(|entry| entry.unwrap().path())
        .collect();
    files.push(compat.join("defaults.xml"));
    files.sort();

    let mut by_type: BTreeMap<String, Vec<Ptree>> = BTreeMap::new();
    for path in files {
        let text = rundown_file::read_text(&std::fs::read(&path).unwrap());
        let root = ptree::read_xml(&text).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        let items = root.child("items").expect("<items>");
        collect(items, &mut by_type);
    }
    assert_eq!(by_type.len(), 46, "every item type has a template");
    by_type
}

fn collect(items: &Ptree, by_type: &mut BTreeMap<String, Vec<Ptree>>) {
    for (key, item) in &items.children {
        if key != "item" {
            continue;
        }
        let mut template = item.clone();
        if let Some(inner) = item.child("items") {
            collect(inner, by_type);
            template.children.retain(|(k, _)| k != "items");
        }
        by_type
            .entry(item.get_str("type", ""))
            .or_default()
            .push(template);
    }
}

// ---------------------------------------------------------------- odd values

const ODD_NUMBERS: &[&str] = &[
    "0",
    "-0",
    "1",
    "-1",
    "9",
    "10",
    "+5",
    " 7",
    "7 ",
    "007",
    "2147483647",
    "2147483648",
    "-2147483648",
    "-2147483649",
    "99999999999999999999",
    "1.5",
    "-0.0",
    "0.5",
    "1e3",
    "1E-3",
    "1e400",
    ".5",
    "5.",
    "0x10",
    "1,5",
    "nan",
    "NaN",
    "inf",
    "-inf",
    "infinity",
    "3.4028235e38",
    "3.5e38",
    "1.17549435e-38",
    "1e-46",
    "0.1",
    "1234.5678",
    "0.30000000000000004",
    "",
    "abc",
    "12abc",
];

const ODD_BOOLS: &[&str] = &[
    "true", "false", "TRUE", "False", "1", "0", "yes", "no", " true", "true ", "", "2", "-1",
];

const ODD_TEXT: &[&str] = &[
    "",
    " ",
    "  spaced  ",
    "a&b",
    "<tag>",
    "\"quoted\" 'single'",
    "Ünï 🎬 — ✓",
    "line one\nline two",
    "tab\there",
    "]]>",
    "]]",
    "%TYPE%",
    "C:\\Shows\\clip.mov",
    "AMB",
    "Studio A",
    "rgba(1, 2, 3, 4)",
    "#FF336699",
    "Transparent",
    "18:59:30",
    "00:00:10:00",
    "\u{FFFD}",
    "\u{1}\u{8}",
    "\u{7F}\u{85}\u{A0}",
    "\u{2028}",
    "\u{FEFF}lead",
    "x\u{FFFE}y",
    "\u{10FFFF}",
    "ā\u{301}",
    // Right to left, bidi controls, emoji sequences, combining marks (item 276).
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} 123",
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{661}\u{662}",
    "abc \u{5d0}\u{5d1}\u{5d2} def",
    "\u{202e}override\u{202c} \u{200f}mark\u{200e}",
    "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}",
    "\u{1f1f3}\u{1f1f1}\u{1f1fa}\u{1f1f8}\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
    "\u{1f44d}\u{1f3fd} \u{2764}\u{fe0f}",
    "e\u{301}\u{302}\u{323} Z\u{36b}\u{36c}",
    "\u{915}\u{94d}\u{937} \u{e01}\u{e49}\u{e33}",
    "very long value ........................................................................................................................",
];

/// Text the generator writes raw instead of escaping, so the reader's own
/// entity and reference handling is tested: `&#13;` survives text mode, a
/// surrogate reference is invalid, `&apos;` is predefined.
const RAW_TEXT: &[&str] = &[
    "a&#13;b",
    "&#x1F3AC;",
    "&#65;&#x42;",
    "&#xD800;",
    "&#0;",
    "&#xFFFFFFFF;",
    "&apos;&quot;",
    "&nbsp;",
    "&amp",
    "&#;",
    "x &lt; y",
];

const CLONE_IDS: &[&str] = &["c1", "c2", "c3", "", " c1", "{0b7f}"];
const BANKS: &[&str] = &["0", "1", "1", "2", "3", "9", "10", "-1", "-3", "99"];
const HARD_OUTS: &[&str] = &[
    "21:00:00",
    "21:00",
    "7:05",
    "00:00:00",
    "23:59:59",
    "24:00:00",
    "25:61:00",
    "garbage",
    "",
    " 21:00:00 ",
    "21:00:00:00",
    "-1:00:00",
];
const UNKNOWN_ELEMENTS: &[&str] = &["unknown", "x-extra", "Label", "TYPE", "items2", "note"];

/// A leaf value of the kind the template value is.
fn odd_value(rng: &mut Rng, template: &str) -> Value {
    if rng.chance(8) {
        return Value::Raw(rng.pick(RAW_TEXT).to_string());
    }
    let pool = if rng.chance(15) {
        ODD_TEXT
    } else if ptree::parse_bool(template).is_some() && template.parse::<f64>().is_err() {
        ODD_BOOLS
    } else if ptree::parse_f64(template).is_some() {
        ODD_NUMBERS
    } else {
        ODD_TEXT
    };
    Value::Text(rng.pick(pool).to_string())
}

// ---------------------------------------------------------------- the document model

/// What a leaf holds: text to escape, or text written as it is.
#[derive(Clone)]
enum Value {
    Text(String),
    Raw(String),
}

/// An element as it will be written.
#[derive(Clone)]
struct Node {
    name: String,
    value: Value,
    children: Vec<Node>,
    attribute: Option<(String, String)>,
}

impl Node {
    fn leaf(name: &str, value: &str) -> Node {
        Node {
            name: name.to_string(),
            value: Value::Text(value.to_string()),
            children: Vec::new(),
            attribute: None,
        }
    }

    fn from_ptree(name: &str, pt: &Ptree) -> Node {
        Node {
            name: name.to_string(),
            value: Value::Text(if pt.children.is_empty() {
                pt.data.clone()
            } else {
                String::new()
            }),
            children: pt
                .children
                .iter()
                .map(|(k, v)| Node::from_ptree(k, v))
                .collect(),
            attribute: None,
        }
    }

    fn text(&self) -> &str {
        match &self.value {
            Value::Text(t) | Value::Raw(t) => t,
        }
    }

    fn set(&mut self, name: &str, value: &str) {
        match self.children.iter_mut().find(|c| c.name == name) {
            Some(child) => child.value = Value::Text(value.to_string()),
            None => self.children.push(Node::leaf(name, value)),
        }
    }
}

struct Generator<'a> {
    rng: Rng,
    templates: &'a BTreeMap<String, Vec<Ptree>>,
    leaf_types: Vec<&'a str>,
}

impl<'a> Generator<'a> {
    fn new(seed: u64, templates: &'a BTreeMap<String, Vec<Ptree>>) -> Self {
        Generator {
            rng: Rng(seed),
            templates,
            leaf_types: templates
                .keys()
                .map(String::as_str)
                .filter(|t| *t != "GROUP")
                .collect(),
        }
    }

    /// An item from a template of `item_type`, changed at random.
    fn item(&mut self, item_type: &str) -> Node {
        let variants = &self.templates[item_type];
        let template = variants[self.rng.below(variants.len())].clone();
        let mut node = Node::from_ptree("item", &template);
        let rate = *self.rng.pick(&[0usize, 3, 10, 30, 60]);
        self.mutate(&mut node, rate, 0);

        if self.rng.chance(30) {
            let id = self.rng.pick(CLONE_IDS).to_string();
            node.set("clonegroupid", &id);
        }
        if self.rng.chance(35) {
            let bank = self.rng.pick(BANKS).to_string();
            node.set("triggerbank", &bank);
        }
        // The type always stays readable: the original crashes on an unknown
        // type (oracle/commands notes it), so there is nothing to compare.
        if let Some(t) = node.children.iter_mut().find(|c| c.name == "type") {
            t.value = Value::Text(item_type.to_string());
            t.attribute = None;
        }
        node
    }

    /// Changes, drops, repeats and adds elements under `node`.
    fn mutate(&mut self, node: &mut Node, rate: usize, depth: usize) {
        let mut i = 0;
        while i < node.children.len() {
            if node.children[i].name == "type" && depth == 0 {
                i += 1;
                continue;
            }
            if self.rng.chance(rate / 3) {
                node.children.remove(i);
                continue;
            }
            if node.children[i].children.is_empty() {
                if self.rng.chance(rate) {
                    let template = node.children[i].text().to_string();
                    node.children[i].value = odd_value(&mut self.rng, &template);
                }
            } else {
                let mut child = std::mem::replace(&mut node.children[i], Node::leaf("", ""));
                self.mutate(&mut child, rate, depth + 1);
                node.children[i] = child;
            }
            if self.rng.chance(rate / 5) {
                // Boost reads the first of two elements with the same name.
                let mut again = node.children[i].clone();
                if again.children.is_empty() {
                    let template = again.text().to_string();
                    again.value = odd_value(&mut self.rng, &template);
                }
                node.children.insert(i + 1, again);
                i += 1;
            }
            if self.rng.chance(rate / 5) {
                node.children[i].attribute = Some(("lang".into(), "nl & <x>".into()));
            }
            i += 1;
        }
        if self.rng.chance(rate / 2) {
            let name = self.rng.pick(UNKNOWN_ELEMENTS).to_string();
            let at = self.rng.below(node.children.len() + 1);
            let value = self.rng.pick(ODD_TEXT).to_string();
            node.children.insert(at, Node::leaf(&name, &value));
        }
        if depth == 0 && self.rng.chance(rate / 3) && node.children.len() > 2 {
            // Element order does not matter to a reader that looks names up.
            let a = self.rng.below(node.children.len());
            let b = self.rng.below(node.children.len());
            node.children.swap(a, b);
        }
    }

    /// A group of `depth` (0 = top level) with random rows, sometimes deeper
    /// than the original reads.
    fn group(&mut self, depth: usize) -> Node {
        let mut group = self.item("GROUP");
        group.children.retain(|c| c.name != "items");
        if self.rng.chance(5) {
            // No <items>: get_child throws, the file is unreadable (top level)
            // or the group is read empty (inner groups check for it).
            return group;
        }
        let mut items = Node::leaf("items", "");
        let count = self.rng.below(if depth == 0 { 7 } else { 4 });
        for _ in 0..count {
            items.children.push(self.row(depth + 1));
        }
        if self.rng.chance(5) {
            items.children.push(Node::leaf("notanitem", "skipped"));
        }
        let at = self.rng.below(group.children.len() + 1);
        group.children.insert(at, items);
        group
    }

    fn row(&mut self, depth: usize) -> Node {
        let group_odds = match depth {
            0 => 25,
            1 => 20,
            2 => 10,
            _ => 0,
        };
        if self.rng.chance(group_odds) {
            self.group(depth)
        } else {
            let item_type = *self.rng.pick(&self.leaf_types);
            self.item(item_type)
        }
    }

    /// A whole rundown document as File > Open would find it on disk.
    fn document(&mut self) -> Vec<u8> {
        let mut root = Node::leaf("items", "");
        if self.rng.chance(80) {
            let value = if self.rng.chance(70) {
                self.rng.pick(&["true", "false"]).to_string()
            } else {
                self.rng.pick(ODD_BOOLS).to_string()
            };
            root.children
                .push(Node::leaf("allowremotetriggering", &value));
        }
        if self.rng.chance(30) {
            let value = self.rng.pick(HARD_OUTS).to_string();
            root.children.push(Node::leaf("hardout", &value));
        }
        let count = *self.rng.pick(&[0usize, 1, 2, 3, 5, 8, 12]);
        for _ in 0..count {
            root.children.push(self.row(0));
        }
        if self.rng.chance(5) {
            root.children.push(Node::leaf("notanitem", "x"));
        }
        if self.rng.chance(5) && root.children.len() > 1 {
            let a = self.rng.below(root.children.len());
            let b = self.rng.below(root.children.len());
            root.children.swap(a, b);
        }

        let style = Style {
            indent: self.rng.pick(&["", "  ", "    ", "\t"]).to_string(),
            newline: self.rng.pick(&["\n", "\n", "\r\n", ""]).to_string(),
            cdata: self.rng.chance(15),
            comments: self.rng.chance(15),
            numeric_refs: self.rng.chance(15),
            quote_entities: self.rng.chance(50),
        };
        let mut out = String::new();
        if self.rng.chance(85) {
            out.push_str(self.rng.pick::<&str>(&[
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
                "<?xml version=\"1.0\"?>",
                "<?xml version='1.0' encoding='utf-8' standalone='yes'?>",
            ]));
            out.push_str(&style.newline);
        }
        if style.comments {
            out.push_str("<!-- written by differential_xml -->");
            out.push_str(&style.newline);
        }
        self.write(&root, 0, &style, &mut out);

        let mut bytes = Vec::new();
        if self.rng.chance(10) {
            bytes.extend_from_slice("\u{FEFF}".as_bytes());
        }
        bytes.extend_from_slice(out.as_bytes());
        if self.rng.chance(3) {
            // A file cut short (a crash while saving).
            let at = self.rng.below(bytes.len().max(1));
            bytes.truncate(at);
        }
        if self.rng.chance(3) {
            // A byte that is not UTF-8 somewhere: one U+FFFD when read.
            let at = self.rng.below(bytes.len().max(1));
            let byte = *self.rng.pick(&[0xFFu8, 0xC3, 0x80, 0xF0]);
            bytes.insert(at.min(bytes.len()), byte);
        }
        bytes
    }

    fn write(&mut self, node: &Node, depth: usize, style: &Style, out: &mut String) {
        let pad = style.indent.repeat(depth);
        out.push_str(&pad);
        out.push('<');
        out.push_str(&node.name);
        if let Some((name, value)) = &node.attribute {
            out.push_str(&format!(" {name}=\"{}\"", escape(value, true, false)));
        }
        if node.children.is_empty() {
            let text = node.text();
            if text.is_empty() && self.rng.chance(20) {
                out.push_str("/>");
            } else {
                out.push('>');
                match &node.value {
                    Value::Raw(raw) => out.push_str(raw),
                    Value::Text(text)
                        if style.cdata && !text.contains("]]>") && self.rng.chance(40) =>
                    {
                        out.push_str("<![CDATA[");
                        out.push_str(text);
                        out.push_str("]]>");
                    }
                    Value::Text(text) => {
                        out.push_str(&escape(text, style.quote_entities, style.numeric_refs))
                    }
                }
                out.push_str("</");
                out.push_str(&node.name);
                out.push('>');
            }
            out.push_str(&style.newline);
            return;
        }
        out.push('>');
        out.push_str(&style.newline);
        for child in &node.children {
            if style.comments && self.rng.chance(3) {
                out.push_str(&pad);
                out.push_str("<!-- a comment -- not -->");
                out.push_str(&style.newline);
            }
            self.write(child, depth + 1, style, out);
        }
        out.push_str(&pad);
        out.push_str("</");
        out.push_str(&node.name);
        out.push('>');
        out.push_str(&style.newline);
    }
}

struct Style {
    indent: String,
    newline: String,
    cdata: bool,
    comments: bool,
    numeric_refs: bool,
    quote_entities: bool,
}

fn escape(text: &str, quotes: bool, numeric: bool) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' if numeric => out.push_str("&#38;"),
            '&' => out.push_str("&amp;"),
            '<' if numeric => out.push_str("&#x3C;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if quotes => out.push_str("&quot;"),
            '\'' if quotes => out.push_str("&apos;"),
            '\r' => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------- the Rust client

/// What the oracle writes for an opened file: the save, after an error line
/// when the file was reported unreadable.
fn with_error(error: Option<&str>, saved: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Some(error) = error {
        bytes.extend_from_slice(format!("<!-- error: {error} -->\n").as_bytes());
    }
    bytes.extend_from_slice(saved);
    bytes
}

fn file_layer(bytes: &[u8]) -> (OpenedRundown, Vec<u8>) {
    let opened = rundown_file::open_rundown(bytes);
    let saved = with_error(opened.read.error.as_deref(), &opened.save());
    (opened, saved)
}

/// The rundown the window holds: File > Open into an empty tab, then File >
/// Save, as the shell does it.
fn window_layer(bytes: &[u8]) -> Vec<u8> {
    let text = rundown_file::read_text(bytes);
    let mut rundown = CommandRundown::new(TriggerBanks::default());
    let result = rundown.open_xml(&text);
    let allow_remote = file::read(&text).allow_remote_triggering.unwrap_or(false);
    let hard_out = rundown_timing::hard_out_in(&text);
    with_error(
        result.as_ref().err().map(String::as_str),
        &rundown.save_xml(allow_remote, &hard_out),
    )
}

fn without_error(saved: &[u8]) -> &[u8] {
    if saved.starts_with(b"<!-- error: ") {
        let end = saved.iter().position(|&b| b == b'\n').unwrap();
        &saved[end + 1..]
    } else {
        saved
    }
}

// ---------------------------------------------------------------- one case

/// One generated rundown and what each side made of it.
struct Case {
    name: String,
    input: Vec<u8>,
    rust: Vec<u8>,
}

fn cases(seed: u64, count: usize) -> Vec<Case> {
    let templates = templates();
    (0..count)
        .map(|n| {
            let case_seed = seed ^ (n as u64).wrapping_mul(0xA24B_AED4_963E_E407);
            let input = Generator::new(case_seed, &templates).document();
            let (_, rust) = file_layer(&input);
            Case {
                name: format!("case-{n:05}"),
                input,
                rust,
            }
        })
        .collect()
}

/// The checks that need only the original's two outputs for a case.
fn check(case: &Case, cpp_of_input: &[u8], cpp_of_rust: &[u8]) -> Vec<String> {
    let mut problems = Vec::new();
    if cpp_of_input != case.rust.as_slice() {
        problems.push(format!(
            "the Rust client saves other bytes than the original: {}",
            first_difference(cpp_of_input, &case.rust)
        ));
    }
    // Each side opens what the other saved and saves it again. The two
    // re-saves are compared with each other, not with the save: in the
    // original a save does not always open to itself (a half-read row of an
    // unreadable file; a carriage return, which text mode drops; a value
    // made only of characters QXmlStreamWriter leaves out, written as an
    // empty element and then not written at all), and the port keeps that.
    let rust_saved = without_error(&case.rust);
    let cpp_saved = without_error(cpp_of_input);
    let (rust_reads_rust, rust_resaves_rust) = file_layer(rust_saved);
    let (rust_reads_cpp, rust_resaves_cpp) = file_layer(cpp_saved);
    if cpp_of_rust != rust_resaves_rust.as_slice() {
        problems.push(format!(
            "the original reads the Rust save to other rows than the Rust client does: {}",
            first_difference(cpp_of_rust, &rust_resaves_rust)
        ));
    }
    if rust_reads_cpp != rust_reads_rust || rust_resaves_cpp != rust_resaves_rust {
        problems.push(format!(
            "the Rust client reads the original's save to other rows than its own: {}",
            first_difference(&rust_resaves_rust, &rust_resaves_cpp)
        ));
    }
    problems.extend(check_window(case));
    problems
}

/// Check 4, which needs no C++.
fn check_window(case: &Case) -> Vec<String> {
    let window = window_layer(&case.input);
    if window != case.rust {
        vec![format!(
            "the window's rundown saves other bytes than the file layer: {}",
            first_difference(&case.rust, &window)
        )]
    } else {
        Vec::new()
    }
}

fn first_difference(expected: &[u8], actual: &[u8]) -> String {
    let expected = String::from_utf8_lossy(expected);
    let actual = String::from_utf8_lossy(actual);
    for (n, (e, a)) in expected.split('\n').zip(actual.split('\n')).enumerate() {
        if e != a {
            return format!("line {}:\n    expected: {e:?}\n    actual:   {a:?}", n + 1);
        }
    }
    format!(
        "lengths differ: {} lines, {} lines",
        expected.split('\n').count(),
        actual.split('\n').count()
    )
}

fn failure_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/rundown-diff-failures")
}

/// Leaves a failing case where it can be looked at and replayed.
fn keep_failure(seed: u64, case: &Case, outputs: &[(&str, &[u8])]) {
    let dir = failure_dir().join(format!("{seed}-{}", case.name));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("in.xml"), &case.input).unwrap();
    std::fs::write(dir.join("rust.xml"), &case.rust).unwrap();
    for (name, bytes) in outputs {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
}

fn report(seed: u64, failures: &[(String, Vec<String>)], count: usize) {
    if failures.is_empty() {
        return;
    }
    let mut text = format!(
        "{} of {count} random rundowns (seed {seed}) differ; inputs kept in {}\n",
        failures.len(),
        failure_dir().display()
    );
    for (name, problems) in failures.iter().take(10) {
        for problem in problems {
            text.push_str(&format!("  {name}: {problem}\n"));
        }
    }
    panic!("{text}");
}

// ---------------------------------------------------------------- golden file

/// `=== <name> <length>\n<bytes>\n` per output; the original's save of the
/// Rust save is left out (`=== <name> same`) when it equals its save of the
/// input, which it almost always does.
fn write_golden(path: &Path, outputs: &[(String, Vec<u8>, Vec<u8>)]) {
    let mut raw = Vec::new();
    for (name, of_input, of_rust) in outputs {
        raw.extend_from_slice(format!("=== {name}.in {}\n", of_input.len()).as_bytes());
        raw.extend_from_slice(of_input);
        raw.push(b'\n');
        if without_error(of_input) == of_rust.as_slice() {
            raw.extend_from_slice(format!("=== {name}.rust same\n").as_bytes());
        } else {
            raw.extend_from_slice(format!("=== {name}.rust {}\n", of_rust.len()).as_bytes());
            raw.extend_from_slice(of_rust);
            raw.push(b'\n');
        }
    }
    let file = std::fs::File::create(path).unwrap();
    let mut gz = flate2::write::GzEncoder::new(file, flate2::Compression::best());
    gz.write_all(&raw).unwrap();
    gz.finish().unwrap();
}

fn read_golden(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).expect("golden file"))
        .read_to_end(&mut raw)
        .unwrap();
    let mut map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut at = 0;
    while at < raw.len() {
        let end = at + raw[at..].iter().position(|&b| b == b'\n').unwrap();
        let header = std::str::from_utf8(&raw[at + 4..end]).unwrap();
        let (name, size) = header.rsplit_once(' ').unwrap();
        at = end + 1;
        if size == "same" {
            let input = map[&name.replace(".rust", ".in")].clone();
            map.insert(name.to_string(), without_error(&input).to_vec());
            continue;
        }
        let size: usize = size.parse().unwrap();
        map.insert(name.to_string(), raw[at..at + size].to_vec());
        at += size + 1;
    }
    map
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/differential_xml.docs.gz")
}

// ---------------------------------------------------------------- tests

/// The fixed-seed rundowns against what the original saved for them
/// (`oracle/rundown_diff/build.sh` writes the golden file).
#[test]
fn random_rundowns_save_and_reread_as_in_the_original() {
    let golden = read_golden(&golden_path());
    let cases = cases(GOLDEN_SEED, GOLDEN_CASES);
    let mut failures = Vec::new();
    for case in &cases {
        let of_input = &golden[&format!("{}.in", case.name)];
        let of_rust = &golden[&format!("{}.rust", case.name)];
        let problems = check(case, of_input, of_rust);
        if !problems.is_empty() {
            keep_failure(
                GOLDEN_SEED,
                case,
                &[("in.cpp.xml", of_input), ("rust.cpp.xml", of_rust)],
            );
            failures.push((case.name.clone(), problems));
        }
    }
    report(GOLDEN_SEED, &failures, cases.len());
}

/// The generator reaches what it is meant to: every item type, groups at
/// every depth the original reads, duplicate banks, shared clone groups,
/// unreadable files, a hard out.
#[test]
fn the_random_rundowns_cover_the_format() {
    let cases = cases(GOLDEN_SEED, GOLDEN_CASES);
    let mut types = std::collections::BTreeSet::new();
    let (mut errors, mut hard_outs, mut deep_groups, mut cleared_banks, mut clones) =
        (0, 0, 0, 0, 0);
    for case in &cases {
        let text = rundown_file::read_text(&case.input);
        let input_rows = file::read(&text);
        let opened = rundown_file::open_rundown(&case.input);
        if opened.read.error.is_some() {
            errors += 1;
        }
        if !opened.hard_out.is_empty() {
            hard_outs += 1;
        }
        let mut stack: Vec<(usize, &caspar_rundown::ItemData<_>)> =
            input_rows.items.iter().map(|i| (0, i)).collect();
        let mut seen_clone = std::collections::BTreeMap::new();
        while let Some((depth, row)) = stack.pop() {
            types.insert(row.item.type_name.clone());
            if depth == 2 && row.item.is_group() {
                deep_groups += 1;
            }
            let id = row.item.command.clone_group_id().to_string();
            if !id.is_empty() {
                *seen_clone.entry(id).or_insert(0) += 1;
            }
            stack.extend(row.children.iter().map(|c| (depth + 1, c)));
        }
        clones += seen_clone.values().filter(|&&n| n > 1).count();
        let banks_in = case_banks(&file::read(&text).items);
        let banks_out = case_banks(
            &opened
                .read
                .items
                .iter()
                .cloned()
                .map(caspar_rundown::ItemData::from)
                .collect::<Vec<_>>(),
        );
        if banks_in != banks_out {
            cleared_banks += 1;
        }
    }
    assert_eq!(types.len(), 46, "item types reached: {types:?}");
    assert!(errors >= 10, "unreadable files: {errors}");
    assert!(hard_outs >= 20, "hard outs: {hard_outs}");
    assert!(
        deep_groups >= 5,
        "groups inside inner groups: {deep_groups}"
    );
    assert!(
        cleared_banks >= 20,
        "rundowns with a duplicate bank: {cleared_banks}"
    );
    assert!(clones >= 20, "shared clone groups: {clones}");
}

fn case_banks(rows: &[caspar_rundown::ItemData<caspar_commands::Command>]) -> Vec<i32> {
    let mut banks = Vec::new();
    for row in rows {
        banks.push(caspar_commands::Command::base(&row.item.command).trigger_bank());
        banks.extend(case_banks(&row.children));
    }
    banks
}

/// What the first runs found, pinned on their own so a change that undoes a
/// fix fails here by name. The expected bytes are what the original wrote.
#[test]
fn differences_found_against_the_original_stay_fixed() {
    let saved = |xml: &str| String::from_utf8(file_layer(xml.as_bytes()).1).unwrap();

    // QString::fromStdWString drops one leading U+FEFF of a value.
    let doc = "<items><item><type>STILL</type><label>\u{FEFF}L</label>\
               <name>x\u{FEFF}N</name><note>\u{FEFF}\u{FEFF}n</note></item></items>";
    let out = saved(doc);
    assert!(out.contains("<label>L</label>"), "{out}");
    assert!(out.contains("<name>x\u{FEFF}N</name>"), "{out}");
    assert!(out.contains("<note>\u{FEFF}n</note>"), "{out}");

    // A grid out of int range converts as x86-64 does: INT_MIN.
    for grid in ["2147483648", "-2147483649", "1e10"] {
        let doc = format!("<items><item><type>GRID</type><grid>{grid}</grid></item></items>");
        let out = saved(&doc);
        assert!(out.contains("<grid>-2147483648</grid>"), "{grid}: {out}");
    }

    // A file that fails part-way keeps duplicate banks in the window too:
    // pasteXml returns from its catch before settling them.
    let doc = "<items><item><type>STILL</type><triggerbank>3</triggerbank></item>\
               <item><type>STILL</type><triggerbank>3</triggerbank></item>\
               <item><type>FOCUSGATEWAY</type><conditionhour>x</conditionhour></item></items>";
    let case = Case {
        name: "failed-open".into(),
        input: doc.as_bytes().to_vec(),
        rust: file_layer(doc.as_bytes()).1,
    };
    assert!(case.rust.starts_with(b"<!-- error: "));
    assert_eq!(
        String::from_utf8_lossy(&case.rust)
            .matches("<triggerbank>3</triggerbank>")
            .count(),
        2
    );
    assert!(check_window(&case).is_empty(), "{:?}", check_window(&case));
}

/// Fresh random rundowns through the original itself. Needs the oracle built
/// by `oracle/rundown_diff/build.sh` (`RUNDOWN_DIFF_ORACLE`); with
/// `RUNDOWN_DIFF_BLESS=1` it writes the golden file from the fixed seed.
#[test]
#[ignore = "needs the C++ oracle: oracle/rundown_diff/build.sh"]
fn live_against_the_original() {
    let oracle = std::env::var("RUNDOWN_DIFF_ORACLE").expect("RUNDOWN_DIFF_ORACLE");
    let bless = std::env::var("RUNDOWN_DIFF_BLESS").is_ok();
    let (seed, count) = if bless {
        (GOLDEN_SEED, GOLDEN_CASES)
    } else {
        (
            std::env::var("RUNDOWN_DIFF_SEED")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(GOLDEN_SEED),
            std::env::var("RUNDOWN_DIFF_CASES")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(1000),
        )
    };
    let cases = cases(seed, count);

    let dir = tempfile_dir();
    for case in &cases {
        std::fs::write(dir.join(format!("{}.in.xml", case.name)), &case.input).unwrap();
        std::fs::write(
            dir.join(format!("{}.rust.xml", case.name)),
            without_error(&case.rust),
        )
        .unwrap();
    }
    let status = std::process::Command::new(&oracle)
        .arg(&dir)
        .env("QT_QPA_PLATFORM", "offscreen")
        .status()
        .expect("run the oracle");
    assert!(status.success(), "the oracle failed: {status}");

    let mut failures = Vec::new();
    let mut outputs = Vec::new();
    for case in &cases {
        let of_input = std::fs::read(dir.join(format!("{}.in.cpp.xml", case.name))).unwrap();
        let of_rust = std::fs::read(dir.join(format!("{}.rust.cpp.xml", case.name))).unwrap();
        let problems = check(case, &of_input, &of_rust);
        if !problems.is_empty() {
            keep_failure(
                seed,
                case,
                &[("in.cpp.xml", &of_input), ("rust.cpp.xml", &of_rust)],
            );
            failures.push((case.name.clone(), problems));
        }
        outputs.push((case.name.clone(), of_input, of_rust));
    }
    std::fs::remove_dir_all(&dir).ok();
    if bless {
        write_golden(&golden_path(), &outputs);
        println!("wrote {}", golden_path().display());
    }
    println!("{} random rundowns from seed {seed}", cases.len());
    report(seed, &failures, cases.len());
}

fn tempfile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rundown-diff-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
