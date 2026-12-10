//! A file Qt 6.4's QSettings wrote (oracle/settings/mutants_oracle.cpp) with
//! values the random differential rarely reaches: uint/QPoint/invalid inside
//! a QDataStream @Variant, \x escapes followed by a digit, DEL, quotes,
//! backslashes, tabs, and a tab in a key. caspar-settings must write the same
//! bytes and read them back as the same values. Added by mutation testing
//! (item 365). Regenerate: see oracle/settings/mutants_oracle.cpp.

use std::collections::BTreeMap;

use caspar_settings::ini::{parse, write, Key, SettingsMap};
use caspar_settings::Value;

fn expected() -> SettingsMap {
    let mut map = SettingsMap::new();
    let mut put = |k: &str, v: Value| {
        map.insert(Key(k.to_string()), v);
    };
    put(
        "bytes",
        Value::ByteArray(vec![0x01, 0x7f, 0x80, 0xff, b'a']),
    );
    put("emoji", Value::String("\u{1f600}\u{e9}".to_string()));
    put(
        "esc",
        Value::String("a\u{1f}1\u{7f}2 \"q\" \\ \t;=".to_string()),
    );
    put(
        "l2",
        Value::List(vec![Value::List(vec![
            Value::UInt(5),
            Value::Point { x: 1, y: 2 },
        ])]),
    );
    let mut m = BTreeMap::new();
    m.insert("u".to_string(), Value::UInt(4_000_000_000));
    m.insert("p".to_string(), Value::Point { x: -3, y: 7 });
    m.insert("n".to_string(), Value::Invalid);
    put("map", Value::Map(m));
    map
}

#[test]
fn reads_what_qt_wrote() {
    let qt = include_bytes!("golden/mutants/qt_written.ini");
    let parsed = parse(qt);
    assert!(!parsed.file_format_error && !parsed.section_format_error);
    let want = expected();
    for key in ["bytes", "emoji", "esc", "l2", "map"] {
        let k = Key(key.to_string());
        assert_eq!(parsed.map.get(&k), want.get(&k), "{key}");
    }
    // a top-level list is text items, each read as QSettings reads it
    let list = parsed.map.get(&Key("list".to_string())).unwrap();
    assert_eq!(
        list,
        &Value::List(vec![
            Value::String("4000000000".to_string()),
            Value::Point { x: -3, y: 7 },
            Value::Invalid,
            Value::String("x".to_string()),
        ])
    );
    assert!(parsed.map.contains_key(&Key("keys/tab\tkey".to_string())));
}

#[test]
fn writes_what_qt_wrote() {
    let qt = include_bytes!("golden/mutants/qt_written.ini");
    let mut map = parse(qt).map;
    // the same values again, set by hand where they can be
    for (k, v) in expected() {
        map.insert(k, v);
    }
    assert_eq!(
        String::from_utf8_lossy(&write(&map, "\n")),
        String::from_utf8_lossy(qt)
    );
}

