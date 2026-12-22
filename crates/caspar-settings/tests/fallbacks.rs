//! `QSettings("CasparCG", "TemplatePush")` on Linux reads the user's
//! organisation file and the `$XDG_CONFIG_DIRS` files for a key the
//! application file lacks. Expected values are Qt 6.4.2's output for the same
//! files (`HOME`, `XDG_CONFIG_DIRS=sys1:sys2`, a program reading the keys,
//! removing `r` and `a`, and writing `w`).

use caspar_settings::store::FallbackSettings;
use caspar_settings::{Settings, Value};
use std::path::Path;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The search path as Qt builds it from HOME and XDG_CONFIG_DIRS, which only
/// Unix has.
#[cfg(unix)]
fn the_search_path_is_qts(root: &Path, files: &[std::path::PathBuf]) {
    std::env::set_var("HOME", root.join("home"));
    std::env::remove_var("XDG_CONFIG_HOME");
    let dirs = format!(
        "{}:{}",
        root.join("sys1").display(),
        root.join("sys2").display()
    );
    std::env::set_var("XDG_CONFIG_DIRS", &dirs);
    assert_eq!(
        caspar_settings::paths::ini_settings_search_path("CasparCG", "TemplatePush").unwrap(),
        files
    );
}

#[test]
fn keys_come_from_every_file_in_qts_order() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user_app = root.join("home/.config/CasparCG/TemplatePush.conf");
    let user_org = root.join("home/.config/CasparCG.conf");
    write(&user_app, "[General]\na=user-app\nr=user\n");
    write(&user_org, "[General]\na=user-org\nb=user-org\n[g]\nx=1\n");
    write(
        &root.join("sys1/CasparCG/TemplatePush.conf"),
        "[General]\nb=sys1-app\nc=sys1-app\nr=sys1\n",
    );
    write(
        &root.join("sys2/CasparCG.conf"),
        "[General]\nd=sys2-org\nc=sys2-org\n",
    );

    let files = [
        user_app.clone(),
        user_org,
        root.join("sys1/CasparCG/TemplatePush.conf"),
        root.join("sys2/CasparCG/TemplatePush.conf"),
        root.join("sys1/CasparCG.conf"),
        root.join("sys2/CasparCG.conf"),
    ];
    #[cfg(unix)]
    the_search_path_is_qts(root, &files);

    let mut s = Settings::with_backend(Box::new(FallbackSettings::open(files.to_vec()).unwrap()));
    assert_eq!(s.all_keys(), ["a", "b", "c", "d", "g/x", "r"]);
    let value = |s: &Settings, k: &str| {
        s.value(k)
            .map(|v| v.to_qstring())
            .unwrap_or("(none)".into())
    };
    for (key, qt) in [
        ("a", "user-app"),
        ("b", "user-org"),
        ("c", "sys1-app"),
        ("d", "sys2-org"),
        ("r", "user"),
        ("g/x", "1"),
        ("z", "(none)"),
    ] {
        assert_eq!(value(&s, key), qt, "{key}");
    }
    // remove() reaches the first file only: the fallbacks show through.
    s.remove("r");
    s.remove("a");
    assert_eq!(value(&s, "r"), "sys1");
    assert_eq!(value(&s, "a"), "user-org");
    s.set_value("w", Value::from("new"));
    s.sync().unwrap();
    assert_eq!(s.child_groups(), ["g"]);
    assert_eq!(s.child_keys(), ["a", "b", "c", "d", "r", "w"]);
    assert_eq!(s.location(), user_app.to_string_lossy());
    // Qt ends the lines of an INI file as the platform does.
    let end = if cfg!(windows) { "\r\n" } else { "\n" };
    assert_eq!(
        std::fs::read_to_string(&user_app).unwrap(),
        format!("[General]{end}w=new{end}")
    );
}
