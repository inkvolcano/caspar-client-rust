//! Compares caspar-settings with Qt 6.4 and the original client, through the
//! golden files `oracle/settings/build.sh` writes. The scenarios repeat
//! `oracle/settings/settings_oracle.cpp` value for value.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use caspar_settings::layout;
use caspar_settings::push::{PushSettings, StoredTarget};
use caspar_settings::{IniSettings, Settings, Status, Value};

fn golden(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(rel)
}

/// The oracle's `esc`: UTF-16 units, escaping controls, non-ASCII and the
/// dump's own separators.
fn esc(s: &str) -> String {
    let mut out = String::new();
    for u in s.encode_utf16() {
        if !(0x20..0x7f).contains(&u) || matches!(u, 0x5c | 0x7c | 0x3b | 0x28 | 0x29) {
            out.push_str(&format!("\\u{{{u:x}}}"));
        } else {
            out.push(u as u8 as char);
        }
    }
    out
}

/// The oracle's `describe`.
fn describe(v: &Value) -> String {
    match v {
        Value::Invalid => "invalid".into(),
        Value::String(s) => format!("string:{}", esc(s)),
        Value::StringList(l) => format!(
            "stringlist[{}]:{}",
            l.len(),
            l.iter().map(|s| esc(s)).collect::<Vec<_>>().join("|")
        ),
        Value::List(l) => format!(
            "list[{}]:({})",
            l.len(),
            l.iter().map(describe).collect::<Vec<_>>().join(";")
        ),
        Value::Map(m) => {
            let mut entries: Vec<_> = m.iter().collect();
            entries.sort_by(|a, b| qtcompat::compare_utf16(a.0, b.0));
            format!(
                "map[{}]:({})",
                entries.len(),
                entries
                    .iter()
                    .map(|(k, v)| format!("{}={}", esc(k), describe(v)))
                    .collect::<Vec<_>>()
                    .join(";")
            )
        }
        Value::ByteArray(b) => format!(
            "bytes:{}",
            b.iter().map(|x| format!("{x:02x}")).collect::<String>()
        ),
        Value::Rect {
            x,
            y,
            width,
            height,
        } => format!("rect:{x},{y},{width},{height}"),
        Value::Size { width, height } => format!("size:{width},{height}"),
        Value::Point { x, y } => format!("point:{x},{y}"),
        Value::Int(i) => format!("int:{i}"),
        Value::Bool(b) => format!("bool:{b}"),
        Value::Double(_) => format!("double:{}", v.to_qstring()),
        Value::LongLong(i) => format!("longlong:{i}"),
        other => format!("other:{other:?}"),
    }
}

fn scenario(name: &str, seed: Option<&str>, run: impl FnOnce(&mut Settings)) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("{name}.ini"));
    if let Some(seed) = seed {
        std::fs::write(&path, seed).unwrap();
    }
    {
        // The golden files are Qt's on Linux, so "\n" line ends everywhere.
        let mut backend = IniSettings::open(&path).unwrap();
        backend.set_line_ending("\n");
        let mut s = Settings::with_backend(Box::new(backend));
        run(&mut s);
        s.sync().unwrap();
    }
    let ours = std::fs::read(&path).unwrap();
    let theirs = std::fs::read(golden(&format!("ini-write/{name}.ini"))).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&ours),
        String::from_utf8_lossy(&theirs),
        "scenario {name}"
    );
    assert_eq!(ours, theirs, "scenario {name} (bytes)");
}

fn push_targets() -> PushSettings {
    PushSettings {
        source: "C:/Templates/Main show".into(),
        targets: vec![
            StoredTarget {
                send: true,
                name: "Studio A".into(),
                host: "10.0.0.5".into(),
                port: 3000,
                token: "s3cr\"et\\".into(),
            },
            StoredTarget {
                send: false,
                name: "Régie 🎬".into(),
                host: "https://relay.example.com/relay/relay.php".into(),
                port: 3000,
                token: "tab\there".into(),
            },
            StoredTarget {
                send: true,
                name: String::new(),
                host: "github:owner/repo@main".into(),
                port: 3000,
                token: "\u{1}ctl".into(),
            },
        ],
    }
}