/// A hand-written file (leading tabs and spaces, line continuations after
/// CR LF and LF CR, inside quotes too, a comment) read by Qt and written
/// again: caspar-settings must read the same keys and values.
#[test]
fn reads_a_hand_written_file_like_qt() {
    let parsed = parse(include_bytes!("golden/mutants/raw.ini"));
    assert_eq!(
        String::from_utf8_lossy(&write(&parsed.map, "\n")),
        String::from_utf8_lossy(include_bytes!("golden/mutants/raw_read_by_qt.ini"))
    );
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `QVariant` toBool/toInt/toString/toByteArray/toStringList against Qt
/// (oracle/settings/variant_oracle.cpp; the same values in the same order).
#[test]
fn conversions_match_qvariant() {
    let mut values = vec![
        Value::Invalid,
        Value::Bool(true),
        Value::Bool(false),
        Value::Int(0),
        Value::Int(5),
        Value::Int(-1),
        Value::UInt(0),
        Value::UInt(4_000_000_000),
        Value::LongLong(0),
        Value::LongLong(-5),
        Value::LongLong((1 << 40) + 3),
        Value::ULongLong(0),
        Value::ULongLong(1 << 63),
        Value::Double(0.0),
        Value::Double(2.5),
        Value::Double(-2.5),
        Value::Double(1e10),
        Value::Double(0.1),
        Value::Double(0.5),
        Value::Double(-0.4),
        Value::Double(-0.5),
        Value::Double(-3e9),
        Value::Float(0.0),
        Value::Float(1.5),
        Value::Float(0.4),
        Value::Float(0.5),
    ];
    for s in [
        "", "0", "false", "FALSE", "fAlse", "no", " 12 ", "0x10", "1.5", "true", "00",
    ] {
        values.push(Value::String(s.to_string()));
        values.push(Value::ByteArray(s.as_bytes().to_vec()));
    }
    let s = |t: &str| Value::String(t.to_string());
    values.extend([
        Value::StringList(vec![]),
        Value::StringList(vec!["a".into()]),
        Value::StringList(vec!["a".into(), "b".into()]),
        Value::List(vec![]),
        Value::List(vec![s("x")]),
        Value::List(vec![Value::ByteArray(b"y".to_vec())]),
        Value::List(vec![Value::Int(1)]),
        Value::List(vec![s("x"), Value::Int(2)]),
    ]);
    let golden = include_str!("golden/mutants/variant_conversions.txt");
    assert_eq!(golden.lines().count(), values.len());
    let mut diffs = Vec::new();
    for (value, want) in values.iter().zip(golden.lines()) {
        let list = value.to_string_list();
        let got = format!(
            "{} {} {} {} {}:{}",
            value.to_bool() as u8,
            value.to_int().map_or("-".to_string(), |i| i.to_string()),
            hex(value.to_qstring().as_bytes()),
            hex(&value.to_byte_array()),
            list.len(),
            hex(list.join("\u{1f}").as_bytes())
        );
        if got != want {
            diffs.push(format!("{value:?}\n  qt:   {want}\n  port: {got}"));
        }
    }
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}

/// Comments at the start of a line (CR LF, LF, indented, inside a section) and
/// a file that ends in a backslash, read by Qt: no comment becomes a key.
#[test]
fn reads_comments_like_qt() {
    let parsed = parse(include_bytes!("golden/mutants/comments.ini"));
    // QSettings::status() is NoError for this file
    assert!(!parsed.file_format_error && !parsed.section_format_error);
    assert_eq!(
        String::from_utf8_lossy(&write(&parsed.map, "\n")),
        String::from_utf8_lossy(include_bytes!("golden/mutants/comments_read_by_qt.ini"))
    );
}

/// A bad line in one section is a format error for the file, even when a
/// later section reads cleanly.
#[test]
fn a_section_format_error_sticks() {
    let parsed = parse(b"[a]\nbad\n[b]\nk=v\n");
    assert!(parsed.section_format_error);
    assert_eq!(
        parsed.sections.iter().map(|s| s.ok).collect::<Vec<_>>(),
        [true, false, true]
    );
}

/// QSettings parses only the section a key can be in.
#[test]
fn a_key_finds_only_its_own_section() {
    use caspar_settings::ini::section_for_key;
    let sections = ["", "a/"];
    assert_eq!(section_for_key(sections, "a/x"), Some("a/"));
    assert_eq!(section_for_key(sections, "b/c"), None);
    assert_eq!(section_for_key(sections, "top"), Some(""));
}

/// Keys "" and "/" are written to the same line; only one is written.
#[test]
fn colliding_keys_are_written_once() {
    let mut map = SettingsMap::new();
    map.insert(Key(String::new()), Value::String("x".into()));
    map.insert(Key("/".into()), Value::String("y".into()));
    let text = String::from_utf8(write(&map, "\n")).unwrap();
    assert_eq!(
        text.lines().filter(|l| l.starts_with('=')).count(),
        1,
        "{text}"
    );
}

/// A comment on the last line, with no line break after it.
#[test]
fn a_comment_can_end_the_file() {
    let parsed = parse(b"a=1\n;end");
    assert_eq!(parsed.map.len(), 1);
    assert!(!parsed.section_format_error);
}
