//! The behaviour DIFFERENCES.md lists as deliberate, one test per entry.

use caspar_common::qt_json::{self, JsonValue};
use caspar_settings::{datastream, mac, Settings, Value};
use std::path::Path;

fn text(path: &Path) -> String {
    String::from_utf8(std::fs::read(path).unwrap()).unwrap()
}

// difference: settings/ini-files-windows
#[test]
fn ini_keys_are_case_sensitive_and_sorted_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ini");
    let mut s = Settings::ini(&path).unwrap();
    s.set_value("zeta", "1");
    s.set_value("Alpha", "2");
    s.set_value("alpha", "3");
    s.sync().unwrap();
    let eol = if cfg!(windows) { "\r\n" } else { "\n" };
    assert_eq!(
        text(&path),
        format!("[General]{eol}Alpha=2{eol}alpha=3{eol}zeta=1{eol}")
    );
    let s = Settings::ini(&path).unwrap();
    assert_eq!(s.string("alpha"), "3");
    assert_eq!(s.string("ALPHA"), "", "no case-insensitive match");
}

// The organisation file is a fallback, as in Qt (tests/fallbacks.rs has the rest).
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn the_organisation_file_is_read_too() {
    let dir = tempfile::tempdir().unwrap();
    // The only test here that touches the environment.
    std::env::set_var("XDG_CONFIG_HOME", dir.path());
    // Where Qt would look for an organisation-wide fallback.
    std::fs::write(dir.path().join("CasparCG.conf"), "[General]\nshared=1\n").unwrap();
    std::fs::create_dir_all(dir.path().join("CasparCG")).unwrap();
    let app = dir.path().join("CasparCG/TemplatePush.conf");
    std::fs::write(&app, "[General]\nown=1\n").unwrap();
    let s = Settings::native("CasparCG", "TemplatePush").unwrap();
    assert_eq!(s.string("own"), "1");
    assert_eq!(s.string("shared"), "1");
}

// Each write takes `a.ini.lock` (lockfile.rs) and leaves nothing behind.
#[test]
fn writes_merge_and_leave_no_lock_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ini");
    let mut a = Settings::ini(&path).unwrap();
    let mut b = Settings::ini(&path).unwrap();
    a.set_value("x", "1");
    a.sync().unwrap();
    b.set_value("y", "2");
    b.sync().unwrap();
    let s = Settings::ini(&path).unwrap();
    assert_eq!((s.string("x"), s.string("y")), ("1".into(), "2".into()));
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["a.ini"], "no a.ini.lock, no temporary left");
}

// difference: settings/null-empty-strings
#[test]
fn an_empty_string_streams_as_a_null_qstring() {
    let bytes = datastream::encode(&Value::List(vec![Value::String(String::new())]));
    // QVariantList: id 9, count 1, then QString (id 10) with length 0xffffffff.
    assert_eq!(&bytes[8..], &[0, 0, 0, 10, 0xff, 0xff, 0xff, 0xff]);
    assert_eq!(
        datastream::decode(&bytes),
        Value::List(vec![Value::String(String::new())])
    );
}

// difference: settings/null-byte-arrays-inside-variant
#[test]
fn an_empty_byte_array_streams_with_length_zero() {
    let bytes = datastream::encode(&Value::List(vec![Value::ByteArray(Vec::new())]));
    assert_eq!(&bytes[8..], &[0, 0, 0, 12, 0, 0, 0, 0]);
    // Qt's null form reads back as the same empty array.
    let null = [0, 0, 0, 9, 0, 0, 0, 1, 0, 0, 0, 12, 0xff, 0xff, 0xff, 0xff];
    assert_eq!(
        datastream::decode(&null),
        Value::List(vec![Value::ByteArray(Vec::new())])
    );
}

// difference: settings/dates
// difference: settings/datetime-types-crate-does-not-decode
#[test]
fn payloads_this_crate_does_not_decode_are_written_back_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ini");
    let lines = "[General]\nc=@Variant(\\0\\0\\0\\x43\\x1\\xff\\xff\\x12\\x34)\nd=@DateTime(\\0\\0\\0\\x10\\0)\n";
    std::fs::write(&path, lines).unwrap();
    let mut s = Settings::ini(&path).unwrap();
    assert!(matches!(s.value("c"), Some(Value::Opaque(_))));
    assert!(matches!(s.value("d"), Some(Value::DateTime(_))));
    s.set_value("e", "1");
    s.sync().unwrap();
    assert_eq!(
        text(&path),
        format!("{}e=1\n", lines).replace('\n', if cfg!(windows) { "\r\n" } else { "\n" })
    );

    // A plist <date> is its ISO 8601 text.
    let date = plist::Date::from_xml_format("2026-12-10T08:00:00Z").unwrap();
    assert_eq!(
        mac::from_plist(&plist::Value::Date(date)),
        Value::String("2026-12-10T08:00:00Z".into())
    );
}