#[test]
fn ini_write_push() {
    scenario("push", None, |s| push_targets().save(s));
    scenario("push-empty", None, |s| PushSettings::default().save(s));
}

#[test]
fn ini_write_strings() {
    scenario("strings", None, |s| {
        for (k, v) in [
            ("plain", "hello world"),
            ("empty", ""),
            ("lead", " lead"),
            ("trail", "trail "),
            ("semicolon", "a;b"),
            ("comma", "a,b"),
            ("equals", "a=b"),
            ("quote", "say \"hi\""),
            ("backslash", "C:\\path\\to"),
            ("newline", "one\ntwo\r\nthree"),
            ("tab", "a\tb\u{b}c\u{c}d\u{7}e\u{8}f"),
            ("nul", "a\0b"),
            ("ctrl-digit", "\u{1}9z"),
            ("ctrl-hex", "\u{1f}fg"),
            ("at", "@home"),
            ("atat", "@@x"),
            ("unicode", "café € 🎬"),
            ("del", "a\u{7f}b"),
            ("latin1", "\u{e9}\u{ff}"),
            ("json", "{\"a\":[1,2]}"),
        ] {
            s.set_value(k, v);
        }
    });
}

#[test]
fn ini_write_types() {
    scenario("types", None, |s| {
        s.set_value("bool-true", true);
        s.set_value("bool-false", false);
        s.set_value("int", -42);
        s.set_value("uint", Value::UInt(4_000_000_000));
        s.set_value("longlong", Value::LongLong(-9_000_000_000));
        s.set_value("ulonglong", Value::ULongLong(18_000_000_000_000_000_000));
        s.set_value("double-tenth", Value::Double(0.1));
        s.set_value("double-big", Value::Double(1e20));
        s.set_value("double-small", Value::Double(1e-5));
        s.set_value("double-half", Value::Double(1.5));
        s.set_value("double-whole", Value::Double(3.0));
        s.set_value("double-negzero", Value::Double(-0.0));
        s.set_value("double-long", Value::Double(123456789.125));
        s.set_value("double-third", Value::Double(1.0 / 3.0));
        s.set_value("double-e16", Value::Double(1e16));
        s.set_value("double-e15", Value::Double(123456789012345.0));
        s.set_value("float", Value::Float(0.1));
        s.set_value("list-empty", Value::StringList(vec![]));
        s.set_value("list-one-empty", Value::StringList(vec![String::new()]));
        s.set_value("list-one", Value::StringList(vec!["only".into()]));
        s.set_value(
            "list-three",
            Value::StringList(vec!["a".into(), "b,c".into(), " d ".into()]),
        );
        s.set_value("list-at", Value::StringList(vec!["@x".into(), "y".into()]));
        s.set_value(
            "rect",
            Value::Rect {
                x: 1,
                y: -2,
                width: 300,
                height: 400,
            },
        );
        s.set_value(
            "size",
            Value::Size {
                width: 1920,
                height: 1080,
            },
        );
        s.set_value("point", Value::Point { x: -5, y: 7 });
        s.set_value(
            "bytes",
            Value::ByteArray(vec![b'a', 0, b'b', 0x7f, 0x80, 0xff, b'9']),
        );
        s.set_value("bytes-empty", Value::ByteArray(vec![]));
        s.set_value("bytes-text", Value::ByteArray(b"plain,text".to_vec()));
        s.set_value("invalid", Value::Invalid);
    });
}

