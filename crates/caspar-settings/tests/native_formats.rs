//! The registry and plist mappings, from `qsettings_win.cpp` and
//! `qsettings_mac.cpp` (Qt 6.4). Qt's own Windows and macOS backends cannot
//! run in the Linux oracle, so these expectations are worked from that source;
//! each names the lines it follows.

use std::collections::BTreeMap;

use caspar_settings::mac::{self, PlistFileSettings};
use caspar_settings::paths::DataFolder;
use caspar_settings::push::{PushSettings, StoredTarget};
use caspar_settings::registry::{self, Hive, RegType};
use caspar_settings::{layout, Backend, Settings, Value};

fn utf16z(s: &str) -> Vec<u8> {
    let mut v: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    v.extend([0, 0]);
    v
}

#[test]
fn registry_paths_for_the_push_tool() {
    // QWinSettingsPrivate constructor: application key, then OrganizationDefaults,
    // HKCU before HKLM.
    assert_eq!(
        registry::search_paths("CasparCG", "TemplatePush"),
        vec![
            (
                Hive::CurrentUser,
                "Software\\CasparCG\\TemplatePush".to_string()
            ),
            (
                Hive::CurrentUser,
                "Software\\CasparCG\\OrganizationDefaults".to_string()
            ),
            (
                Hive::LocalMachine,
                "Software\\CasparCG\\TemplatePush".to_string()
            ),
            (
                Hive::LocalMachine,
                "Software\\CasparCG\\OrganizationDefaults".to_string()
            ),
        ]
    );
    assert!(registry::search_paths("", "x").is_empty());
}

#[test]
fn registry_key_names() {
    assert_eq!(registry::escaped_key("group/a\\b"), "group\\a/b");
    assert_eq!(
        registry::split_key("group\\sub\\name"),
        ("group\\sub\\".to_string(), "name".to_string())
    );
    assert_eq!(
        registry::split_key("source"),
        (String::new(), "source".to_string())
    );
    assert_eq!(
        registry::split_key("g\\Default"),
        ("g\\".to_string(), String::new())
    );
    assert_eq!(registry::split_key("."), (String::new(), String::new()));
}

#[test]
fn registry_encoding_follows_qwinsettings_set() {
    // A string: REG_SZ with its terminator.
    assert_eq!(
        registry::encode(&"C:/Templates".into()),
        (RegType::Sz, utf16z("C:/Templates"))
    );
    // The Push tool's targets: a QByteArray, so "@ByteArray(...)" as REG_SZ.
    assert_eq!(
        registry::encode(&Value::ByteArray(b"[]".to_vec())),
        (RegType::Sz, utf16z("@ByteArray([])"))
    );
    // A NUL inside forces REG_BINARY, without a terminator.
    let (kind, bytes) = registry::encode(&"a\0b".into());
    assert_eq!(kind, RegType::Binary);
    assert_eq!(bytes, utf16z("@String(a\0b)")[..bytes.len()].to_vec());
    assert_eq!(bytes.len(), "@String(a\0b)".len() * 2);
    // Numbers.
    assert_eq!(
        registry::encode(&Value::Int(-2)),
        (RegType::Dword, (-2i32).to_le_bytes().to_vec())
    );
    assert_eq!(
        registry::encode(&Value::LongLong(1 << 40)),
        (RegType::Qword, (1i64 << 40).to_le_bytes().to_vec())
    );
    // A bool is text.
    assert_eq!(
        registry::encode(&Value::Bool(true)),
        (RegType::Sz, utf16z("true"))
    );
    // A string list: REG_MULTI_SZ, doubly terminated...
    let mut multi = utf16z("a");
    multi.extend(utf16z("@@b"));
    multi.extend([0, 0]);
    assert_eq!(
        registry::encode(&Value::StringList(vec!["a".into(), "@b".into()])),
        (RegType::MultiSz, multi)
    );
    // ...unless an item is empty, which REG_MULTI_SZ cannot hold.
    let (kind, _) = registry::encode(&Value::StringList(vec!["a".into(), String::new()]));
    assert_eq!(kind, RegType::Binary);
}

