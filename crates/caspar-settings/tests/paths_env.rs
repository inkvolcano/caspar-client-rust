//! Home and config folders from the environment, as Qt finds them on Linux.
//! One test in its own binary because it changes the environment. Added by
//! mutation testing (item 365).

#![cfg(all(unix, not(target_os = "macos")))]

use caspar_settings::paths::{home_path, ini_settings_path};

#[test]
fn home_and_config_folders_follow_the_environment() {
    let set = |k: &str, v: Option<&str>| match v {
        Some(v) => std::env::set_var(k, v),
        None => std::env::remove_var(k),
    };
    set("XDG_CONFIG_HOME", None);
    set("HOME", Some("/home/op/"));
    assert_eq!(home_path(), "/home/op");
    set("HOME", Some("/home/op"));
    assert_eq!(home_path(), "/home/op");
    set("HOME", Some("/"));
    assert_eq!(home_path(), "/");
    set("HOME", Some(""));
    assert_eq!(home_path(), "/");
    set("HOME", None);
    assert_eq!(home_path(), "/");

    set("HOME", Some("/home/op"));
    let path = |org, app| ini_settings_path(org, app).map(|p| p.to_string_lossy().into_owned());
    assert_eq!(
        path("CasparCG", "TemplatePush").as_deref(),
        Some("/home/op/.config/CasparCG/TemplatePush.conf")
    );
    set("XDG_CONFIG_HOME", Some("/etc/xdg-op"));
    assert_eq!(
        path("CasparCG", "TemplatePush").as_deref(),
        Some("/etc/xdg-op/CasparCG/TemplatePush.conf")
    );
    // a relative XDG_CONFIG_HOME is ignored outside macOS
    set("XDG_CONFIG_HOME", Some("rel"));
    assert_eq!(
        path("CasparCG", "TemplatePush").as_deref(),
        Some("/home/op/.config/CasparCG/TemplatePush.conf")
    );
    set("XDG_CONFIG_HOME", None);
}
