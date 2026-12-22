//! Reverse compatibility (work item 90): Qt and the C++ client read the
//! settings the Rust client writes.
//!
//! - Push tool settings: the Rust client writes them with `QSettings`' INI
//!   format on Linux (and the registry / a plist on Windows / macOS, checked
//!   by .github/workflows/reverse-native.yml). `oracle/reverse/build.sh` has
//!   Qt 6 read every INI file in `tests/reverse/ini/` (written by this test)
//!   key by key (`.qt`) and as PushWindow::loadSettings does (`.push`). What
//!   Qt reads has to be what the Rust client meant to write.
//! - Layout presets: the JSON the Rust client stores in the LayoutPreset
//!   table (`layout::capture` + `layout::serialise`), read back with the
//!   client's own `LayoutPreset::deserialise` (`layout.qt`).
//!
//! `REVERSE_SETTINGS=<dir>` writes the INI files and `layout.txt` there for
//! the oracle.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use caspar_settings::layout;
use caspar_settings::push::{PushSettings, StoredTarget};
use caspar_settings::{IniSettings, Settings, Value};

fn reverse_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reverse")
}

/// settings_oracle.cpp's `esc`.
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

/// settings_oracle.cpp's `describe`, for the types written here.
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

/// What a scenario means to store: keys in QSettings' order, typed.
struct Intent {
    values: BTreeMap<String, Value>,
    push: Option<PushSettings>,
}

/// INI keys come back as the strings Qt wrote them from; most types come back
/// as strings, which is what `QSettings::value()` returns from an INI file.
fn as_read_back(v: &Value) -> Value {
    match v {
        Value::Bool(b) => Value::String(if *b { "true" } else { "false" }.into()),
        Value::Int(i) => Value::String(i.to_string()),
        Value::LongLong(i) => Value::String(i.to_string()),
        Value::StringList(l) if l.len() == 1 => Value::String(l[0].clone()),
        Value::StringList(l) => Value::StringList(l.clone()),
        other => other.clone(),
    }
}

fn expected_dump(intent: &Intent) -> String {
    let mut out = String::from("status 0\n");
    let mut keys: Vec<&String> = intent.values.keys().collect();
    // QSettings::allKeys on an INI file: General keys and groups, sorted the
    // way Qt sorts them (UTF-16, case-sensitive).
    keys.sort_by(|a, b| qtcompat::compare_utf16(a, b));
    let mut groups: Vec<String> = Vec::new();
    for key in keys {
        out.push_str(&format!(
            "{}\t{}\n",
            esc(key),
            describe(&as_read_back(&intent.values[key]))
        ));
        if let Some((group, _)) = key.split_once('/') {
            if !groups.iter().any(|g| g == group) {
                groups.push(group.to_string());
            }
        }
    }
    out.push_str("groups");
    for g in groups {
        out.push_str(&format!(" {}", esc(&g)));
    }
    out.push('\n');
    out
}

