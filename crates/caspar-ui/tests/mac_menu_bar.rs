//! Item 280: the macOS global menu bar, built with the real AppKit menus.
//!
//! AppKit menus can only be made on the main thread, so this test has its
//! own `main` (`harness = false` in Cargo.toml). On other systems it does
//! nothing: they keep the in-window menu bar.

#[cfg(target_os = "macos")]
fn main() {
    use caspar_ui::menu::{self, Command};
    use caspar_ui::native_menu::{mac::NativeMenu, native_bar, Inputs};
    use caspar_ui::shortcuts::field::Focus;

    let bar = native_bar(&menu::menu_bar(), caspar_ui::shell::APPLICATION_NAME);
    let mut native = NativeMenu::new(bar, None).expect("the menu bar builds");
    native.install();
    assert_eq!(
        native.titles(),
        [
            "CasparCG Client",
            "File",
            "Edit",
            "View",
            "Library",
            "Rundown",
            "Playout",
            "Other",
            "Help"
        ]
    );

    let frame = |native: &mut NativeMenu, focus: Focus, modal: bool, save: bool| {
        native.sync(
            &Inputs {
                enabled: &|c, e| if c == Command::Save { save } else { e },
                checked: &|c| c == Command::CompactView,
                label: &|_, l| l.to_string(),
                focus,
                modal,
            },
            &["/shows/a.xml".to_string()],
        );
    };
    frame(&mut native, Focus::Other, false, true);
    assert_eq!(
        native.entry(Command::Quit),
        Some(("Quit CasparCG Client".to_string(), true, true))
    );
    assert_eq!(
        native.entry(Command::Settings),
        Some(("Preferences...".to_string(), true, true))
    );
    assert_eq!(
        native.entry(Command::About),
        Some(("About CasparCG Client".to_string(), true, false))
    );
    assert_eq!(native.entry(Command::Undo).map(|e| e.2), Some(true));

    // Enabling follows the window, and a field keeps Cmd+Z.
    frame(&mut native, Focus::LineEdit, false, false);
    assert_eq!(native.entry(Command::Save).map(|e| e.1), Some(false));
    assert_eq!(native.entry(Command::Undo).map(|e| e.2), Some(false));
    assert_eq!(native.entry(Command::Save).map(|e| e.2), Some(true));

    // A dialog greys everything.
    frame(&mut native, Focus::Other, true, true);
    assert_eq!(native.entry(Command::Quit).map(|e| e.1), Some(false));
    frame(&mut native, Focus::Other, false, true);
    assert_eq!(native.entry(Command::Quit).map(|e| e.1), Some(true));
    assert!(native.fired().is_empty());
    println!("mac_menu_bar: ok");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
