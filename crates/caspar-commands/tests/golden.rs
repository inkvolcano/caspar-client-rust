//! The port against the compiled original: every `tests/golden/*.cases` file
//! is run the way `oracle/commands/commands_oracle.cpp` runs it, and the output
//! must equal the `.golden` file it wrote, byte for byte.

use caspar_commands::ptree::{self, Ptree};
use caspar_commands::rundown_xml::{self, ItemData};
use caspar_commands::xml_writer::XmlWriter;
use caspar_commands::{KeyValueModel, SolidColorCommand, TemplateCommand};
use caspar_common::rundown_timing::hard_out_in;
use std::fmt::Write as _;
use std::path::PathBuf;

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn read(name: &str) -> String {
    std::fs::read_to_string(golden_dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The oracle's `lines`: split on `\n`, a final empty line dropped.
fn lines(text: &str) -> Vec<String> {
    let mut result: Vec<String> = text.split('\n').map(str::to_string).collect();
    if result.last().is_some_and(|l| l.is_empty()) {
        result.pop();
    }
    result
}

/// The oracle's `unescape`: `\r \n \t \\` and `\xNN` for a raw byte.
fn unescape(text: &str) -> String {
    let utf8 = text.as_bytes();
    let mut bytes = Vec::new();
    let mut i = 0;
    while i < utf8.len() {
        if utf8[i] == b'\\' && i + 1 < utf8.len() {
            let next = utf8[i + 1];
            let simple = match next {
                b'r' => Some(b'\r'),
                b'n' => Some(b'\n'),
                b't' => Some(b'\t'),
                b'\\' => Some(b'\\'),
                _ => None,
            };
            if let Some(b) = simple {
                bytes.push(b);
                i += 2;
                continue;
            }
            if next == b'x' && i + 3 < utf8.len() {
                let hex = std::str::from_utf8(&utf8[i + 2..i + 4]).unwrap_or("");
                bytes.push(u8::from_str_radix(hex, 16).unwrap_or(0));
                i += 4;
                continue;
            }
        }
        bytes.push(utf8[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The oracle's `show`.
fn show(text: &str) -> String {
    let mut shown = String::from("[");
    for c in text.chars() {
        match c {
            '\\' => shown.push_str("\\\\"),
            '\r' => shown.push_str("\\r"),
            '\n' => shown.push_str("\\n"),
            '\t' => shown.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(shown, "\\x{:02x}", c as u32);
            }
            c => shown.push(c),
        }
    }
    shown.push(']');
    shown
}

/// The oracle's `documents`: `=== name` starts one; `=== name escaped` has
/// its escapes undone.
fn documents(text: &str) -> Vec<(String, String)> {
    let mut docs: Vec<(String, String, bool, bool)> = Vec::new();
    for line in lines(text) {
        if let Some(name) = line.strip_prefix("=== ") {
            let (name, escaped) = match name.strip_suffix(" escaped") {
                Some(n) => (n, true),
                None => (name, false),
            };
            docs.push((name.to_string(), String::new(), false, escaped));
            continue;
        }
        let Some(doc) = docs.last_mut() else { continue };
        if doc.2 {
            doc.1.push('\n');
        }
        doc.1.push_str(&line);
        doc.2 = true;
    }
    docs.into_iter()
        .map(|(name, text, _, escaped)| {
            let text = if escaped { unescape(&text) } else { text };
            (name, text)
        })
        .collect()
}

fn compare(name: &str, actual: &str) {
    let expected = read(name);
    if actual == expected {
        return;
    }
    let (a, e): (Vec<&str>, Vec<&str>) =
        (actual.split('\n').collect(), expected.split('\n').collect());
    for i in 0..a.len().max(e.len()) {
        let (al, el) = (a.get(i).copied(), e.get(i).copied());
        if al != el {
            panic!(
                "{name} differs at line {}:\n  port:     {:?}\n  original: {:?}",
                i + 1,
                al.map(|l| l.chars().take(400).collect::<String>()),
                el.map(|l| l.chars().take(400).collect::<String>())
            );
        }
    }
    panic!("{name} differs");
}

fn dump(out: &mut String, pt: &Ptree, depth: usize) {
    for (key, child) in &pt.children {
        let _ = writeln!(
            out,
            "{}{} = {}",
            " ".repeat(depth * 2),
            show(key),
            show(&child.data)
        );
        dump(out, child, depth + 1);
    }
}

#[test]
fn ptree_reads_as_boost_does() {
    let mut out = String::new();
    for (name, text) in documents(&read("ptree.cases")) {
        let _ = writeln!(out, "=== {name}");
        match ptree::read_xml(&text) {
            Err(e) => {
                let _ = writeln!(out, "error {}", show(&e.to_string()));
            }
            Ok(pt) => {
                let _ = writeln!(out, "root = {}", show(&pt.data));
                dump(&mut out, &pt, 1);
                if let Some(r) = pt.child("r") {
                    let _ = writeln!(out, "first k = {}", show(&r.get_str("k", "(none)")));
                    let _ = writeln!(out, "count k = {}", r.count("k"));
                }
            }
        }
    }
    compare("ptree.golden", &out);
}

// Boost write_xml, and pasteItemsAsLinkedClones rewriting the clipboard with it.
#[test]
fn ptree_writes_and_relinks_as_boost_does() {
    let mut out = String::new();
    let mut cases = documents(&read("ptree.cases"));
    cases.extend(documents(&read("ptree_write.cases")));
    for (name, text) in cases {
        let (write, relinked) = match ptree::read_xml(&text) {
            Err(_) => ("ERROR".to_string(), "ERROR".to_string()),
            Ok(pt) => (
                ptree::write_xml(&pt),
                caspar_commands::rundown_xml::relink_clipboard(&text, |n| Some(format!("id-{n}")))
                    .unwrap_or_else(|e| format!("ERROR {e}")),
            ),
        };
        let bare = |text: &str| {
            let shown = show(text);
            shown[1..shown.len() - 1].to_string()
        };
        let _ = writeln!(out, "{name}\twrite\t{}", bare(&write));
        let _ = writeln!(out, "{name}\trelink\t{}", bare(&relinked));
    }
    compare("ptree_write.golden", &out);
}

/// C's `%.<precision>g`.
fn c_g(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan"
        } else {
            "nan"
        }
        .to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    let p = precision.max(1);
    let e_form = format!("{:.*e}", p - 1, value);
    let (mantissa, exp) = e_form.split_once('e').unwrap();
    let x: i32 = exp.parse().unwrap();
    let strip = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if (p as i32) > x && x >= -4 {
        strip(&format!("{:.*}", (p as i32 - 1 - x) as usize, value))
    } else {
        let sign = if x < 0 { '-' } else { '+' };
        format!("{}e{}{:02}", strip(mantissa), sign, x.abs())
    }
}

#[test]
fn typed_reads_as_boost_does() {
    let mut out = String::new();
    for line in lines(&read("get.cases")) {
        if line.starts_with('#') {
            continue;
        }
        let value = unescape(&line);
        let mut pt = Ptree::new();
        pt.put("v", &value);
        let both = |with: String, without: Option<String>| {
            format!("{with}/{}", without.unwrap_or_else(|| "throws".into()))
        };
        let int = both(
            pt.get_i32("v", -7).to_string(),
            pt.try_i32("v").ok().map(|v| v.to_string()),
        );
        let b = |v: bool| if v { "true" } else { "false" }.to_string();
        let boolean = both(b(pt.get_bool("v", true)), pt.try_bool("v").ok().map(b));
        let float = both(
            c_g(pt.get_f32("v", -7.5) as f64, 9),
            ptree::parse_f32(&value).map(|v| c_g(v as f64, 9)),
        );
        let double = both(
            c_g(pt.get_f64("v", -7.5), 17),
            ptree::parse_f64(&value).map(|v| c_g(v, 17)),
        );
        let _ = writeln!(
            out,
            "{} int={int} bool={boolean} float={float} double={double}",
            show(&value)
        );
    }
    compare("get.golden", &out);
}

#[test]
fn writes_as_qxmlstreamwriter_does() {
    let mut out = String::new();
    for line in lines(&read("write.cases")) {
        if line.starts_with('#') {
            continue;
        }
        let value = unescape(&line);
        let mut w = XmlWriter::to_string_target();
        w.write_start_document();
        w.write_start_element("command");
        w.write_text_element("t", &value);
        w.write_end_element();
        w.write_end_document();
        let text = w.into_string();

        let mut w = XmlWriter::to_bytes_target().with_auto_formatting(4);
        w.write_start_document();
        w.write_start_element("items");
        w.write_start_element("item");
        w.write_text_element("t", &value);
        w.write_start_element("empty");
        w.write_end_element();
        w.write_end_element();
        w.write_end_element();
        w.write_end_document();
        let bytes = w.into_string();

        let _ = writeln!(
            out,
            "{}\n  {}\n  {}",
            show(&value),
            show(&text),
            show(&bytes)
        );
    }
    compare("write.golden", &out);
}

#[test]
fn rundowns_round_trip_as_the_original_saves_them() {
    let mut out = String::new();
    for (name, text) in documents(&read("rundown.cases")) {
        let _ = writeln!(out, "=== {name}");
        let read = rundown_xml::read_items(&text);
        if let Some(error) = &read.error {
            let _ = writeln!(out, "error {}", show(error));
        }
        let items: Vec<ItemData> = read.items;
        let saved = rundown_xml::serialise_rundown(
            &items,
            read.allow_remote_triggering.unwrap_or(false),
            &hard_out_in(&text),
        );
        let snapshot = rundown_xml::serialize_tree(&items);
        let _ = writeln!(
            out,
            "--- saved\n{}\n--- snapshot\n{}",
            String::from_utf8(saved).unwrap(),
            snapshot
        );
    }
    compare("rundown.golden", &out);
}

#[test]
fn template_data_as_the_original_sends_it() {
    let mut out = String::new();
    for line in lines(&read("template.cases")) {
        if line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').collect();
        let flags = parts[0];
        let mut command = TemplateCommand::new();
        command.set_use_stored_data(flags.contains('s'));
        command.set_send_as_json(flags.contains('j'));
        command.set_use_uppercase_data(flags.contains('u'));
        for n in ['0', '1', '2'] {
            if flags.contains(n) {
                command.set_newline_behavior(n as i32 - '0' as i32);
            }
        }
        let models = parts[1..]
            .iter()
            .map(|part| {
                let pair = unescape(part);
                match pair.find('=') {
                    Some(eq) => KeyValueModel::new(&pair[..eq], &pair[eq + 1..]),
                    // left(-1) and mid(0) are the whole text.
                    None => KeyValueModel::new(&pair, &pair),
                }
            })
            .collect();
        command.set_template_data_models(models);
        let _ = writeln!(out, "{line}\n  {}", show(&command.template_data()));
    }
    compare("template.golden", &out);
}

#[test]
fn premultiplied_colours_as_the_original_sends_them() {
    let mut out = String::new();
    for line in lines(&read("color.cases")) {
        let mut command = SolidColorCommand::new();
        command.set_color(&unescape(&line));
        let _ = writeln!(
            out,
            "{} {}",
            show(&unescape(&line)),
            show(&command.premultiplied_color())
        );
    }
    compare("color.golden", &out);
}
