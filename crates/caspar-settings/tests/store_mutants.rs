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