fn expected_push(p: &PushSettings) -> String {
    let mut out = format!("source {}\n", esc(p.source.trim()));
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

fn target(send: bool, name: &str, host: &str, port: i32, token: &str) -> StoredTarget {
    StoredTarget {
        send,
        name: name.into(),
        host: host.into(),
        port,
        token: token.into(),
    }
}

fn push_intent(p: PushSettings) -> Intent {
    let mut values = BTreeMap::new();
    values.insert("source".into(), Value::String(p.source.trim().to_string()));
    values.insert("targets".into(), Value::ByteArray(p.targets_json()));
    Intent {
        values,
        push: Some(p),
    }
}

/// Each scenario: a name, what was in the file before (written by an earlier
/// Rust session), and what the Rust client writes now.
type Run = Box<dyn Fn(&mut Settings) -> Intent>;

fn scenarios() -> Vec<(&'static str, Option<Run>, Run)> {
    let push = |p: PushSettings| -> Run {
        Box::new(move |s: &mut Settings| {
            p.save(s);
            push_intent(p.clone())
        })
    };
    let mut list: Vec<(&'static str, Option<Run>, Run)> = vec![
        (
            "push",
            None,
            push(PushSettings {
                source: "  C:/Templates/Main show  ".into(),
                targets: vec![
                    target(true, "Studio A", "10.0.0.5", 3000, "s3cr\"et\\"),
                    target(
                        false,
                        "Régie 🎬",
                        "https://relay.example.com/relay/relay.php",
                        3000,
                        "tab\there",
                    ),
                    target(true, "", "github:owner/repo@main", 3000, "\u{1}ctl"),
                    target(true, "Port", "studio-b.local", 4123, ""),
                ],
            }),
        ),
        ("push-empty", None, push(PushSettings::default())),
        (
            "push-replaces-earlier",
            Some(push(PushSettings {
                source: "/old/source".into(),
                targets: vec![
                    target(true, "a", "1.1.1.1", 1, "x"),
                    target(true, "b", "2.2.2.2", 2, "y"),
                ],
            })),
            push(PushSettings {
                source: "/srv/templates/Ünïcode; [brackets] = and, commas".into(),
                targets: vec![target(
                    false,
                    "only = one; really",
                    "GitHub:Org/Repo",
                    3000,
                    "ghp_[]=;,#",
                )],
            }),
        ),
    ];
    list.push((
        "types",
        None,
        Box::new(|s: &mut Settings| {
            let values: Vec<(&str, Value)> = vec![
                ("source", Value::String(" leading and trailing ".into())),
                ("comma", Value::String("a, b, c".into())),
                ("at", Value::String("@Variant(not really)".into())),
                ("quote", Value::String("say \"hi\"; ok".into())),
                ("newline", Value::String("one\ntwo\r\nthree".into())),
                ("unicode", Value::String("Bühne — 演播室 🎬".into())),
                ("empty", Value::String(String::new())),
                (
                    "list",
                    Value::StringList(vec!["a".into(), "b, c".into(), String::new()]),
                ),
                ("one-item-list", Value::StringList(vec!["solo".into()])),
                (
                    "bytes",
                    Value::ByteArray(vec![0, 1, 0x7f, 0x80, 0xff, b'"']),
                ),
                ("bool", Value::Bool(true)),
                ("int", Value::Int(-42)),
                ("big", Value::LongLong(1 << 40)),
                ("group/key", Value::String("in a group".into())),
                ("group/sub/key", Value::String("deeper".into())),
                ("Space Key", Value::String("spaces".into())),
                ("ünï", Value::String("non-ASCII key".into())),
            ];
            let mut intent = BTreeMap::new();
            for (k, v) in values {
                s.set_value(k, v.clone());
                intent.insert(k.to_string(), v);
            }
            Intent {
                values: intent,
                push: None,
            }
        }),
    ));
    list
}

/// The Rust client's INI settings, as on Linux (where it uses them): "\n"
/// line ends, also when this test runs on Windows.
fn ini(path: &Path) -> Settings {
    let mut backend = IniSettings::open(path).unwrap();
    backend.set_line_ending("\n");
    Settings::with_backend(Box::new(backend))
}

/// Runs every scenario into `dir`, returning each file's intent.
fn write_all(dir: &Path) -> Vec<(String, Intent)> {
    let mut out = Vec::new();
    for (name, before, run) in scenarios() {
        let path = dir.join(format!("{name}.ini"));
        let _ = std::fs::remove_file(&path);
        if let Some(before) = before {
            let mut s = ini(&path);
            before(&mut s);
            s.sync().unwrap();
        }
        let mut s = ini(&path);
        let intent = run(&mut s);
        s.sync().unwrap();
        out.push((name.to_string(), intent));
    }
    out
}

/// Layout presets as the layout bar's Save stores them.
fn layout_lines() -> String {
    let mut out = String::new();
    let odd = |key: &str| -> String {
        match key.len() % 5 {
            0 => String::new(), // at its default: not stored
            1 => "1".into(),
            2 => format!("{key} \"quoted\" \\ / Ü 🎬"),
            3 => "line\nbreak\ttab".into(),
            _ => "\u{7f}\u{1}control".into(),
        }
    };
    for scope in [layout::SCOPE_PANEL, layout::SCOPE_SIMPLE] {
        for config in [
            Box::new(odd) as Box<dyn Fn(&str) -> String>,
            Box::new(|_: &str| String::new()),
            Box::new(|k: &str| format!("{k}=value")),
        ] {
            let captured = layout::capture(scope, config);
            out.push_str(&format!("{scope}\t{}\n", layout::serialise(&captured)));
        }
    }
    out
}

fn expected_layout() -> String {
    let mut out = String::new();
    for line in layout_lines().lines() {
        let (scope, json) = line.split_once('\t').unwrap();
        // What was captured, recovered from the JSON text the Rust client
        // wrote: serde reads it independently of either client.
        let values: BTreeMap<String, String> = serde_json::from_str(json).unwrap();
        let mut entries: Vec<(&String, &String)> = values.iter().collect();
        entries.sort_by(|a, b| qtcompat::compare_utf16(a.0, b.0));
        out.push_str(&format!("{scope} {}", entries.len()));
        for (k, v) in entries {
            out.push_str(&format!("|{}={}", esc(k), esc(v)));
        }
        out.push('\n');
    }
    out
}

#[test]
#[ignore = "run by oracle/reverse/build.sh"]
fn write_what_the_rust_client_writes() {
    let dir = PathBuf::from(std::env::var("REVERSE_SETTINGS").expect("REVERSE_SETTINGS"));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, intent) in write_all(&dir) {
        std::fs::write(dir.join(format!("{name}.expected")), expected_dump(&intent)).unwrap();
        if let Some(p) = &intent.push {
            std::fs::write(dir.join(format!("{name}.expected-push")), expected_push(p)).unwrap();
        }
    }
    std::fs::write(dir.join("layout.txt"), layout_lines()).unwrap();
    std::fs::write(dir.join("layout.expected"), expected_layout()).unwrap();
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(reverse_dir().join(rel))
        .unwrap_or_else(|e| panic!("{rel}: {e} (run oracle/reverse/build.sh)"))
}

