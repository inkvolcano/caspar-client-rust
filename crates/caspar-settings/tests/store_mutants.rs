//! IniSettings/Settings bookkeeping the format differentials do not reach.
//! Added by mutation testing (item 365); each check is QSettings behaviour.

use caspar_settings::{Backend, IniSettings, Settings, Status, Value};

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "caspar-settings-mutants-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn contains_and_location() {
    let d = dir("contains");
    let path = d.join("a.ini");
    let mut s = Settings::ini(&path).unwrap();
    assert!(!s.contains("k"));
    s.set_value("k", "v");
    assert!(s.contains("k"));
    assert!(!s.contains("other"));
    assert_eq!(s.location(), path.to_string_lossy());
}

#[test]
fn line_ending_is_what_was_set() {
    let d = dir("eol");
    let path = d.join("a.ini");
    let mut ini = IniSettings::open(&path).unwrap();
    ini.set_line_ending("\r\n");
    ini.set("k", Value::String("v".into()));
    ini.sync().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"[General]\r\nk=v\r\n");
    assert_eq!(ini.location(), path.to_string_lossy());
}

#[test]
fn a_sync_with_nothing_to_write_reads_what_another_writer_saved() {
    let d = dir("reread");
    let path = d.join("a.ini");
    let mut ini = IniSettings::open(&path).unwrap();
    std::fs::write(&path, "[General]\nk=new\n").unwrap();
    assert_eq!(ini.get("k"), None);
    ini.sync().unwrap();
    assert_eq!(ini.get("k"), Some(Value::String("new".into())));
    // and the file is left as it was
    assert_eq!(std::fs::read(&path).unwrap(), b"[General]\nk=new\n");
}

#[test]
fn an_unreadable_file_is_an_access_error() {
    let d = dir("access");
    // a folder where the file should be
    let path = d.join("a.ini");
    std::fs::create_dir_all(&path).unwrap();
    assert!(IniSettings::open(&path).is_err());
}

#[test]
fn a_broken_section_is_a_format_error_once_looked_up() {
    let d = dir("format");
    let path = d.join("a.ini");
    std::fs::write(&path, "[General]\nk=v\n[broken]\nno equals here\n").unwrap();
    let ini = IniSettings::open(&path).unwrap();
    assert_eq!(ini.status(), Status::NoError);
    assert_eq!(ini.get("k"), Some(Value::String("v".into())));
    assert_eq!(
        ini.status(),
        Status::NoError,
        "only the section looked up is parsed"
    );
    let _ = ini.get("broken/x");
    assert_eq!(ini.status(), Status::FormatError);
}

/// The plist file backend (the Push tool's macOS store, read on every OS):
/// keys, removing a key removes its children but not a sibling sharing its
/// first letters, a nested dictionary reads as a map, and its location.
#[test]
fn plist_file_backend_keys_remove_and_location() {
    use caspar_settings::mac::PlistFileSettings;
    let d = dir("plist");
    let path = d.join("com.casparcg.TemplatePush.plist");
    let mut nested = plist::Dictionary::new();
    nested.insert("x".into(), plist::Value::String("1".into()));
    let mut root = plist::Dictionary::new();
    root.insert("m".into(), plist::Value::Dictionary(nested));
    plist::Value::Dictionary(root)
        .to_file_binary(&path)
        .unwrap();

    let mut p = PlistFileSettings::open(&path).unwrap();
    assert!(
        matches!(p.get("m"), Some(Value::Map(_))),
        "{:?}",
        p.get("m")
    );
    for key in ["a", "a/b", "ab", "c"] {
        p.set(key, Value::from(key));
    }
    let mut keys = p.all_keys();
    keys.sort();
    assert_eq!(keys, ["a", "a/b", "ab", "c", "m"]);
    p.remove("a");
    let mut keys = p.all_keys();
    keys.sort();
    assert_eq!(keys, ["ab", "c", "m"]);
    assert_eq!(p.location(), path.to_string_lossy());
    p.sync().unwrap();
    let mut again = PlistFileSettings::open(&path).unwrap().all_keys();
    again.sort();
    assert_eq!(again, ["ab", "c", "m"]);
}

/// QSettings creates the folders an INI file lives in when it first writes.
#[test]
fn sync_creates_missing_folders() {
    let d = dir("folders");
    let path = d.join("new").join("deeper").join("x.ini");
    let mut s = Settings::ini(&path).unwrap();
    s.set_value("k", "v");
    s.sync().unwrap();
    assert!(path.is_file());
}

#[test]
fn only_invalid_is_not_valid() {
    assert!(!Value::Invalid.is_valid());
    assert!(Value::from("").is_valid());
    assert!(Value::Bool(false).is_valid());
}

#[test]
fn the_data_folder_is_under_home() {
    let folder = caspar_settings::paths::DataFolder::under_home("/home/op");
    assert_eq!(
        folder.root(),
        &std::path::PathBuf::from("/home/op/.CasparCG/Client")
    );
}

/// `comify` as QSettings applies it on macOS: a two-letter or listed TLD is
/// kept as given, and a name with no letters falls back to Qt's default.
#[test]
fn organisation_names_become_preference_domains_like_qt() {
    use caspar_settings::mac::domains;
    assert_eq!(domains("foo.de", "App").1, "de.foo");
    assert_eq!(domains("foo.museum", "").1, "museum.foo");
    assert_eq!(domains("Caspar CG", "").1, "com.caspar-cg");
    assert_eq!(
        domains("!!!", "App"),
        (
            Some("com.trolltech.unknown-organization.App".to_string()),
            "com.trolltech.unknown-organization".to_string()
        )
    );
}