#[test]
fn registry_values_read_back_as_qt_reads_them() {
    for value in [
        Value::from("plain"),
        Value::ByteArray(b"[{\"host\":\"x\"}]".to_vec()),
        Value::from("a\0b"),
        Value::Int(7),
        Value::LongLong(-5),
        Value::StringList(vec!["a".into(), "@b".into()]),
        Value::Rect {
            x: 1,
            y: 2,
            width: 3,
            height: 4,
        },
    ] {
        let (kind, bytes) = registry::encode(&value);
        assert_eq!(
            registry::decode(kind, &bytes),
            Some(value.clone()),
            "{value:?}"
        );
    }
    // A bool comes back as its text, as from Qt.
    let (kind, bytes) = registry::encode(&Value::Bool(false));
    assert_eq!(registry::decode(kind, &bytes), Some(Value::from("false")));
    // REG_SZ without a terminator (written by another tool) still reads.
    let raw: Vec<u8> = "x".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    assert_eq!(registry::decode(RegType::Sz, &raw), Some(Value::from("x")));
    assert_eq!(registry::decode(RegType::Other(6), &raw), None);
}

#[test]
fn mac_domain_for_the_push_tool() {
    assert_eq!(
        mac::domains("CasparCG", "TemplatePush"),
        (
            Some("com.casparcg.TemplatePush".to_string()),
            "com.casparcg".to_string()
        )
    );
    // An organisation that is already a domain is reversed.
    assert_eq!(
        mac::domains("casparcg.com", "X"),
        (
            Some("com.casparcg.X".to_string()),
            "com.casparcg".to_string()
        )
    );
    assert_eq!(
        mac::domains("My Org!", "App").0.as_deref(),
        Some("com.my-org.App")
    );
    assert_eq!(
        mac::preferences_path("/Users/op", "CasparCG", "TemplatePush"),
        std::path::PathBuf::from("/Users/op/Library/Preferences/com.casparcg.TemplatePush.plist")
    );
}

#[test]
fn mac_keys_rotate_slashes_dots_and_middots() {
    assert_eq!(
        mac::mac_key("4.0/BrowserCommand"),
        "4\u{b7}0.BrowserCommand"
    );
    assert_eq!(mac::qt_key("4\u{b7}0.BrowserCommand"), "4.0/BrowserCommand");
    assert_eq!(mac::mac_key("source"), "source");
}

#[test]
fn mac_values_map_as_macvalue_and_qtvalue() {
    // A byte array is <data>, raw: not "@ByteArray(...)".
    assert_eq!(
        mac::to_plist(&Value::ByteArray(b"[]".to_vec())),
        plist::Value::Data(b"[]".to_vec())
    );
    assert_eq!(
        mac::from_plist(&plist::Value::Data(b"[]".to_vec())),
        Value::ByteArray(b"[]".to_vec())
    );
    // Data that happens to start with '@' but is no encoded variant stays bytes.
    assert_eq!(
        mac::from_plist(&plist::Value::Data(b"@home".to_vec())),
        Value::ByteArray(b"@home".to_vec())
    );
    assert_eq!(
        mac::from_plist(&plist::Value::Data(b"@Rect(1 2 3 4)".to_vec())),
        Value::Rect {
            x: 1,
            y: 2,
            width: 3,
            height: 4
        }
    );
    // Strings go through variantToString: '@' doubled, NUL makes data.
    assert_eq!(
        mac::to_plist(&"@x".into()),
        plist::Value::String("@@x".into())
    );
    assert_eq!(
        mac::from_plist(&plist::Value::String("@@x".into())),
        Value::from("@x")
    );
    assert_eq!(
        mac::to_plist(&"a\0b".into()),
        plist::Value::Data(b"@String(a\0b)".to_vec())
    );
    // Native types stay native.
    assert_eq!(
        mac::to_plist(&Value::Bool(true)),
        plist::Value::Boolean(true)
    );
    assert_eq!(
        mac::from_plist(&plist::Value::Boolean(true)),
        Value::Bool(true)
    );
    assert_eq!(
        mac::from_plist(&plist::Value::Integer(5.into())),
        Value::LongLong(5)
    );
    assert_eq!(
        mac::from_plist(&plist::Value::Real(0.5)),
        Value::Double(0.5)
    );
    // An array of strings is a QStringList; anything else in it makes a list.
    assert_eq!(
        mac::from_plist(&plist::Value::Array(vec![plist::Value::String("a".into())])),
        Value::StringList(vec!["a".into()])
    );
    assert_eq!(
        mac::from_plist(&plist::Value::Array(vec![plist::Value::Boolean(false)])),
        Value::List(vec![Value::Bool(false)])
    );
    // Inside a dictionary every array is a QVariantList.
    let mut dict = plist::Dictionary::new();
    dict.insert(
        "k".into(),
        plist::Value::Array(vec![plist::Value::String("a".into())]),
    );
    assert_eq!(
        mac::from_plist(&plist::Value::Dictionary(dict)),
        Value::Map([("k".into(), Value::List(vec!["a".into()]))].into())
    );
}