// difference: settings/dates
/// A binary plist can hold a date past the year 9999 or before the year 0,
/// which `plist::Date::to_xml_format` cannot write (it panicked, fuzz
/// nightly 2026-12-25): such a date reads as ISO 8601's expanded form.
#[test]
fn a_date_outside_four_digit_years_reads_as_expanded_iso_text() {
    use std::time::{Duration, UNIX_EPOCH};
    let at = |time| mac::from_plist(&plist::Value::Date(plist::Date::from(time)));
    assert_eq!(
        at(UNIX_EPOCH + Duration::from_secs(253_402_300_800 + 86_400 + 3_661)),
        Value::String("+10000-01-02T01:01:01Z".into())
    );
    // Windows' SystemTime starts in 1601, so no plist date before it exists
    // there.
    if let Some(time) = UNIX_EPOCH.checked_sub(Duration::from_secs(62_167_219_200 + 365 * 86_400)) {
        assert_eq!(at(time), Value::String("-00001-01-01T00:00:00Z".into()));
    }
    assert_eq!(
        at(UNIX_EPOCH + Duration::from_secs(253_402_300_799)),
        Value::String("9999-12-31T23:59:59Z".into())
    );
}

/// CFNumber never reports the `kCFNumberIntType` Qt looks for.
#[test]
fn every_cfnumber_reads_as_a_long_long() {
    let int = |n: i64| mac::from_plist(&plist::Value::Integer(n.into()));
    assert_eq!(int(42), Value::LongLong(42));
    assert_eq!(int(-5), Value::LongLong(-5));
    assert_eq!(int(1 << 40), Value::LongLong(1 << 40));
    assert_eq!(int(1 << 40).to_qstring(), "1099511627776");
}

// difference: settings/json-parsing
#[test]
fn a_lone_surrogate_escape_reads_as_a_replacement_character() {
    let doc = qt_json::document(br#"["\ud83c", "\ud83c\udfac"]"#).unwrap();
    let qt_json::Json::Array(items) = doc else {
        panic!("an array");
    };
    assert_eq!(items.first().str().to_string(), "\u{fffd}");
    assert_eq!(items.get(1).str().to_string(), "\u{1f3ac}");
}

// difference: settings/one-process-one-file-two-qsettings
#[test]
fn a_second_settings_sees_what_the_file_says() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ini");
    let mut a = Settings::ini(&path).unwrap();
    a.set_value("n", Value::Int(42));
    a.sync().unwrap();
    let b = Settings::ini(&path).unwrap();
    assert_eq!(b.value("n"), Some(Value::String("42".into())));
    assert_eq!(b.value("n").unwrap().to_int(), Some(42));
}

/// `QDir::homePath()` on Windows takes the profile folder Windows reports
/// first, and each fallback only when its folder exists, as Qt does.
#[test]
fn windows_home_follows_qt_order_and_skips_missing_folders() {
    use caspar_settings::paths::windows_home;
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.to_string())
        }
    };
    let existing: &[&str] = &[r"C:\Users\Ann", r"D:\Home", r"E:\h"];
    let exists = |p: &str| existing.contains(&p);
    let all = env(&[
        ("USERPROFILE", r"D:\Home"),
        ("HOMEDRIVE", "E:"),
        ("HOMEPATH", r"\h"),
        ("HOME", r"C:\Users\Ann"),
        ("SystemDrive", "F:"),
    ]);

    // The profile folder wins over a %USERPROFILE% that was changed.
    assert_eq!(
        windows_home(Some(r"C:\Users\Ann".into()), all, exists),
        "C:/Users/Ann"
    );
    // A profile folder that is not there falls back to %USERPROFILE%.
    assert_eq!(
        windows_home(Some(r"C:\Gone".into()), all, exists),
        "D:/Home"
    );
    // A %USERPROFILE% that is not there falls back to HOMEDRIVE + HOMEPATH.
    let moved = env(&[
        ("USERPROFILE", r"Z:\nowhere"),
        ("HOMEDRIVE", "E:"),
        ("HOMEPATH", r"\h"),
    ]);
    assert_eq!(windows_home(None, moved, exists), "E:/h");
    // Then %HOME%, then the system drive's root, "c:/" when that is unset.
    assert_eq!(
        windows_home(None, env(&[("HOME", r"D:\Home")]), exists),
        "D:/Home"
    );
    assert_eq!(
        windows_home(None, env(&[("SystemDrive", "F:")]), exists),
        "F:/"
    );
    assert_eq!(windows_home(None, env(&[]), exists), "c:/");
}

#[cfg(windows)]
#[test]
fn home_is_the_user_profile_variable() {
    let profile = std::env::var("USERPROFILE").unwrap().replace('\\', "/");
    assert_eq!(
        caspar_settings::paths::home_path(),
        profile.trim_end_matches('/')
    );
}