#[test]
fn ini_write_variants() {
    scenario("variants", None, |s| {
        s.set_value("list-one-string", Value::List(vec!["x".into()]));
        s.set_value("list-one-int", Value::List(vec![Value::Int(42)]));
        s.set_value(
            "list-one-bytes",
            Value::List(vec![Value::ByteArray(b"z\0y".to_vec())]),
        );
        s.set_value(
            "list-nested",
            Value::List(vec![Value::List(vec!["é".into(), Value::Int(-1)])]),
        );
        let mut map = BTreeMap::new();
        map.insert("b".to_string(), Value::from("s"));
        map.insert("a".to_string(), Value::Int(1));
        map.insert("c".to_string(), Value::Bool(true));
        map.insert("d".to_string(), Value::Double(2.5));
        map.insert(
            "e".to_string(),
            Value::StringList(vec!["p".into(), "q".into()]),
        );
        map.insert("f".to_string(), Value::LongLong(1 << 40));
        s.set_value("map", Value::Map(map));
        s.set_value("map-empty", Value::Map(BTreeMap::new()));
        s.set_value(
            "list-mixed",
            Value::List(vec![
                Value::Bool(true),
                Value::Double(1.5),
                Value::ByteArray(b"z".to_vec()),
                Value::Invalid,
                "@a".into(),
            ]),
        );
        s.set_value("list-one-null-string", Value::List(vec!["".into()]));
    });
}

#[test]
fn ini_write_keys() {
    scenario("keys", None, |s| {
        s.set_value("zeta", 1);
        s.set_value("Alpha", 2);
        s.set_value("alpha", 3);
        s.set_value("group/inner", "x");
        s.set_value("group/sub/deep", "y");
        s.set_value("General/x", "in a group called General");
        s.set_value("general", "top-level key called general");
        s.set_value("//slashes//everywhere/", "normalised");
        s.set_value("with space", "s");
        s.set_value("per%cent", "p");
        s.set_value("café", "k");
        s.set_value("€", "euro");
        s.set_value("dots.and-dash_es", "d");
        s.set_value("Zgroup/a", "z");
        s.set_value("agroup/a", "a");
        s.set_value("back\\slash", "b");
    });
}

#[test]
fn ini_write_updates_existing_files() {
    scenario(
        "update",
        Some(
            "; a comment that is lost\n[General]\nsource=/old/path\nzzz=last\naaa=first\n\n\
             [Window]\ngeometry=@Rect(0 0 10 10)\nkeep=\"quoted, value\"\n",
        ),
        |s| {
            s.set_value("source", "/new/path");
            s.remove("zzz");
            s.set_value("Window/added", true);
            s.remove("Window/geometry");
        },
    );
    scenario(
        "remove-group",
        Some("[General]\na=1\n[grp]\nx=1\ny=2\n"),
        |s| {
            s.remove("grp");
            s.set_value("b", 2);
        },
    );
}

fn dump(path: &Path) -> String {
    let s = Settings::ini(path).unwrap();
    let mut out = format!(
        "status {}\n",
        match s.status() {
            Status::NoError => 0,
            Status::AccessError => 1,
            Status::FormatError => 2,
        }
    );
    for key in s.all_keys() {
        let v = s.value(&key).unwrap_or(Value::Invalid);
        out.push_str(&format!("{}\t{}\n", esc(&key), describe(&v)));
    }
    out.push_str("groups");
    for g in s.child_groups() {
        out.push_str(&format!(" {}", esc(&g)));
    }
    out.push('\n');
    out
}

fn push_dump(path: &Path) -> String {
    let s = Settings::ini(path).unwrap();
    let p = PushSettings::load(&s);
    let mut out = format!("source {}\n", esc(&p.source));
    for t in &p.targets {
        out.push_str(&format!(
            "target {}|{}|{}|{}\n",
            if t.send { "checked" } else { "unchecked" },
            esc(&t.name),
            esc(&t.address()),
            esc(&t.token)
        ));
    }
    out.push_str(&format!("rows {}\n", p.targets.len()));
    out
}

#[test]
fn ini_read_matches_qt() {
    let dir = golden("ini-read");
    let mut n = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "ini") {
            let expected = std::fs::read_to_string(path.with_extension("dump")).unwrap();
            assert_eq!(dump(&path), expected, "{}", path.display());
            let expected = std::fs::read_to_string(path.with_extension("push")).unwrap();
            assert_eq!(push_dump(&path), expected, "{} (push)", path.display());
            n += 1;
        }
    }
    assert!(n >= 7);
}