#[test]
fn push_settings_survive_a_plist_written_on_a_mac() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("com.casparcg.TemplatePush.plist");
    // As CFPreferences stores what the C++ tool saved.
    let mut dict = plist::Dictionary::new();
    dict.insert(
        "source".into(),
        plist::Value::String("/Users/op/Templates".into()),
    );
    dict.insert(
        "targets".into(),
        plist::Value::Data(
            br#"[{"host":"10.0.0.5","name":"A","port":3000,"send":true,"token":"t"}]"#.to_vec(),
        ),
    );
    plist::Value::Dictionary(dict)
        .to_file_binary(&path)
        .unwrap();

    let backend = PlistFileSettings::open(&path).unwrap();
    let mut settings = Settings::with_backend(Box::new(backend));
    let loaded = PushSettings::load(&settings);
    assert_eq!(loaded.source, "/Users/op/Templates");
    assert_eq!(
        loaded.targets,
        vec![StoredTarget {
            send: true,
            name: "A".into(),
            host: "10.0.0.5".into(),
            port: 3000,
            token: "t".into(),
        }]
    );
    assert_eq!(loaded.targets[0].address(), "10.0.0.5:3000");

    // And what we write is what the C++ tool reads.
    let mut changed = loaded.clone();
    changed.source = "  /Volumes/Show  ".into();
    changed.save(&mut settings);
    settings.sync().unwrap();
    drop(settings);
    let reread = PlistFileSettings::open(&path).unwrap();
    assert_eq!(reread.get("source"), Some(Value::from("/Volumes/Show")));
    match plist::Value::from_file(&path).unwrap() {
        plist::Value::Dictionary(d) => assert_eq!(
            d.get("targets"),
            Some(&plist::Value::Data(
                br#"[{"host":"10.0.0.5","name":"A","port":3000,"send":true,"token":"t"}]"#.to_vec()
            ))
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn data_folder_layout() {
    let folder = DataFolder::under_home("/home/op");
    assert_eq!(
        folder.database(),
        std::path::PathBuf::from("/home/op/.CasparCG/Client/Database.s3db")
    );
    assert_eq!(
        folder.logs(),
        std::path::PathBuf::from("/home/op/.CasparCG/Client/Logs")
    );
    assert_eq!(
        folder.auto_save(),
        std::path::PathBuf::from("/home/op/.CasparCG/Client/AutoSave")
    );
    assert_eq!(
        folder.as_run(),
        std::path::PathBuf::from("/home/op/.CasparCG/Client/AsRun")
    );
}

#[cfg(not(windows))]
#[test]
fn ini_settings_file_name() {
    let p =
        caspar_settings::paths::ini_settings_path_with("CasparCG", "TemplatePush", true).unwrap();
    assert!(
        p.to_string_lossy().ends_with("/CasparCG/TemplatePush.conf"),
        "{p:?}"
    );
    let p = caspar_settings::paths::ini_settings_path_with("", "", false).unwrap();
    assert!(
        p.to_string_lossy().ends_with("/Unknown Organization.ini"),
        "{p:?}"
    );
}

#[test]
fn layout_presets_save_and_apply_like_the_preset_bar() {
    let mut config = BTreeMap::new();
    config.insert("LayoutColumnOrder", "panel1,mainwindow,panel2");
    config.insert("LayoutPanel1", "Library");
    config.insert("LayoutPanel2", "");
    config.insert("LibraryPanelHeight", "300");
    config.insert("Theme", "Flat");
    let get = |k: &str| config.get(k).map(|v| v.to_string()).unwrap_or_default();

    // Save: owned keys with a value only.
    let saved = layout::capture(layout::SCOPE_PANEL, get);
    assert_eq!(saved.len(), 3);
    assert!(!saved.contains_key("LayoutPanel2"));
    assert!(!saved.contains_key("Theme"));
    let json = layout::serialise(&saved);
    assert_eq!(
        json,
        r#"{"LayoutColumnOrder":"panel1,mainwindow,panel2","LayoutPanel1":"Library","LibraryPanelHeight":"300"}"#
    );

    // Apply: every owned key written, the missing ones cleared.
    let writes = layout::apply(&json, layout::SCOPE_PANEL).unwrap();
    assert_eq!(writes.len(), layout::keys_for(layout::SCOPE_PANEL).len());
    assert!(writes.contains(&("LayoutPanel1".into(), "Library".into())));
    assert!(writes.contains(&("LayoutPanel2".into(), String::new())));
    assert!(writes.contains(&("PanelSizeMode_Clock".into(), String::new())));

    // Nothing understood: nothing changes.
    assert_eq!(layout::apply(r#"{"Other":"x"}"#, layout::SCOPE_PANEL), None);
    assert_eq!(layout::apply(&json, layout::SCOPE_SIMPLE), None);
}

/// The real registry or CFPreferences, on the CI runners that have them. Uses
/// a throwaway application name and removes it again.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn native_store_round_trip() {
    let app = format!("RoundTrip{}", std::process::id());
    {
        let mut s = Settings::native("caspar-settings-test", &app).unwrap();
        PushSettings {
            source: "C:/Templates".into(),
            targets: vec![StoredTarget {
                send: false,
                name: "Régie".into(),
                host: "10.0.0.9".into(),
                port: 3001,
                token: "t".into(),
            }],
        }
        .save(&mut s);
        s.set_value("group/count", 5);
        s.set_value("list", Value::StringList(vec!["a".into(), "@b".into()]));
        s.sync().unwrap();
    }
    {
        let mut s = Settings::native("caspar-settings-test", &app).unwrap();
        let loaded = PushSettings::load(&s);
        assert_eq!(loaded.source, "C:/Templates");
        assert_eq!(loaded.targets.len(), 1);
        assert_eq!(loaded.targets[0].name, "Régie");
        assert_eq!(loaded.targets[0].address(), "10.0.0.9:3001");
        assert!(!loaded.targets[0].send);
        assert_eq!(s.value("group/count").and_then(|v| v.to_int()), Some(5));
        assert_eq!(
            s.value("list").map(|v| v.to_string_list()),
            Some(vec!["a".to_string(), "@b".to_string()])
        );
        // On macOS the keys every application shares are listed too, as Qt
        // lists them.
        let own = |s: &Settings| {
            let mut keys = s.all_keys();
            keys.retain(|k| {
                !cfg!(target_os = "macos")
                    || ["group/count", "list", "source", "targets"].contains(&k.as_str())
            });
            keys.sort();
            keys
        };
        let keys = own(&s);
        assert_eq!(keys, vec!["group/count", "list", "source", "targets"]);
        for k in ["source", "targets", "list", "group"] {
            s.remove(k);
        }
        s.sync().unwrap();
        assert!(own(&s).is_empty());
    }
}

/// Found by the random comparison with Qt 6.5.3 on Windows (seed 50981909692):
/// `QString::fromWCharArray` decodes the text, byte order mark and all.
#[test]
fn registry_texts_lose_a_byte_order_mark_as_in_qt() {
    let bytes = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    let read = |kind, s: &str| registry::decode(kind, &bytes(s)).unwrap();

    assert_eq!(read(RegType::Sz, "\u{feff}\0"), Value::from(""));
    assert_eq!(
        read(RegType::Sz, "\u{feff}a\u{feff}\0"),
        Value::from("a\u{feff}")
    );
    assert_eq!(read(RegType::Binary, "\u{feff}a"), Value::from("a"));
    // A swapped mark swaps what follows.
    assert_eq!(read(RegType::Sz, "\u{fffe}\u{4100}\0"), Value::from("A"));
    let list = |items: &[&str]| Value::StringList(items.iter().map(|s| s.to_string()).collect());
    assert_eq!(
        read(RegType::MultiSz, "true\0\u{feff}b\0\0"),
        list(&["true", "b"])
    );
    // Qt then looks for the next text one place too early and stops.
    assert_eq!(
        read(RegType::MultiSz, "a\0\u{feff}b\0c\0\0"),
        list(&["a", "b"])
    );
}