#[test]
fn qt_reads_the_push_settings_the_rust_client_writes() {
    let dir = tempfile::tempdir().unwrap();
    let written = write_all(dir.path());
    assert!(written.len() >= 4);
    for (name, intent) in written {
        // The file Qt read is the file the Rust client writes today.
        let ours = std::fs::read(dir.path().join(format!("{name}.ini"))).unwrap();
        let kept = std::fs::read(reverse_dir().join(format!("ini/{name}.ini"))).unwrap();
        assert_eq!(
            // Qt ends an INI file's lines with \r\n on Windows; the kept files
            // are from Linux.
            String::from_utf8_lossy(&ours).replace("\r\n", "\n"),
            String::from_utf8_lossy(&kept),
            "{name}.ini changed: run oracle/reverse/build.sh"
        );
        assert_eq!(
            read(&format!("ini/{name}.qt")),
            expected_dump(&intent),
            "{name}: what Qt reads"
        );
        if let Some(p) = &intent.push {
            assert_eq!(
                read(&format!("ini/{name}.push")),
                expected_push(p),
                "{name}: what Push shows"
            );
        }
    }
}

#[test]
fn the_cpp_client_reads_the_layout_presets_the_rust_client_saves() {
    assert_eq!(
        layout_lines(),
        read("layout.txt"),
        "layout.txt changed: run oracle/reverse/build.sh"
    );
    assert_eq!(read("layout.qt"), expected_layout());
}

/// A plist `<date>` reads as its ISO 8601 text here and as a `QDateTime` in Qt
/// (DIFFERENCES.md, "Dates"). The preferences macOS shares between all
/// applications hold some.
fn is_plist_date(text: &str) -> bool {
    cfg!(target_os = "macos")
        && text.len() >= "2026-12-14T04:06:57Z".len()
        && text.ends_with('Z')
        && text.char_indices().all(|(i, c)| match i {
            4 | 7 => c == '-',
            10 => c == 'T',
            13 | 16 => c == ':',
            19 => c == '.' || c == 'Z',
            _ => c.is_ascii_digit() || i + 1 == text.len(),
        })
}

/// The native store (registry or plist): the Rust client writes every
/// scenario under a test application name, then reads it back itself.
/// .github/workflows/reverse-native.yml has Qt read the same keys, and the two
/// must agree. The Push tool's own keys must also read back as written.
#[test]
#[ignore = "run by .github/workflows/reverse-native.yml"]
fn write_native_push_settings() {
    let app = std::env::var("REVERSE_NATIVE_APP").expect("REVERSE_NATIVE_APP");
    let out = PathBuf::from(std::env::var("REVERSE_SETTINGS").expect("REVERSE_SETTINGS"));
    std::fs::create_dir_all(&out).unwrap();
    for (name, before, run) in scenarios() {
        let app = format!("{app}-{name}");
        {
            let mut s = Settings::native("CasparCG", &app).unwrap();
            for key in s.all_keys() {
                s.remove(&key);
            }
            if let Some(before) = &before {
                before(&mut s);
            }
            s.sync().unwrap();
        }
        let intent = {
            let mut s = Settings::native("CasparCG", &app).unwrap();
            let intent = run(&mut s);
            s.sync().unwrap();
            intent
        };
        let s = Settings::native("CasparCG", &app).unwrap();
        if let Some(p) = &intent.push {
            let back = PushSettings::load(&s);
            assert_eq!(back.source, p.source.trim(), "{name}: source");
            assert_eq!(back.targets, p.targets, "{name}: targets");
        }
        let mut dump = String::from("status 0\n");
        for key in s.all_keys() {
            let v = s.value(&key).unwrap_or(Value::Invalid);
            let v = match &v {
                Value::String(text) if is_plist_date(text) => "other:QDateTime".into(),
                v => describe(v),
            };
            dump.push_str(&format!("{}\t{v}\n", esc(&key)));
        }
        dump.push_str("groups");
        for g in s.child_groups() {
            dump.push_str(&format!(" {}", esc(&g)));
        }
        dump.push('\n');
        std::fs::write(out.join(format!("{name}.app")), &app).unwrap();
        std::fs::write(out.join(format!("{name}.expected")), dump).unwrap();
    }
}