#[test]
fn layout_matches_the_original() {
    let golden = std::fs::read_to_string(golden("layout.golden")).unwrap();
    let mut lines = golden.lines();

    for scope in ["panel", "simple", "bogus"] {
        assert_eq!(
            lines.next().unwrap(),
            format!("keys {scope} {}", layout::keys_for(scope).join(","))
        );
    }

    let mut values = BTreeMap::new();
    for (k, v) in [
        ("LayoutColumnOrder", "panel1,mainwindow,panel2"),
        ("LayoutPanel1", "AudioLevels,Library,StatusBar"),
        ("LayoutPanel2", ""),
        ("ShowEmptyPanels", "false"),
        ("PanelSizeMode_Library", "expanding"),
        ("LibraryPanelHeight", "412"),
        ("b", "quote\" back\\ slash/ ctl\u{1}\u{1f}\n\t\r\u{8}\u{c}"),
        ("a", "café € 🎬 \u{7f}\u{2028}"),
        ("Z", "upper sorts first"),
        ("é", "non-ascii key"),
        ("", "empty key"),
    ] {
        values.insert(k.to_string(), v.to_string());
    }
    let hex: String = layout::serialise(&values)
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(lines.next().unwrap(), format!("serialise {hex}"));
    assert_eq!(
        lines.next().unwrap(),
        format!("serialise-empty {}", layout::serialise(&BTreeMap::new()))
    );

    let inputs = [
        "{\"LayoutPanel1\":\"Library\",\"LayoutPanel2\":5,\"ShowEmptyPanels\":true,\"Unknown\":\"x\",\
         \"PanelSpan_Clock\":\"2\",\"SimpleModeRows\":\"4\",\"LayoutPanel3\":null,\"LayoutPanel4\":\"\"}",
        "{\"SimpleModeRows\":\"4\",\"SimpleLayoutPanel1\":\"Preview\\u00e9\\n\",\"LayoutPanel1\":\"x\"}",
        "[\"LayoutPanel1\"]",
        "not json",
        "",
        "{\"LayoutPanel1\":\"first\",\"LayoutPanel1\":\"second\"}",
        "{\"LayoutPanel1\":{\"nested\":\"x\"},\"LayoutPanel2\":[\"a\"]}",
        "  {\"LayoutPanel1\" : \"spaced\" }  ",
        "{\"LayoutPanel1\":\"\\ud83c\\udfac surrogate\"}",
    ];
    for (n, input) in inputs.iter().enumerate() {
        for scope in ["panel", "simple"] {
            let parsed = layout::deserialise(input, scope);
            let mut line = format!("deserialise {n} {scope} {}", parsed.len());
            for (k, v) in layout::ordered(&parsed) {
                line.push_str(&format!(" {}={}", esc(k), esc(v)));
            }
            assert_eq!(lines.next().unwrap(), line);
        }
    }

    for name in [
        "  Studio   A  ",
        "",
        "   ",
        "tab\there",
        "ctl\u{1}\u{1f}\u{7f}end",
        "été",
        "0123456789012345678901234567890123456789012345678901234567890123456789",
        "0123456789012345678901234567890123456789012345678901234567 9 tail",
    ] {
        assert_eq!(
            lines.next().unwrap(),
            format!(
                "sanitise {} -> {}",
                esc(name),
                esc(&layout::sanitise_name(name))
            )
        );
    }

    for (a, b) in [
        ("Studio", "studio"),
        (" Studio ", "STUDIO"),
        ("Studio", "Studio 2"),
        ("été", "ÉTÉ"),
    ] {
        assert_eq!(
            lines.next().unwrap(),
            format!(
                "same {} {} {}",
                esc(a),
                esc(b),
                if layout::same_name(a, b) { "yes" } else { "no" }
            )
        );
    }
    assert_eq!(lines.next(), None);
}
