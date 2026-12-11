//! Every shortcut in `SHORTCUTS.md`, pressed as real keys in the real window.
//!
//! The shortcut rules have their own tests and a Qt oracle
//! (`shortcuts::*`, `tests/shortcuts_oracle.rs`), and the menu sweep checks
//! that every command has a handler. Neither presses a key in the window, so
//! neither would notice the window asking the keyboard in the wrong
//! situation (a dialog open, a text field focused), a key reaching both a
//! shortcut and a widget, or a shortcut whose action the window never runs.
//! This drives [`CasparApp`] as eframe does: `egui::Event::Key` presses and
//! releases, modifier keys going down and up around them, the window
//! focused, on a real database and a rundown opened from a file.
//!
//! - [`every_window_shortcut_from_every_panel`] presses each window and
//!   application shortcut with the focus in each panel and checks what the
//!   keyboard ran ([`KeyRecording::RecordOnly`]: recorded, not run, so a
//!   shortcut cannot change what the next one finds). In a text field the
//!   field keeps its own editing keys (`shortcuts::field`, checked against
//!   real Qt widgets); everywhere else every shortcut must run.
//! - The other tests let the keys run and check what they did: tabs,
//!   search, split view, playout on a fake server, banks, the toggles, the
//!   rundown tree's own keys, undo, the panic clear, dialogs.
//! - [`every_row_of_shortcuts_md_is_pressed`] fails when `SHORTCUTS.md` has a
//!   row this file does not press (or presses a row that is gone).

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use caspar_rundown::{ItemId, RundownCommand};
use caspar_ui::menu::Command;
use caspar_ui::shortcuts::field::{self, Focus};
use caspar_ui::shortcuts::keys::{KeySequence, Mods};
use caspar_ui::shortcuts::Action;
use caspar_ui::KeyRecording;
use eframe::egui::{Event, ImeEvent, Key, Modifiers};

use harness::Window;

/// Five movies and a template with two rows of data, on the server "fake"
/// (channel 1, layer 10).
const RUNDOWN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<items>
    <allowremotetriggering>false</allowremotetriggering>
    <item><type>MOVIE</type><devicename>fake</devicename><label>One</label><name>AMB</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
    <item><type>MOVIE</type><devicename>fake</devicename><label>Two</label><name>CG1080I50</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
    <item><type>MOVIE</type><devicename>fake</devicename><label>Three</label><name>GO1080P25</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
    <item><type>MOVIE</type><devicename>fake</devicename><label>Four</label><name>SPLIT</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
    <item><type>TEMPLATE</type><devicename>fake</devicename><label>Five</label><name>LOWER</name><channel>1</channel><videolayer>20</videolayer><delay>0</delay><duration>0</duration><flashlayer>1</flashlayer><invoke></invoke><usestoreddata>false</usestoreddata><useuppercasedata>false</useuppercasedata><triggeronnext>false</triggeronnext><sendasjson>false</sendasjson><templatedata><componentdata><id>f0</id><value>first</value></componentdata><componentdata><id>f1</id><value>second</value></componentdata></templatedata></item>
</items>
"#;

// ---------------------------------------------------------------------------
// What each row of SHORTCUTS.md is, and where it is pressed.

/// How a row of `SHORTCUTS.md` is checked.
#[derive(Clone, Copy, Debug)]
enum Check {
    /// A window or application shortcut: pressed from every panel by
    /// [`every_window_shortcut_from_every_panel`], must run this action
    /// (and the named test checks what it does, where one does).
    Runs(&'static str, Action),
    /// A menu entry that is switched off until something enables it: the
    /// key must run nothing.
    Off(&'static str, Action),
    /// Checked by this test only.
    Test(&'static str),
}

/// The tests [`Check::Test`] may name.
const TESTS: [&str; 18] = [
    "library_preset_delete_key",
    "simple_mode_arrow_keys",
    "key_value_dialog_enter",
    "open_from_repository_return",
    "name_fields_take_no_commas_or_colons",
    "play_now_has_no_key",
    "panic_clear_needs_two_escapes",
    "search_keys",
    "split_view_keys",
    "rundown_tree_keys",
    "rundown_clipboard_keys",
    "rundown_group_keys",
    "insert_in_a_file_rundown_does_nothing",
    "inspector_data_table_keys",
    "inspector_field_undo",
    "rundown_tab_keys_cycle_the_tabs",
    "bank_and_toggle_keys",
    "playout_keys_reach_the_server",
];

/// Every row of `SHORTCUTS.md` (Where, Keys) and how it is checked here.
fn rows() -> Vec<(&'static str, &'static str, Check)> {
    use Action::{AssignBank, Command as C};
    use Check::*;
    use Command::*;
    let mut rows = vec![
        ("Main window", "Ctrl+N", Runs("Ctrl+N", C(NewRundown))),
        ("Main window", "Ctrl+O", Runs("Ctrl+O", C(OpenRundown))),
        (
            "Main window",
            "Ctrl+Shift+O",
            Runs("Ctrl+Shift+O", C(OpenRundownFromRepository)),
        ),
        ("Main window", "Ctrl+S", Runs("Ctrl+S", C(Save))),
        (
            "Main window",
            "Ctrl+Shift+S",
            Runs("Ctrl+Shift+S", C(SaveAs)),
        ),
        ("Main window", "Ctrl+Z", Runs("Ctrl+Z", C(Undo))),
        ("Main window", "Ctrl+Y", Runs("Ctrl+Y", C(Redo))),
        (
            "Main window",
            "Ctrl+Shift+F",
            Runs("Ctrl+Shift+F", C(FindAndReplace)),
        ),
        ("Main window", "Ctrl+,", Runs("Ctrl+,", C(Settings))),
        (
            "Main window",
            "Ctrl+\\",
            Runs("Ctrl+\\", C(SplitHorizontal)),
        ),
        (
            "Main window",
            "Ctrl+Shift+\\",
            Runs("Ctrl+Shift+\\", C(SplitVertical)),
        ),
        ("Main window", "Ctrl+R", Runs("Ctrl+R", C(RefreshLibrary))),
        (
            "Main window",
            "Shift+C",
            Runs("Shift+C", C(CopyItemProperties)),
        ),
        (
            "Main window",
            "Shift+V",
            Runs("Shift+V", C(PasteItemProperties)),
        ),
        ("Main window", "Ctrl+Home", Runs("Ctrl+Home", C(GoToTop))),
        ("Main window", "Ctrl+End", Runs("Ctrl+End", C(GoToBottom))),
        ("Main window", "Ins", Off("Ins", C(InsertRepositoryChanges))),
        ("Main window", "Ctrl+L", Runs("Ctrl+L", C(ReloadRundown))),
        ("Main window", "Ctrl+W", Runs("Ctrl+W", C(CloseRundown))),
        ("Main window", "Ctrl+H", Off("Ctrl+H", C(ViewHelp))),
        ("Main window", "F1", Runs("F1", C(Stop))),
        ("Main window", "F2", Runs("F2", C(Play))),
        ("Main window", "(none)", Test("play_now_has_no_key")),
        ("Main window", "F3", Runs("F3", C(Load))),
        ("Main window", "F4", Runs("F4", C(PauseResume))),
        ("Main window", "F5", Runs("F5", C(Next))),
        ("Main window", "F6", Runs("F6", C(Update))),
        ("Main window", "F7", Runs("F7", C(Invoke))),
        ("Main window", "F8", Runs("F8", C(Preview))),
        ("Main window", "F10", Runs("F10", C(Clear))),
        ("Main window", "F11", Runs("F11", C(ClearVideoLayer))),
        ("Main window", "F12", Runs("F12", C(ClearChannel))),
        ("Any window", "Ctrl+P", Runs("Ctrl+P", C(TogglePreviewMode))),
        (
            "Any window",
            "Ctrl+Shift+N",
            Runs("Ctrl+Shift+N", C(ToggleAutostepMode)),
        ),
        (
            "Any window",
            "Esc, Esc",
            Test("panic_clear_needs_two_escapes"),
        ),
        (
            "Any window",
            "Ctrl+]",
            Runs("Ctrl+]", Action::NextRundownTab),
        ),
        (
            "Any window",
            "Ctrl+[",
            Runs("Ctrl+[", Action::PreviousRundownTab),
        ),
        ("Main window", "Ctrl+F", Runs("Ctrl+F", Action::ShowSearch)),
        ("Rundown search", "Esc", Test("search_keys")),
        ("Rundown search", "Return", Test("search_keys")),
        (
            "Split view",
            "Left, Left / Right, Right",
            Test("split_view_keys"),
        ),
        ("Rundown", "Del", Test("rundown_tree_keys")),
        ("Rundown", "Ctrl+X", Test("rundown_clipboard_keys")),
        ("Rundown", "Ctrl+C", Test("rundown_clipboard_keys")),
        ("Rundown", "Ctrl+V", Test("rundown_clipboard_keys")),
        ("Rundown", "Ctrl+Shift+V", Test("rundown_clipboard_keys")),
        ("Rundown", "Ctrl+D", Test("rundown_tree_keys")),
        ("Rundown", "Ctrl+Shift+D", Test("rundown_tree_keys")),
        ("Rundown", "Ctrl+G", Test("rundown_group_keys")),
        ("Rundown", "Ctrl+U", Test("rundown_group_keys")),
        ("Rundown", "Ctrl+Up / Ctrl+Down", Test("rundown_tree_keys")),
        (
            "Rundown",
            "Ctrl+Left / Ctrl+Right",
            Test("rundown_group_keys"),
        ),
        ("Rundown", "Left / Right", Test("rundown_group_keys")),
        (
            "Rundown",
            "Ins",
            Test("insert_in_a_file_rundown_does_nothing"),
        ),
        (
            "Inspector data table",
            "Return / Enter",
            Test("inspector_data_table_keys"),
        ),
        (
            "Inspector data table",
            "Shift+Return",
            Test("inspector_data_table_keys"),
        ),
        (
            "Inspector data table",
            "Del",
            Test("inspector_data_table_keys"),
        ),
        (
            "Inspector data table",
            "Ctrl+D",
            Test("inspector_data_table_keys"),
        ),
        (
            "Inspector data table",
            "Ctrl+C / Ctrl+V",
            Test("inspector_data_table_keys"),
        ),
        (
            "Inspector field",
            "Ctrl+Z / Ctrl+Y",
            Test("inspector_field_undo"),
        ),
        ("Library presets", "Del", Test("library_preset_delete_key")),
        ("Simple Mode", "Arrows", Test("simple_mode_arrow_keys")),
        (
            "Key / value dialog",
            "Enter (keypad)",
            Test("key_value_dialog_enter"),
        ),
        (
            "Open from repository",
            "Return / Enter",
            Test("open_from_repository_return"),
        ),
        (
            "Server / OSC output name",
            ", and :",
            Test("name_fields_take_no_commas_or_colons"),
        ),
    ];
    for n in 1..=9u8 {
        let keys: &'static str = Box::leak(format!("Ctrl+{n}").into_boxed_str());
        rows.push(("Main window", keys, Runs(keys, AssignBank(n))));
    }
    rows
}

#[test]
fn every_row_of_shortcuts_md_is_pressed() {
    let md = include_str!("../SHORTCUTS.md");
    let in_md: BTreeSet<(String, String)> = md
        .lines()
        .filter(|l| l.starts_with("| ") && !l.starts_with("| Where") && !l.starts_with("|---"))
        .map(|l| {
            let cells: Vec<&str> = l.split(" | ").collect();
            (
                cells[0].trim_start_matches("| ").to_string(),
                cells[1].to_string(),
            )
        })
        .collect();
    let here: BTreeSet<(String, String)> = rows()
        .iter()
        .map(|(w, k, _)| (w.to_string(), k.to_string()))
        .collect();
    for (place, keys, check) in rows() {
        if let Check::Test(name) = check {
            assert!(TESTS.contains(&name), "{place} {keys}: no test {name}");
        }
    }
    let missing: Vec<_> = in_md.difference(&here).collect();
    let gone: Vec<_> = here.difference(&in_md).collect();
    assert!(
        missing.is_empty() && gone.is_empty(),
        "SHORTCUTS.md rows not pressed here: {missing:?}\nrows here no longer in SHORTCUTS.md: {gone:?}"
    );
}

/// Play Now has no key by default (`HotkeyPlayNow` is empty), so nothing
/// to press; with one set, it runs like the others.
#[test]
fn play_now_has_no_key() {
    let row = caspar_ui::shortcuts::hotkeys::ROWS
        .iter()
        .find(|r| r.action == Action::Command(Command::PlayNow))
        .unwrap();
    assert_eq!(row.default_key, "");
    let mut w = Window::open(RUNDOWN, &[("HotkeyPlayNow", "F9")]);
    w.app.record_keys(KeyRecording::RecordOnly);
    w.press("F9");
    assert_eq!(w.ran(), [Action::Command(Command::PlayNow)]);
}

/// A plain-letter hotkey with the Library's tree focused runs the hotkey
/// and does not also type ahead in the tree: Qt's shortcut map eats the
/// press before the view's `keyboardSearch` sees it. eframe sends the key
/// and then its text for one press.
#[test]
fn a_letter_hotkey_does_not_type_ahead_in_the_library() {
    let mut w = Window::open(RUNDOWN, &[("HotkeyPlayNow", "A")]);
    Place::LibraryTree.focus(&mut w);
    w.frames(2);
    let before = w.app.hosted().library.current_row();
    assert!(before.is_some(), "the click made a row current");
    w.app.record_keys(KeyRecording::RecordOnly);
    let down = Event::Key {
        key: Key::A,
        physical_key: Some(Key::A),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    w.frame_with(vec![down, Event::Text("a".into())]);
    w.frames(2);
    assert_eq!(w.ran(), [Action::Command(Command::PlayNow)]);
    assert_eq!(
        w.app.hosted().library.current_row(),
        before,
        "the hotkey's letter moved the Library's current row"
    );
    // Without the hotkey the tree types ahead (to Template).
    w.frame_with(vec![Event::Text("t".into())]);
    w.frames(2);
    assert_ne!(
        w.app.hosted().library.current_row(),
        before,
        "type-ahead works"
    );
}

// ---------------------------------------------------------------------------
// Every window shortcut, from every panel.

/// A place the focus can be, reached by clicking there.
#[derive(Clone, Copy, Debug)]
enum Place {
    /// A row of the rundown (the tree has the focus).
    RundownRow,
    /// The rundown's "Find in all rundowns..." field.
    RundownSearch,
    /// The Library's filter field.
    LibraryFilter,
    /// A category of the Library's tree.
    LibraryTree,
    /// The Inspector's Label field.
    InspectorLabel,
    /// A Trigger Banks button.
    TriggerBank,
    /// The clock: nothing takes the focus there.
    Clock,
}

/// The Inspector's field is last: a key the window leaves to a field can
/// edit the item there (egui's Ctrl+H is Backspace), and that edit is an
/// undo step that switches Redo off for the places after it.
const PLACES: [Place; 7] = [
    Place::RundownRow,
    Place::RundownSearch,
    Place::LibraryFilter,
    Place::LibraryTree,
    Place::TriggerBank,
    Place::Clock,
    Place::InspectorLabel,
];

impl Place {
    /// Clicks there and says whether a text field now has the keys.
    fn focus(self, w: &mut Window) -> Focus {
        match self {
            Place::RundownRow => w.click_text("Two", |r| r.min.x < 1100.0),
            Place::RundownSearch => w.click_text("Find in all rundowns...", |_| true),
            Place::LibraryFilter => w.click_text("Filter the Library", |_| true),
            Place::LibraryTree => w.click_text("Video", |r| r.min.x < 300.0),
            Place::InspectorLabel => {
                w.click_text("Two", |r| r.min.x < 1100.0);
                w.click_inspector_label();
            }
            Place::TriggerBank => w.click_text("B1", |_| true),
            Place::Clock => w.click_text("UTC", |_| true),
        }
        let focus = if w.ctx().text_edit_focused() {
            Focus::LineEdit
        } else {
            Focus::Other
        };
        let expected = match self {
            Place::RundownSearch | Place::LibraryFilter | Place::InspectorLabel => Focus::LineEdit,
            _ => Focus::Other,
        };
        assert_eq!(
            focus,
            expected,
            "{self:?}: the click left the focus on {:?}",
            w.ctx().memory(|m| m.focused())
        );
        focus
    }
}

#[test]
fn every_window_shortcut_from_every_panel() {
    let mut w = Window::open(RUNDOWN, &[]);
    // Something to undo and something to redo, so Edit > Undo and Redo are
    // switched on: disable "Two", enable it again, undo that.
    w.app.record_keys(KeyRecording::Record);
    w.click_text("Two", |r| r.min.x < 1100.0);
    w.press("Ctrl+D");
    w.press("Ctrl+D");
    w.press("Ctrl+Z");
    assert_eq!(w.ran(), [Action::Command(Command::Undo)]);

    w.app.record_keys(KeyRecording::RecordOnly);
    let mut failures = Vec::new();
    for place in PLACES {
        let focus = place.focus(&mut w);
        for (_, _, check) in rows() {
            let (keys, action, on) = match check {
                Check::Runs(keys, action) => (keys, action, true),
                Check::Off(keys, action) => (keys, action, false),
                Check::Test(_) => continue,
            };
            let combo = KeySequence::from_portable(keys).keys[0];
            let kept_by_field = field::claims(focus, combo);
            let expected: Vec<Action> = if on && !kept_by_field {
                vec![action]
            } else {
                vec![]
            };
            w.press(keys);
            let ran = w.ran();
            if ran != expected {
                failures.push(format!(
                    "{place:?} {keys}: ran {ran:?}, expected {expected:?}"
                ));
            }
            // The playout keys go to the preview channel with Shift held:
            // the same action, with Shift in the modifiers it ran with.
            if keys.starts_with('F') && on {
                w.press(&format!("Shift+{keys}"));
                let ran = w.app.take_key_actions();
                if ran != [(action, Mods::SHIFT)] {
                    failures.push(format!("{place:?} Shift+{keys}: ran {ran:?}"));
                }
            }
        }
        // The focus stayed where the click put it.
        assert_eq!(
            w.ctx().text_edit_focused(),
            focus == Focus::LineEdit,
            "{place:?}: a shortcut moved the focus"
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// With a dialog up, no shortcut of the main window runs, not even the
/// application shortcuts (the two toggles, the rundown tab keys and the
/// panic clear): the original `exec()`s its dialogs, and Qt's
/// `tryModalHelper` refuses every shortcut of a window a modal dialog
/// shadows.
#[test]
fn a_dialog_stops_the_window_shortcuts() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.app.record_keys(KeyRecording::Record);
    w.press("Ctrl+,");
    w.frames(3);
    assert_eq!(w.ran(), [Action::Command(Command::Settings)]);
    assert!(w.shows("Settings"), "Ctrl+, opened Settings");
    w.app.record_keys(KeyRecording::RecordOnly);
    w.press("F2");
    w.press("Ctrl+N");
    w.press("Ctrl+P");
    w.press("Ctrl+]");
    assert_eq!(w.ran(), [], "with Settings open");
}

/// Item 428: Show in Check Before Going Live selects the row and gives the
/// keys back to the main window (`activateWindow()`), so F2 plays at once;
/// while the check has the keys, F2 does nothing.
#[test]
fn readiness_show_gives_the_keys_back() {
    // The server "fake" is known and its Library holds none of the rows'
    // clips, so the check lists them as missing, each with its row.
    let mut w = Window::open_with(RUNDOWN, &[], |db| {
        db.insert_device(&caspar_db::DeviceModel::new(
            0,
            "fake",
            "127.0.0.1",
            1,
            "",
            "",
            "",
            "",
            "No",
            1,
            "1080i5000",
            0,
            0,
        ))
        .expect("the server row");
        db.update_library_media(
            "127.0.0.1",
            &[],
            &[caspar_db::LibraryModel::new(
                0, "OTHER", "OTHER", "fake", "MOVIE", 0, "",
            )],
        );
    });
    w.app.queue_command(Command::CheckBeforeGoingLive);
    w.frames(3);
    assert!(w.shows("Show"), "the check is open");
    // The finding about "Two" (its server is not there), in the check's
    // list: the window is painted last.
    w.click_text("Two", |_| true);
    w.app.record_keys(KeyRecording::RecordOnly);
    w.press("F2");
    assert_eq!(w.ran(), [], "the check has the keys");
    w.click_text("Show", |_| true);
    w.frames(2);
    w.press("F2");
    assert!(!w.ran().is_empty(), "after Show, F2 reaches the window");
}

/// Item 358: like Qt's menu bar, Alt on its own lights File, Down opens it
/// with its first entry current and Return runs it; Esc backs out.
#[cfg(not(target_os = "macos"))]
#[test]
fn alt_opens_the_menu_bar_without_a_mouse() {
    // An entry only the File menu paints.
    const FILE_ENTRY: &str = "Open Rundown from repository...";
    let mut w = Window::open(RUNDOWN, &[]);
    w.frames(3);
    let tabs = w.app.hosted().rundown.model.tab_ids().len();
    // Alt, Down, Esc, Esc: nothing ran, the menu is gone.
    w.tap_alt();
    w.key(Key::ArrowDown);
    assert!(w.shows(FILE_ENTRY), "Alt, Down opened File");
    w.key(Key::Escape);
    w.key(Key::Escape);
    assert!(!w.shows(FILE_ENTRY), "Esc, Esc closed it");
    assert_eq!(w.app.hosted().rundown.model.tab_ids().len(), tabs);
    // Alt, Down, Return: File > New Rundown.
    w.tap_alt();
    w.key(Key::ArrowDown);
    w.key(Key::Enter);
    w.frames(2);
    assert!(!w.shows(FILE_ENTRY), "the menu closed");
    assert_eq!(
        w.app.hosted().rundown.model.tab_ids().len(),
        tabs + 1,
        "Return ran New Rundown"
    );
    // Alt, Right, Down: Edit is open, not File.
    w.tap_alt();
    w.key(Key::ArrowRight);
    w.key(Key::ArrowDown);
    assert!(!w.shows(FILE_ENTRY));
    w.key(Key::Escape);
    w.key(Key::Escape);
}

/// Item 423: the Menu key opens the focused widget's context menu as Qt
/// does: the rundown row menu, Esc closing it with the keys back on the
/// tree; a text field's standard menu, whose letters run an entry and which
/// leaves out the key of an entry a window shortcut uses (Undo, Ctrl+Z, once
/// the rundown can undo). On Windows Shift+F10 does the same, and is not F10.
#[cfg(not(target_os = "macos"))]
#[test]
fn context_menus_from_the_keyboard() {
    use caspar_common::context_key::{set_platform, Platform};
    // An entry only the row menu paints.
    const ROW_ENTRY: &str = "Copy Properties";
    let mut w = Window::open(RUNDOWN, &[]);
    w.frames(3);
    w.click_text("Two", |r| r.min.x < 1100.0);
    assert!(!w.shows(ROW_ENTRY));
    w.key(Key::Menu);
    assert!(w.shows(ROW_ENTRY), "Menu opened the row menu");
    w.key(Key::Escape);
    assert!(!w.shows(ROW_ENTRY), "Esc closed it");
    assert_eq!(w.ran(), [], "the menu's keys ran no shortcut");
    w.press("Ctrl+D");
    assert!(w.disabled("Two"), "the tree has the keys again");

    // Shift+F10 on Windows: with the default Preview Modifier (Shift) it is
    // Clear on the preview channel, a shortcut, so Qt keeps it from Windows
    // and no menu opens (`QWindowsKeyMapper` asks
    // `hasShortcutForKeySequence`).
    set_platform(w.ctx(), Platform::Windows);
    w.press("Shift+F10");
    assert!(!w.shows(ROW_ENTRY), "Shift+F10 is the preview Clear");
    set_platform(w.ctx(), Platform::Linux);

    // A text field: Qt's standard menu at the cursor.
    w.click_text("Filter the Library", |_| true);
    w.type_text("abc");
    w.frames(2);
    w.key(Key::Menu);
    for entry in [
        "Undo",
        "Redo",
        "Cut",
        "Copy",
        "Paste",
        "Delete",
        "Select All",
    ] {
        assert!(w.shows(entry), "{entry} in the field's menu");
    }
    // Ctrl+D above left the rundown something to undo: Edit > Undo (Ctrl+Z)
    // is enabled, so the field's Undo shows no key (`ACCEL_KEY`).
    assert!(!w.shows("Ctrl+Z"), "Undo's key is the window's");
    assert!(w.shows("Ctrl+A"));
    // Up: the last entry, Select All; Return runs it.
    w.key(Key::ArrowUp);
    w.key(Key::Enter);
    w.frames(2);
    assert!(!w.shows("Select All"), "the menu closed");
    // `t`, Cut's mnemonic, cuts the selection at once.
    w.key(Key::Menu);
    assert!(w.shows("Cut"));
    w.type_text("t");
    w.frames(3);
    assert!(!w.shows("Cut"), "the menu closed");
    assert!(!w.shows("abc"), "the text was cut");
    assert!(w.ctx().text_edit_focused(), "the field has the keys again");
}

/// Item 423 review: the text menu's entries are calls on the field in Qt
/// (`QLineEdit::selectAll()`), not keys: the Ctrl in the Ctrl+A the Rust menu
/// gives the field must not hold the preview modifier (Ctrl here), or the
/// next Shotbox/OSC play would go to the preview channel.
#[test]
fn text_menu_entries_hold_no_preview_modifier() {
    let mut w = Window::open(RUNDOWN, &[("PreviewModifier", "Ctrl")]);
    w.frames(3);
    caspar_common::context_key::set_platform(w.ctx(), caspar_common::context_key::Platform::Linux);
    w.click_text("Filter the Library", |_| true);
    w.type_text("abc");
    w.frames(2);
    w.key(Key::Menu);
    assert!(w.shows("Select All"));
    // Up: Select All; Return gives the field Ctrl+A.
    w.key(Key::ArrowUp);
    w.key(Key::Enter);
    w.frames(3);
    assert!(!w.shows("Select All"), "the menu closed");
    assert!(
        !w.app.shell().preview_modifier_held,
        "the menu's Ctrl+A is no Ctrl held"
    );
    assert!(!w.app.shell().preview_redirect());
}

/// Item 423: with another Preview Modifier, Shift+F10 is no shortcut, and
/// on Windows it opens the focused widget's context menu instead of being
/// a key (Windows' `WM_CONTEXTMENU`); elsewhere it stays a plain key.
#[test]
fn shift_f10_opens_the_menu_on_windows_when_no_shortcut_has_it() {
    use caspar_common::context_key::{set_platform, Platform};
    const ROW_ENTRY: &str = "Copy Properties";
    let mut w = Window::open(RUNDOWN, &[("PreviewModifier", "Ctrl")]);
    w.frames(3);
    w.click_text("Two", |r| r.min.x < 1100.0);
    set_platform(w.ctx(), Platform::Linux);
    w.press("Shift+F10");
    assert!(!w.shows(ROW_ENTRY), "a plain key on Linux");
    set_platform(w.ctx(), Platform::Windows);
    w.press("Shift+F10");
    assert!(w.shows(ROW_ENTRY), "Shift+F10 opened the row menu");
    let ran = format!("{:?}", w.ran());
    assert!(!ran.contains("Clear"), "Shift+F10 is no F10: {ran}");
    w.key(Key::Escape);
    assert!(!w.shows(ROW_ENTRY));
}

/// A letter with the bar highlighted (Alt tapped) leaves the bar and is not
/// delivered (QMenuBar; the C++ titles have no mnemonics): its text does not
/// type ahead in the Library tree the focus goes back to.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_letter_after_alt_reaches_nothing() {
    let mut w = Window::open(RUNDOWN, &[]);
    Place::LibraryTree.focus(&mut w);
    w.frames(2);
    let before = w.app.hosted().library.current_row();
    assert!(before.is_some(), "the click made a row current");
    w.tap_alt();
    w.frames(1);
    let down = Event::Key {
        key: Key::F,
        physical_key: Some(Key::F),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    w.frame_with(vec![down, Event::Text("f".into())]);
    w.frames(2);
    assert_eq!(
        w.app.hosted().library.current_row(),
        before,
        "the letter typed ahead in the Library"
    );
    // The tree has the keys again: the next letter types ahead.
    w.frame_with(vec![Event::Text("t".into())]);
    w.frames(2);
    assert_ne!(
        w.app.hosted().library.current_row(),
        before,
        "focus came back"
    );
}

/// F2 with the bar lit (Alt brushed by mistake) still plays: QMenuBar's
/// ShortcutOverride takes only Esc, so the window shortcut fires.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_hotkey_after_alt_still_runs() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.frames(3);
    w.tap_alt();
    w.frames(1);
    assert_ne!(
        w.app.menu_mode(),
        caspar_ui::menu_keys::Mode::Off,
        "Alt lit the bar"
    );
    w.app.record_keys(KeyRecording::RecordOnly);
    w.press("F2");
    assert_eq!(w.ran(), [Action::Command(Command::Play)]);
    assert_eq!(w.app.menu_mode(), caspar_ui::menu_keys::Mode::Off);
}

/// Alt in Find and Replace (a window of its own in Qt) does not light the
/// main window's menu bar.
#[cfg(not(target_os = "macos"))]
#[test]
fn alt_in_a_modeless_dialog_leaves_the_menu_bar_alone() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.frames(3);
    w.press("Ctrl+Shift+F");
    w.frames(3);
    assert!(w.shows("Find and Replace"), "Ctrl+Shift+F opened it");
    w.click_text("Find and Replace", |_| true);
    w.frames(2);
    w.tap_alt();
    w.frames(1);
    assert_eq!(w.app.menu_mode(), caspar_ui::menu_keys::Mode::Off);
}

// ---------------------------------------------------------------------------
// What the keys do, run for real.

#[test]
fn rundown_tab_keys_cycle_the_tabs() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.press("Ctrl+N");
    w.frames(2);
    let tabs = w.app.hosted().rundown.model.tab_ids();
    assert!(tabs.len() >= 2, "tabs: {tabs:?}");
    let start = w.active_tab();
    w.press("Ctrl+]");
    let next = w.active_tab();
    assert_ne!(next, start, "Ctrl+] moved to the next tab");
    w.press("Ctrl+[");
    assert_eq!(w.active_tab(), start, "Ctrl+[ came back");
    // From a text field too (an application shortcut no field keeps).
    w.click_text("Filter the Library", |_| true);
    assert!(w.ctx().text_edit_focused());
    w.press("Ctrl+]");
    assert_eq!(w.active_tab(), next, "Ctrl+] from the Library's filter");
    // QStackedLayout moves the focus only when it was on the old page: the
    // filter keeps it (deep review of #436).
    w.frames(2);
    assert!(
        w.ctx().text_edit_focused(),
        "the Library's filter kept the focus"
    );
}

#[test]
fn search_keys() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("One", |r| r.min.x < 1100.0);
    w.press("Ctrl+F");
    assert_eq!(
        w.ctx().memory(|m| m.focused()),
        Some(caspar_panel_rundown::panel::search_field_id()),
        "Ctrl+F focused the search field"
    );
    w.type_text("Three");
    w.press("Return");
    w.frames(2);
    assert_eq!(
        w.current_label().as_deref(),
        Some("Three"),
        "Return found it"
    );
    w.press("Esc");
    w.frames(1);
    assert!(
        !w.ctx().text_edit_focused(),
        "Esc left the search field (focus on {:?})",
        w.ctx().memory(|m| m.focused())
    );
    // `hideSearch`: the tree of the tab in front has the keys, not nothing.
    // By id: an `Id`'s Debug text names its salt only in debug builds.
    let front = w.active_tab().expect("a tab in front");
    let tree =
        caspar_panel_rundown::panel::tree_focus_id(caspar_panel_rundown::model::TabId(front.0));
    assert_eq!(
        w.ctx().memory(|m| m.focused()),
        Some(tree),
        "Esc focused the tree"
    );
}

#[test]
fn split_view_keys() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("One", |r| r.min.x < 1100.0);
    w.press("Ctrl+\\");
    w.frames(2);
    {
        let model = &w.app.hosted().rundown.model;
        assert_eq!(
            model.workspace().split(),
            Some(caspar_rundown_tabs::Orientation::Horizontal),
            "Ctrl+\\ split the rundown side by side"
        );
    }
    let before = w.app.hosted().rundown.model.workspace().focused_pane();
    w.press("Left");
    w.press("Left");
    w.frames(1);
    let after = w.app.hosted().rundown.model.workspace().focused_pane();
    assert_ne!(after, before, "Left, Left moved to the other pane");
    w.press("Right");
    w.press("Right");
    w.frames(1);
    assert_eq!(
        w.app.hosted().rundown.model.workspace().focused_pane(),
        before,
        "Right, Right came back"
    );
    w.press("Ctrl+Shift+\\");
    w.frames(2);
    assert_eq!(
        w.app.hosted().rundown.model.workspace().split(),
        Some(caspar_rundown_tabs::Orientation::Vertical),
        "Ctrl+Shift+\\ split it one above the other"
    );
}

#[test]
fn rundown_tree_keys() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("Two", |r| r.min.x < 1100.0);
    assert_eq!(w.labels(), ["One", "Two", "Three", "Four", "Five"]);

    w.press("Ctrl+D");
    assert!(w.disabled("Two"), "Ctrl+D disabled Two");
    w.press("Ctrl+D");
    assert!(!w.disabled("Two"), "Ctrl+D enabled it again");

    w.press("Ctrl+Down");
    assert_eq!(
        w.labels(),
        ["One", "Three", "Two", "Four", "Five"],
        "Ctrl+Down"
    );
    w.press("Ctrl+Up");
    w.press("Ctrl+Up");
    assert_eq!(
        w.labels(),
        ["Two", "One", "Three", "Four", "Five"],
        "Ctrl+Up x2"
    );

    w.press("Ctrl+Shift+D");
    assert_eq!(
        w.labels(),
        ["Two", "Two", "One", "Three", "Four", "Five"],
        "Ctrl+Shift+D duplicated"
    );
    w.press("Del");
    w.frames(2);
    assert_eq!(
        w.labels(),
        ["Two", "One", "Three", "Four", "Five"],
        "Del removed one"
    );
    w.press("Ctrl+Z");
    w.frames(1);
    assert_eq!(
        w.labels(),
        ["Two", "Two", "One", "Three", "Four", "Five"],
        "Ctrl+Z brought it back"
    );
    w.press("Ctrl+Y");
    w.frames(1);
    assert_eq!(
        w.labels(),
        ["Two", "One", "Three", "Four", "Five"],
        "Ctrl+Y removed it again"
    );

    // The window's own: Go to Top / Bottom.
    w.press("Ctrl+End");
    assert_eq!(w.current_label().as_deref(), Some("Five"), "Ctrl+End");
    w.press("Ctrl+Home");
    assert_eq!(w.current_label().as_deref(), Some("Two"), "Ctrl+Home");
}

#[test]
fn rundown_group_keys() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("Two", |r| r.min.x < 1100.0);
    w.press("Ctrl+G");
    w.frames(1);
    let group = w.find("Two").and_then(|id| w.parent(id));
    let group = group.expect("Ctrl+G put Two in a group");
    // Three into the group above it, then out again.
    w.select("Three");
    w.press("Ctrl+Right");
    assert_eq!(
        w.find("Three").and_then(|id| w.parent(id)),
        Some(group),
        "Ctrl+Right put Three into the group above"
    );
    w.press("Ctrl+Left");
    assert_eq!(
        w.find("Three").and_then(|id| w.parent(id)),
        None,
        "Ctrl+Left took it out"
    );
    // Left / Right on the group collapse and expand it.
    w.select_id(group);
    w.press("Left");
    w.frames(1);
    assert!(!w.shows_row("Two"), "Left collapsed the group");
    w.press("Right");
    w.frames(1);
    assert!(w.shows_row("Two"), "Right expanded it");
    w.press("Ctrl+U");
    w.frames(1);
    assert_eq!(
        w.find("Two").and_then(|id| w.parent(id)),
        None,
        "Ctrl+U ungrouped"
    );
    assert!(!w.labels().iter().any(|l| l.is_empty() || l == "Group"));
}

#[test]
fn rundown_clipboard_keys() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("One", |r| r.min.x < 1100.0);
    w.press("Ctrl+C");
    w.select("Three");
    w.press("Ctrl+V");
    w.frames(1);
    assert_eq!(
        w.labels(),
        ["One", "Two", "Three", "One", "Four", "Five"],
        "Ctrl+C, Ctrl+V pasted a copy after Three"
    );
    w.select("Two");
    w.press("Ctrl+X");
    w.select("Five");
    w.press("Ctrl+V");
    w.frames(1);
    assert_eq!(
        w.labels(),
        ["One", "Three", "One", "Four", "Five", "Two"],
        "Ctrl+X, Ctrl+V moved Two after Five"
    );
    w.select("Four");
    w.press("Ctrl+C");
    w.press("Ctrl+Shift+V");
    w.frames(1);
    let fours: Vec<ItemId> = w.all("Four");
    assert_eq!(fours.len(), 2, "Ctrl+Shift+V pasted a linked clone");
    let groups: Vec<String> = fours
        .iter()
        .map(|id| w.with_item(*id, |c| c.clone_group_id().to_string()))
        .collect();
    assert!(
        !groups[0].is_empty() && groups[0] == groups[1],
        "the two are linked: {groups:?}"
    );
}

/// `Ins` in the tree applies a repository rundown's changes; in a rundown
/// from a file there are none, and the menu's Ins is off.
#[test]
fn insert_in_a_file_rundown_does_nothing() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.app.record_keys(KeyRecording::Record);
    w.click_text("Two", |r| r.min.x < 1100.0);
    w.press("Ins");
    w.frames(1);
    assert_eq!(w.ran(), []);
    assert_eq!(w.labels(), ["One", "Two", "Three", "Four", "Five"]);
}

#[test]
fn bank_and_toggle_keys() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("Three", |r| r.min.x < 1100.0);
    w.press("Ctrl+3");
    w.frames(1);
    let three = w.find("Three").unwrap();
    assert_eq!(
        w.with_item(three, |c| c.trigger_bank()),
        3,
        "Ctrl+3 put Three in trigger bank 3"
    );
    assert!(!w.app.shell().preview_mode);
    w.press("Ctrl+P");
    assert!(w.app.shell().preview_mode, "Ctrl+P");
    w.press("Ctrl+P");
    assert!(!w.app.shell().preview_mode, "Ctrl+P again");
    assert!(!w.app.shell().autostep);
    w.press("Ctrl+Shift+N");
    assert!(w.app.shell().autostep, "Ctrl+Shift+N");
}

/// The playout keys reach the server, and a dialog stops them.
#[test]
fn playout_keys_reach_the_server() {
    let (port, heard) = fake_server();
    let mut w = Window::open_with_server(RUNDOWN, &[], port);
    w.wait_connected(&heard);
    w.click_text("Two", |r| r.min.x < 1100.0);
    let mut sent = Vec::new();
    for (keys, word) in [
        ("F3", "LOADBG"),
        ("F2", "PLAY"),
        ("F4", "PAUSE"),
        ("F1", "STOP"),
        ("F10", "CLEAR"),
    ] {
        heard.lock().unwrap().clear();
        w.press(keys);
        let line = w.wait_for(&heard, |l| l.starts_with(word));
        sent.push((keys, line));
    }
    for (keys, line) in &sent {
        assert!(line.contains("1-10"), "{keys}: {line}");
    }
}

/// Down and F2 in the same frame play the row Down moved to, as Qt (one key
/// event at a time) does: the window used to run F2 before the tree had
/// moved the row, and played the row above.
#[test]
fn down_then_f2_in_one_frame_plays_the_row_below() {
    let (port, heard) = fake_server();
    let mut w = Window::open_with_server(RUNDOWN, &[], port);
    w.wait_connected(&heard);
    w.click_text("Two", |r| r.min.x < 1100.0);
    heard.lock().unwrap().clear();
    let key = |key, pressed| eframe::egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: eframe::egui::Modifiers::NONE,
    };
    use eframe::egui::Key;
    w.frame_with(vec![
        key(Key::ArrowDown, true),
        key(Key::ArrowDown, false),
        key(Key::F2, true),
        key(Key::F2, false),
    ]);
    let line = w.wait_for(&heard, |l| l.starts_with("PLAY"));
    assert!(line.contains("GO1080P25"), "played {line}, not Three");
}

/// The panic double-Esc, off by default, and with it on: the original's
/// search bar is never hidden and its Esc is a window shortcut, so in the
/// main window Esc is both the search's and the panic's, which Qt calls
/// ambiguous: neither fires, wherever the focus is
/// (difference ui/panic-double-esc-esc-does-nothing).
#[test]
fn panic_clear_needs_two_escapes() {
    let (port, heard) = fake_server();
    let mut w = Window::open_with_server(RUNDOWN, &[], port);
    w.wait_connected(&heard);
    w.app.record_keys(KeyRecording::Record);
    heard.lock().unwrap().clear();
    w.press("Esc");
    w.press("Esc");
    w.frames(10);
    assert!(
        w.ran()
            .iter()
            .all(|a| *a != Action::Command(Command::PanicClearAll)),
        "off by default"
    );
    assert!(
        !heard.lock().unwrap().iter().any(|l| l.starts_with("CLEAR")),
        "off by default: {:?}",
        heard.lock().unwrap()
    );
    drop(w);

    let (port, heard) = fake_server();
    let mut w = Window::open_with_server(RUNDOWN, &[("PanicDoubleEsc", "true")], port);
    w.wait_connected(&heard);
    w.app.record_keys(KeyRecording::Record);
    heard.lock().unwrap().clear();
    w.click_text("One", |r| r.min.x < 1100.0);
    w.press("Esc");
    w.press("Esc");
    w.frames(10);
    w.click_text("Filter the Library", |_| true);
    assert!(w.ctx().text_edit_focused());
    w.press("Esc");
    w.press("Esc");
    w.frames(10);
    // The eaten Esc leaves the field its keys, as Qt's does.
    assert!(
        w.ctx().text_edit_focused(),
        "the Library filter kept the focus"
    );
    assert_eq!(w.ran(), [], "Esc is ambiguous in the main window");
    assert!(
        !heard.lock().unwrap().iter().any(|l| l.starts_with("CLEAR")),
        "Esc cleared: {:?}",
        heard.lock().unwrap()
    );
}

/// Ctrl+Z in an Inspector field first records the edit in progress as an
/// undo step of the rundown (`InspectorUndo`'s `ShortcutOverride` branch);
/// the field keeps the key itself, as every line edit keeps Ctrl+Z, and
/// undoes its own typing (a new edit in progress).
#[test]
fn inspector_field_undo() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("Two", |r| r.min.x < 1100.0);
    w.click_inspector_label();
    assert!(w.ctx().text_edit_focused());
    w.press("End");
    w.type_text("!");
    w.frames(2);
    assert!(
        w.find("Two!").is_some(),
        "the label was edited: {:?}",
        w.labels()
    );
    w.app.record_keys(KeyRecording::Record);
    w.press("Ctrl+Z");
    w.frames(2);
    assert_eq!(w.ran(), [], "the field kept Ctrl+Z");
    let rundown = w.app.hosted().rundown.model.rundown();
    assert_eq!(
        rundown.undo_stack().undo_text(),
        Some("Edit Two!"),
        "the edit is the step Edit > Undo undoes"
    );
}

/// The template's data rows: the table's own keys, with the focus on a row
/// of it (the Inspector scrolled down to it, a row clicked).
#[test]
fn inspector_data_table_keys() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("Five", |r| r.min.x < 1100.0);
    // The wheel over the label column, clear of the inputs: none of them
    // takes it unfocused (WheelGuard), but one that has the focus would.
    w.scroll(eframe::egui::pos2(1198.0, 1200.0), -200.0, 30);
    let inspector = 1190.0;
    assert_eq!((w.count("f0", inspector), w.count("f1", inspector)), (1, 1));

    w.click_text("f1", |r| r.min.x > inspector);
    w.press("Ctrl+D");
    w.frames(1);
    assert_eq!(w.count("f1", inspector), 2, "Ctrl+D duplicated the row");
    w.press("Del");
    w.frames(1);
    assert_eq!(w.count("f1", inspector), 1, "Del removed it");
    w.click_text("f0", |r| r.min.x > inspector);
    w.press("Ctrl+C");
    w.press("Ctrl+V");
    w.frames(1);
    assert_eq!(w.count("f0", inspector), 2, "Ctrl+C, Ctrl+V pasted the row");
    w.press("Return");
    w.frames(2);
    assert!(w.shows("New Template Data"), "Return opened a new row");
    w.press("Esc");
    w.frames(2);
    assert!(!w.shows("New Template Data"), "Esc closed it");
    w.click_text("f1", |r| r.min.x > inspector);
    w.press("Shift+Return");
    w.frames(2);
    assert!(w.shows("Edit Template Data"), "Shift+Return opened the row");
}

/// The data table keeps the keyboard as one widget, as the QTreeWidget does
/// (its `eventFilter` sits on the tree): after a row goes, Del goes on
/// removing rows, and the empty table takes the focus on a click, so Return
/// adds a row (deep review on #263).
#[test]
fn inspector_data_table_keeps_the_keys_when_rows_go() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("Five", |r| r.min.x < 1100.0);
    // Over the label column: a hovered spin box takes the wheel, as in Qt.
    w.scroll(eframe::egui::pos2(1200.0, 1200.0), -200.0, 30);
    let inspector = 1190.0;
    w.click_text("f1", |r| r.min.x > inspector);
    w.press("Del");
    w.frames(1);
    assert_eq!(w.count("f1", inspector), 0, "Del removed f1");
    w.press("Del");
    w.frames(1);
    assert_eq!(w.count("f0", inspector), 0, "Del removed f0 too");
    w.click_text("Value", |r| r.min.x > inspector);
    w.press("Return");
    w.frames(2);
    assert!(
        w.shows("New Template Data"),
        "Return in the empty table added a row"
    );
}

/// Qt's line and text edits do not edit on Ctrl+H, Ctrl+K or Ctrl+U on
/// Windows or GNOME (checked on Qt 6.4: its key table and real widgets);
/// egui's would (Backspace, delete to the end, delete to the start). With
/// View Help switched off, Ctrl+H reaches the field.
// difference: ui/ctrl-k-u-never-edit
#[test]
fn ctrl_h_k_u_do_not_edit_a_text_field() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("Two", |r| r.min.x < 1100.0);
    w.click_inspector_label();
    assert!(w.ctx().text_edit_focused());
    w.press("End");
    w.press("Left");
    for keys in ["Ctrl+H", "Ctrl+K", "Ctrl+U"] {
        w.press(keys);
        w.frames(1);
        assert!(
            w.find("Two").is_some(),
            "{keys} edited the label: {:?}",
            w.labels()
        );
    }
    // Typing still edits.
    w.press("Backspace");
    w.frames(1);
    assert!(w.find("To").is_some(), "Backspace: {:?}", w.labels());
}

/// An input method composing in a text field (Pinyin, kana, a dead key)
/// owns the keys until it commits: F2 does not play, Esc does not start the
/// panic clear, and the field is not edited by them (item 275). Afterwards
/// the committed text is in the field and the keys work again.
#[test]
fn an_input_method_pre_edit_keeps_its_keys() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("Two", |r| r.min.x < 1100.0);
    w.click_inspector_label();
    assert!(w.ctx().text_edit_focused());
    w.press("End");
    w.app.record_keys(KeyRecording::RecordOnly);
    let preedit = |text: &str| {
        Event::Ime(ImeEvent::Preedit {
            text: text.into(),
            active_range_chars: None,
        })
    };
    w.frame_with(vec![preedit("ce")]);
    for keys in ["F2", "Esc", "Ctrl+F", "Backspace"] {
        w.press(keys);
        assert_eq!(w.ran(), [], "{keys} during the pre-edit");
    }
    w.frame_with(vec![preedit(""), Event::Ime(ImeEvent::Commit("测".into()))]);
    w.frames(1);
    assert!(w.find("Two测").is_some(), "{:?}", w.labels());
    w.press("F2");
    assert_eq!(w.ran().len(), 1, "F2 after the commit");
}

/// Keys as eframe sends them under a layout: on a US keyboard Ctrl+Shift+\\
/// arrives as `|` (egui's logical key) with the `\\` key's place beside it,
/// and still splits the rundown, as Qt's possibleKeys makes it (item 279,
/// tests/keyboard_layouts.rs has every key of eight layouts).
#[test]
fn layout_keys_reach_the_shortcuts() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("One", |r| r.min.x < 1100.0);
    w.app.record_keys(KeyRecording::RecordOnly);
    let held = harness::ctrl() | Modifiers::SHIFT;
    let key = |pressed| Event::Key {
        key: Key::Pipe,
        physical_key: Some(Key::Backslash),
        pressed,
        repeat: false,
        modifiers: held,
    };
    w.frame_with(vec![Event::ModifiersChanged(held)]);
    w.frame_with(vec![key(true)]);
    w.frame_with(vec![key(false), Event::ModifiersChanged(Modifiers::NONE)]);
    assert_eq!(w.ran(), [Action::Command(Command::SplitVertical)]);
}

/// Library > Presets: Del removes the selected preset.
#[test]
fn library_preset_delete_key() {
    let mut w = Window::open_with(RUNDOWN, &[], |db| {
        db.insert_preset(&caspar_db::PresetModel::new(
            0,
            "Opening",
            "<items></items>",
        ));
    });
    w.frames(3);
    w.click_text("Presets (1)", |_| true);
    w.frames(2);
    w.click_text("Opening", |r| r.min.x < 300.0);
    w.press("Del");
    w.frames(3);
    let presets = w.app.services().unwrap().core.database.get_presets();
    assert!(presets.is_empty(), "Del left {presets:?}");
    assert!(w.shows("Presets (0)"), "the Library counts none");
}

/// Simple Mode: the arrow keys move the cursor across the buttons (the
/// first press lands on the first one), and landing on a button selects
/// its item. Simple Mode fills the window, so the keys are its own while
/// no other widget has the focus, wherever the mouse is.
#[test]
fn simple_mode_arrow_keys() {
    let flagged = RUNDOWN.replace(
        "<delay>0</delay>",
        "<delay>0</delay><showinsimplemode>true</showinsimplemode>",
    );
    let mut w = Window::open(&flagged, &[]);
    w.app.queue_command(Command::SimpleMode);
    w.frames(3);
    assert!(w.shows("Three"), "Simple Mode shows the buttons");
    w.ctx().memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id)
        }
    });
    let mut seen = Vec::new();
    for keys in ["Right", "Right", "Right", "Left"] {
        w.press(keys);
        w.frames(1);
        seen.push(w.current_label().unwrap_or_default());
    }
    assert_eq!(seen, ["One", "Two", "Three", "Two"]);
}

/// The Key / Value dialog (Inspector data table > Return): Return in the
/// Value box is a new line, as in the C++, where only the keypad's Enter
/// is OK. egui has one Enter for both keys, so the keypad's Enter is a new
/// line here too (DIFFERENCES: ui/no-keypad-flag-one-enter) and the dialog
/// is accepted with Alt+O or OK.
#[test]
fn key_value_dialog_enter() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.click_text("Five", |r| r.min.x < 1100.0);
    w.scroll(eframe::egui::pos2(1198.0, 1200.0), -200.0, 30);
    w.click_text("f1", |r| r.min.x > 1190.0);
    w.press("Return");
    w.frames(2);
    assert!(w.shows("New Template Data"));
    // The dialog offers the next free key (f2); typed on to.
    w.click_beside("Key", 80.0);
    w.press("End");
    w.type_text("x");
    w.click_beside("Value", 80.0);
    w.type_text("one");
    w.press("Return");
    w.type_text("two");
    w.frames(1);
    assert!(w.shows("New Template Data"), "Return did not accept");
    assert!(w.shows("one\ntwo"), "Return was a new line");
    if caspar_common::button_box::MNEMONICS {
        w.press("Alt+O");
    } else {
        // macOS: Qt has no button mnemonics there.
        w.click_text("OK", |_| true);
    }
    w.frames(3);
    if cfg!(target_os = "macos") {
        // No mnemonics on macOS: Alt+O does nothing, OK is clicked.
        assert!(w.shows("New Template Data"), "Alt+O did nothing");
        w.click_text("OK", |_| true);
        w.frames(3);
    }
    assert!(!w.shows("New Template Data"), "Alt+O accepted");
    // The Inspector draws the item again from the top.
    w.scroll(eframe::egui::pos2(1198.0, 1200.0), -200.0, 30);
    assert_eq!(w.count("f2x", 1190.0), 1, "the row was added");
}

// ---------------------------------------------------------------------------
// & mnemonics (work item 422, oracle/mnemonics, docs/parity/mnemonics.md).

/// Settings' `&OK` (Qt::NoFocus) and `&Delete Now!`: Alt+D deletes the
/// thumbnails, Alt+O accepts the dialog. macOS has no mnemonics.
#[test]
fn settings_mnemonics() {
    let mac = cfg!(target_os = "macos");
    let mut w = Window::open(RUNDOWN, &[]);
    w.press("Ctrl+,");
    w.frames(3);
    assert!(w.shows("Delete Now!"), "the button is drawn without its &");
    assert!(!w.shows("&Delete Now!"));
    w.press("Alt+D");
    w.frames(3);
    let deleted = "Successfully deleted all thumbnails from the database.";
    assert_eq!(w.shows(deleted), !mac, "Alt+D pressed Delete Now!");
    if !mac {
        w.press("Return");
        w.frames(3);
        assert!(!w.shows(deleted));
    }
    w.press("Alt+O");
    w.frames(3);
    assert_eq!(w.shows("Delete Now!"), mac, "Alt+O accepted Settings");
}

/// The menu bar titles have no `&` in the C++ client: Alt+F opens nothing
/// and runs nothing (Qt: no shortcut is made).
#[test]
fn alt_letter_opens_no_menu() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.app.record_keys(KeyRecording::RecordOnly);
    for keys in ["Alt+F", "Alt+E", "Alt+H"] {
        w.press(keys);
        w.frames(2);
        assert!(!w.shows("Open Recent Rundown"), "{keys} opened File");
        assert!(!w.shows("About"), "{keys} opened Help");
    }
    assert_eq!(w.ran(), [], "Alt+letter is no window shortcut");
}

/// A rundown named "A&B Show.xml": QTabBar shows "AB Show" with B
/// underlined, and Alt+B selects the tab.
#[test]
fn rundown_tab_mnemonic_selects_the_tab() {
    let mac = cfg!(target_os = "macos");
    let mut w = Window::open_named(RUNDOWN, "A&B Show.xml");
    assert!(w.shows("AB Show"), "the tab is drawn without its &");
    let first = w.active_tab();
    w.press("Ctrl+N");
    w.frames(3);
    let second = w.active_tab();
    assert_ne!(first, second, "a new tab is in front");
    w.press("Alt+B");
    w.frames(3);
    assert_eq!(
        w.active_tab() == first,
        !mac,
        "Alt+B selected the A&B tab (not on macOS)"
    );
}

/// A playout hotkey on a tab's mnemonic key (Play on "A", preview modifier
/// Alt, so Alt+A is Play's preview twin; tab "Q&A Show"): Qt's shortcut map
/// finds both, so the press is ambiguous and cycles. The hotkey was set at
/// start, before the tab got its name, so it has the first turn and ignores
/// it (an ambiguous `QAction` does nothing), then the tab is selected, then
/// the hotkey again. The mnemonics oracle's `tabs hotkey-first` case is this.
/// macOS has no mnemonics: Alt+A plays every time.
#[test]
fn hotkey_and_tab_mnemonic_on_one_key_take_turns() {
    let mac = cfg!(target_os = "macos");
    let mut w = Window::open_named_with(
        RUNDOWN,
        "Q&A Show.xml",
        &[("HotkeyPlay", "A"), ("PreviewModifier", "Alt")],
    );
    let first = w.active_tab();
    w.press("Ctrl+N");
    w.frames(3);
    let second = w.active_tab();
    assert_ne!(first, second, "a new tab is in front");
    w.app.record_keys(KeyRecording::RecordOnly);
    let play = Action::Command(Command::Play);
    w.press("Alt+A");
    w.frames(3);
    if mac {
        assert_eq!(w.ran(), [play], "macOS: Alt+A is Play's preview twin");
        return;
    }
    assert_eq!(
        w.ran(),
        [],
        "the hotkey's turn: an ambiguous action does nothing"
    );
    assert_eq!(
        w.active_tab(),
        second,
        "nothing selected on the first press"
    );
    w.press("Alt+A");
    w.frames(3);
    assert_eq!(w.ran(), []);
    assert_eq!(w.active_tab(), first, "the second press selects Q&A Show");
    w.press("Alt+A");
    w.frames(3);
    assert_eq!(w.ran(), [], "the third is the hotkey's turn again");
    assert_eq!(w.active_tab(), first);
}

/// A dialog with the keyboard puts the main window's mnemonics out of
/// context (Qt fires a `WindowShortcut` only in the active window), even
/// when it has no `&` of its own: with Find and Replace active, Alt+A does
/// not select the "Q&A Show" tab behind it. Back in the main window, the
/// open but inactive dialog takes no Alt+letter, and the tab answers.
#[test]
fn a_dialog_with_the_keys_hides_the_tab_mnemonics() {
    let mac = cfg!(target_os = "macos");
    let mut w = Window::open_named(RUNDOWN, "Q&A Show.xml");
    let first = w.active_tab();
    w.press("Ctrl+N");
    w.frames(3);
    let second = w.active_tab();
    assert_ne!(first, second, "a new tab is in front");
    w.press("Ctrl+Shift+F");
    w.frames(3);
    assert!(
        caspar_common::dialog::modeless_active(w.ctx()),
        "Find and Replace has the keys"
    );
    w.press("Alt+A");
    w.frames(3);
    assert_eq!(w.active_tab(), second, "the tab behind the dialog stays");
    w.click_text("Filter the Library", |_| true);
    w.frames(3);
    assert!(!caspar_common::dialog::modeless_active(w.ctx()));
    w.press("Alt+A");
    w.frames(3);
    assert_eq!(
        w.active_tab() == first,
        !mac,
        "the main window has the keys: Alt+A selects Q&A Show"
    );
}

/// Open Rundown from repository: the listing from the repository, a row
/// picked with the arrow keys, Return opens it.
#[test]
fn open_from_repository_return() {
    let port = repository_server();
    let list = format!("http://127.0.0.1:{port}/list");
    let mut w = Window::open(RUNDOWN, &[("RundownRepository", list.as_str())]);
    w.press("Ctrl+Shift+O");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !w.shows("two.xml") {
        assert!(std::time::Instant::now() < end, "the listing never showed");
        w.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    w.press("Down");
    w.press("Down");
    w.press("Return");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while w.find("From the repository").is_none() {
        assert!(
            std::time::Instant::now() < end,
            "two.xml never opened: {:?}",
            w.labels()
        );
        w.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        !w.shows("Open Rundown from repository"),
        "the dialog closed"
    );
}

/// Settings > Servers > Add CasparCG Server and Control > Add OSC Output:
/// the Name fields drop `,` and `:`, which separate the stored names.
#[test]
fn name_fields_take_no_commas_or_colons() {
    let mut w = Window::open(RUNDOWN, &[]);
    w.press("Ctrl+,");
    w.frames(3);
    w.click_text("Servers", |r| r.min.x < 400.0);
    w.click_named("Add CasparCG Server");
    w.frames(2);
    w.click_beside("Name", 120.0);
    w.type_text("Studio,A:1");
    w.frames(2);
    assert!(w.shows("StudioA1"), "server name");
    w.press("Esc");
    w.frames(2);
    w.click_text("Control", |r| r.min.x < 400.0);
    w.click_named("Add OSC Output");
    w.frames(2);
    w.click_beside("Name", 120.0);
    w.type_text("Out,1:2");
    w.frames(2);
    assert!(w.shows("Out12"), "OSC output name");
}

/// An HTTP server with a rundown listing at /list and two rundowns.
fn repository_server() -> u16 {
    use std::io::Read;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(mut socket) = socket else { return };
            let mut request = Vec::new();
            let mut buf = [0u8; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match socket.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => request.extend_from_slice(&buf[..n]),
                }
            }
            let request = String::from_utf8_lossy(&request);
            let path = request.split(' ').nth(1).unwrap_or("").to_string();
            let body = match path.as_str() {
                "/list" => {
                    format!("http://127.0.0.1:{port}/one.xml\nhttp://127.0.0.1:{port}/two.xml\n\n")
                }
                "/two.xml" => RUNDOWN.replace(">One<", ">From the repository<"),
                _ => RUNDOWN.to_string(),
            };
            let _ = socket.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            );
        }
    });
    port
}

// ---------------------------------------------------------------------------

/// A CasparCG server that answers every command with an OK.
fn fake_server() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let record = heard.clone();
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { return };
            let record = record.clone();
            std::thread::spawn(move || {
                let mut writer = socket.try_clone().unwrap();
                let mut reader = BufReader::new(socket);
                loop {
                    let mut line = String::new();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let line = line.trim_end().to_string();
                    let answer = match line.as_str() {
                        "VERSION SERVER" => "201 VERSION OK\r\n2.4.0 Stable\r\n".to_string(),
                        "INFO" => "200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n".to_string(),
                        _ => format!("202 {} OK\r\n", line.split(' ').next().unwrap_or("")),
                    };
                    record.lock().unwrap().push(line);
                    let _ = writer.write_all(answer.as_bytes());
                }
            });
        }
    });
    (port, heard)
}

// ---------------------------------------------------------------------------
// The rundown search bar against the original's.

/// Tab A of the search cases (`tests/golden/rundown_search.cases`): the
/// rows the oracle builds (oracle/rundown_search/search_oracle.cpp).
const SEARCH_A: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<items>
    <item><type>MOVIE</type><devicename>fake</devicename><label>One</label><name>AMB</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
    <item><type>MOVIE</type><devicename>fake</devicename><label>Two</label><name>CG1080I50</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
    <item><type>GROUP</type><label>Opening</label><expanded>false</expanded><items>
        <item><type>MOVIE</type><devicename>fake</devicename><label>Intro</label><name>GO1080P25</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
        <item><type>MOVIE</type><devicename>fake</devicename><label>Café</label><name>cafe_loop</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
    </items></item>
    <item><type>MOVIE</type><devicename>fake</devicename><label>Three</label><name>amb_loop</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
</items>
"#;

/// Tab B of the search cases.
const SEARCH_B: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<items>
    <item><type>MOVIE</type><devicename>fake</devicename><label>Ending</label><name>SPLIT</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
    <item><type>MOVIE</type><devicename>fake</devicename><label>STRASSE</label><name>straße_bg</name><channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration></item>
</items>
"#;

/// Every step of `rundown_search.cases` in the real window, written as the
/// oracle writes the original's search bar (`RundownWidget::setupSearchBar`
/// and its slots, cut out of the C++ source and run on Qt): the field's
/// text, the count label, where the keyboard focus is, the tab in front,
/// its current and selected rows, and whether the group is open.
#[test]
fn rundown_search_bar_matches_the_original() {
    let golden = include_str!("golden/rundown_search.golden");
    let cases = include_str!("golden/rundown_search.cases");
    let mut out = String::new();
    let mut w: Option<SearchWindow> = None;
    for line in cases.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix("case ") {
            drop(w.take());
            let s = SearchWindow::open();
            out.push_str(&format!("case {name}\n"));
            w = Some(s);
            let s = w.as_mut().expect("open");
            let state = s.state();
            out.push_str(&format!("  start: {state}\n"));
            continue;
        }
        if line == "panic on" {
            // The panic double-Esc is a setting read at start: the case
            // starts again with it on.
            drop(w.take());
            w = Some(SearchWindow::open_with(&[("PanicDoubleEsc", "true")]));
            let s = w.as_mut().expect("open");
            s.panic = Some(0);
            s.w.app.record_keys(KeyRecording::Record);
            let state = s.state();
            out.push_str(&format!("  {line}: {state}\n"));
            continue;
        }
        let s = w.as_mut().expect("a case first");
        s.step(line);
        let state = s.state();
        out.push_str(&format!("  {line}: {state}\n"));
    }
    drop(w);
    if out != golden {
        let diff: Vec<String> = golden
            .lines()
            .zip(out.lines())
            .filter(|(a, b)| a != b)
            .map(|(a, b)| format!("C++:  {a}\nRust: {b}"))
            .collect();
        panic!(
            "the search bar differs from the original's:\n{}\n(full Rust output:\n{out})",
            diff.join("\n")
        );
    }
}

/// Opening the split with text in the search bar searches again
/// (`splitView` calls `searchTextChanged`), and that landing, like every
/// other, ends with the focus in the search field.
#[test]
fn the_search_after_opening_the_split_focuses_the_field() {
    let mut s = SearchWindow::open();
    s.step("key Ctrl+F");
    s.step("type ending");
    assert_eq!(s.w.active_tab(), Some(s.b));
    // A to the front, a row of it clicked: the tree has the focus.
    let ws = s.w.app.hosted().rundown.model.workspace();
    let index = ws
        .pane_tabs(caspar_rundown_tabs::PaneId::Primary)
        .iter()
        .position(|t| *t == s.a)
        .expect("A");
    caspar_panel_rundown::RundownViewModel::apply(
        &mut s.w.app.hosted().rundown.model,
        caspar_panel_rundown::model::RundownAction::SelectTab { pane: 0, index },
    );
    s.w.frames(2);
    s.step("click row One");
    assert!(s.state().contains("focus=tree:A"), "{}", s.state());
    s.w.press("Ctrl+\\");
    s.w.frames(3);
    let state = s.state();
    assert!(
        state.contains("current=Ending"),
        "landed on Ending: {state}"
    );
    assert!(
        state.contains("focus=field"),
        "the field has the focus: {state}"
    );
}

struct SearchWindow {
    w: Window,
    a: caspar_rundown_tabs::TabId,
    b: caspar_rundown_tabs::TabId,
    other: Option<eframe::egui::Id>,
    /// With the panic double-Esc on: how many times its Esc fired.
    panic: Option<usize>,
}

impl SearchWindow {
    fn open() -> Self {
        Self::open_with(&[])
    }

    fn open_with(settings: &[(&str, &str)]) -> Self {
        let mut w = Window::open(SEARCH_A, settings);
        let a = w.active_tab().expect("tab A");
        let path = std::env::temp_dir().join(format!("caspar-search-b-{}.xml", std::process::id()));
        std::fs::write(&path, SEARCH_B).expect("tab B's file");
        w.app
            .hosted()
            .rundown
            .model
            .open_rundown(&path.to_string_lossy().replace('\\', "/"));
        w.frames(2);
        let b = w.active_tab().expect("tab B");
        assert_ne!(a, b, "B opened in a tab of its own");
        let index = |w: &mut Window, tab| {
            let ws = w.app.hosted().rundown.model.workspace();
            ws.pane_tabs(caspar_rundown_tabs::PaneId::Primary)
                .iter()
                .position(|t| *t == tab)
                .expect("in the pane")
        };
        let ia = index(&mut w, a);
        caspar_panel_rundown::RundownViewModel::apply(
            &mut w.app.hosted().rundown.model,
            caspar_panel_rundown::model::RundownAction::SelectTab { pane: 0, index: ia },
        );
        w.frames(2);
        w.select("One");
        w.frames(1);
        SearchWindow {
            w,
            a,
            b,
            other: None,
            panic: None,
        }
    }

    fn step(&mut self, step: &str) {
        let w = &mut self.w;
        if let Some(keys) = step.strip_prefix("key ") {
            // egui has one Enter: the keypad's comes as the same key.
            let keys = match keys {
                "KP_Enter" => "Return",
                k => k,
            };
            w.press(keys);
        } else if let Some(text) = step.strip_prefix("type ") {
            w.type_text(text);
        } else if step == "click next" {
            w.click_named("Find next");
        } else if step == "click prev" {
            w.click_named("Find previous");
        } else if step == "click clear" {
            let rect = w
                .ctx()
                .read_response(caspar_panel_rundown::panel::search_field_id())
                .expect("the search field")
                .rect;
            // caspar_common::line_edit: the button sits inside the right
            // margin of the field, right of the text.
            let pad = w.ctx().global_style().spacing.button_padding.x;
            let half = caspar_common::line_edit::CLEAR_BUTTON_WIDTH / 2.0;
            w.click(eframe::egui::pos2(
                rect.right() - pad - half,
                rect.center().y,
            ));
        } else if step == "click field" {
            w.click_text("Find in all rundowns...", |_| true);
        } else if step == "click other" {
            w.click_text("Filter the Library", |_| true);
            self.other = w.ctx().memory(|m| m.focused());
        } else if let Some(label) = step.strip_prefix("click row ") {
            w.click_text(label, |r| r.min.x < 1100.0 && r.min.x > 280.0);
        } else {
            panic!("unknown step {step}");
        }
        w.frames(2);
        if let Some(fired) = self.panic.as_mut() {
            *fired += w
                .ran()
                .iter()
                .filter(|a| **a == Action::Command(Command::PanicClearAll))
                .count();
        }
    }

    fn state(&mut self) -> String {
        let (a, b, other) = (self.a, self.b, self.other);
        let text = self.w.app.hosted().rundown.search_text().to_string();
        let count = self.w.app.hosted().rundown.search_count_label();
        let focused = self.w.ctx().memory(|m| m.focused());
        let (prev, next) = caspar_panel_rundown::panel::search_button_ids(self.w.ctx())
            .expect("the search bar is drawn");
        let tree = |tab: caspar_rundown_tabs::TabId| {
            caspar_panel_rundown::panel::tree_focus_id(caspar_panel_rundown::model::TabId(tab.0))
        };
        let focus = match focused {
            None => "none".to_string(),
            Some(id) if id == caspar_panel_rundown::panel::search_field_id() => "field".into(),
            Some(id) if id == prev => "prev".into(),
            Some(id) if id == next => "next".into(),
            Some(id) if id == tree(a) => "tree:A".into(),
            Some(id) if id == tree(b) => "tree:B".into(),
            Some(id) if Some(id) == other => "other".into(),
            Some(id) => format!("widget:{id:?}"),
        };
        let front = self.w.active_tab();
        let tab = if front == Some(a) {
            "A"
        } else if front == Some(b) {
            "B"
        } else {
            "?"
        };
        let model = &self.w.app.hosted().rundown.model;
        let rundown = model.rundown();
        let tree = rundown.tree();
        let label = |id| tree.item(id).label.clone();
        let current = rundown.current().map_or("-".to_string(), label);
        let selected: Vec<String> = tree
            .all()
            .into_iter()
            .filter(|id| rundown.selected().contains(id))
            .map(label)
            .collect();
        // The group as the panel draws it (tab A's rows in the view), not
        // only in the rundown behind it.
        let view = caspar_panel_rundown::RundownViewModel::view(model);
        let groups: Vec<String> = view
            .panes
            .iter()
            .flat_map(|p| p.tabs.iter())
            .filter(|t| t.id.0 == a.0)
            .flat_map(|t| t.items.iter())
            .filter_map(|item| {
                let g = item.group.as_ref()?;
                Some(format!(
                    "{}{}",
                    item.label,
                    if g.expanded { "+" } else { "-" }
                ))
            })
            .collect();
        let mut line = format!(
            "text=\"{text}\" count=\"{count}\" focus={focus} tab={tab} current={current} selected=[{}] groups=[{}]",
            selected.join(","),
            groups.join(",")
        );
        if let Some(fired) = self.panic {
            line.push_str(&format!(" panic={fired}"));
        }
        line
    }
}

mod harness {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
    use std::time::{Duration, Instant};

    use caspar_core::client::DatabaseSource;
    use caspar_rundown::ItemId;
    use caspar_rundown_io::FileDialog;
    use caspar_ui::host::rundown_file::FileDialogs;
    use caspar_ui::shortcuts::egui_input::portable_text;
    use caspar_ui::shortcuts::Action;
    use caspar_ui::{CasparApp, Options};
    use eframe::egui::{
        self, Context, Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2, ViewportId,
    };

    pub const SIZE: Vec2 = Vec2::new(1460.0, 1300.0);

    thread_local! {
        /// The file name [`Window::open_named`] asks for.
        static FILE_NAME: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    }

    /// Ctrl as the platform has it: Command on macOS.
    pub fn ctrl() -> Modifiers {
        if cfg!(target_os = "macos") {
            Modifiers::MAC_CMD | Modifiers::COMMAND
        } else {
            Modifiers::CTRL | Modifiers::COMMAND
        }
    }

    /// File > Open and Save As: Cancel.
    struct Cancel;

    impl FileDialogs for Cancel {
        fn open(&mut self, _: &FileDialog) -> std::task::Poll<String> {
            std::task::Poll::Ready(String::new())
        }
        fn save(&mut self, _: &FileDialog) -> std::task::Poll<String> {
            std::task::Poll::Ready(String::new())
        }
    }

    /// One home for the process (`HOME` is process-wide); each window has
    /// its own database in it.
    fn home() -> &'static tempfile::TempDir {
        static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
        HOME.get_or_init(|| {
            let home = tempfile::tempdir().expect("a temporary home");
            std::env::set_var("HOME", home.path());
            std::env::set_var("USERPROFILE", home.path());
            // Windows takes the home folder from the profile, not %USERPROFILE%.
            std::env::set_var("CASPAR_TEST_HOME", home.path());
            for var in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
                std::env::remove_var(var);
            }
            home
        })
    }

    /// One window at a time: they share the home folder and its settings.
    fn one_at_a_time() -> MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The real window on a new database with [`super::RUNDOWN`]-like rundown
    /// open, drawn frame by frame as eframe would.
    pub struct Window {
        ctx: Context,
        pub app: CasparApp,
        frame: eframe::Frame,
        texts: Vec<(String, Rect)>,
        /// AccessKit names and boxes of the last frame (buttons that show a
        /// picture, not text, are found by these).
        named: Vec<(String, Rect)>,
        frames: u64,
        held: Modifiers,
        _turn: MutexGuard<'static, ()>,
    }

    impl Window {
        /// The window with `rundown` open and these settings.
        pub fn open(rundown: &str, settings: &[(&str, &str)]) -> Self {
            Self::start(rundown, settings, None, |_| {})
        }

        /// [`Window::open`] with the rundown saved under this file name.
        pub fn open_named(rundown: &str, file_name: &str) -> Self {
            Self::open_named_with(rundown, file_name, &[])
        }

        /// [`Window::open_named`] with these settings.
        pub fn open_named_with(rundown: &str, file_name: &str, settings: &[(&str, &str)]) -> Self {
            FILE_NAME.with(|n| *n.borrow_mut() = Some(file_name.to_string()));
            Self::start(rundown, settings, None, |_| {})
        }

        /// [`Window::open`] with more put in the database first.
        pub fn open_with(
            rundown: &str,
            settings: &[(&str, &str)],
            setup: impl FnOnce(&caspar_db::Database),
        ) -> Self {
            Self::start(rundown, settings, None, setup)
        }

        /// [`Window::open`] with the server "fake" on this local port.
        pub fn open_with_server(rundown: &str, settings: &[(&str, &str)], port: u16) -> Self {
            Self::start(rundown, settings, Some(port), |_| {})
        }

        fn start(
            rundown: &str,
            settings: &[(&str, &str)],
            port: Option<u16>,
            setup: impl FnOnce(&caspar_db::Database),
        ) -> Self {
            let turn = one_at_a_time();
            let home: PathBuf = home().path().to_path_buf();
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let database = home.join(format!("Database-{n}.s3db"));
            {
                let db = caspar_db::Database::open(&database).expect("a database");
                db.initialize().expect("the database initializes");
                // What's New would open by itself ten seconds in.
                let mut all = vec![("HideWhatsNew", "true")];
                all.extend_from_slice(settings);
                for (name, value) in all {
                    db.update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
                }
                if let Some(port) = port {
                    db.insert_device(&caspar_db::DeviceModel::new(
                        0,
                        "fake",
                        "127.0.0.1",
                        i32::from(port),
                        "",
                        "",
                        "",
                        "",
                        "No",
                        // One channel, as Settings stores it once the
                        // server has answered INFO.
                        1,
                        "1080i5000",
                        0,
                        0,
                    ))
                    .expect("the server row");
                }
                setup(&db);
            }
            let name = FILE_NAME
                .with(|n| n.borrow_mut().take())
                .unwrap_or_else(|| format!("rundown-{n}.xml"));
            let path = home.join(name);
            std::fs::write(&path, rundown).expect("the rundown file");
            let ctx = Context::default();
            ctx.enable_accesskit();
            let cc = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut app = CasparApp::new(
                &cc,
                Options {
                    database: Some(DatabaseSource::File(database)),
                    rundown: Some(path.to_string_lossy().replace('\\', "/")),
                    ..Default::default()
                },
            );
            app.set_file_dialogs(Box::new(Cancel));
            let mut window = Window {
                ctx,
                app,
                frame: eframe::Frame::_new_kittest(),
                texts: Vec::new(),
                named: Vec::new(),
                frames: 0,
                held: Modifiers::NONE,
                _turn: turn,
            };
            window.frames(3);
            // Queued start-up commands run half a second in.
            std::thread::sleep(Duration::from_millis(550));
            window.frames(3);
            window
        }

        pub fn ctx(&self) -> &Context {
            &self.ctx
        }

        pub fn frames(&mut self, n: usize) {
            for _ in 0..n {
                self.frame_with(Vec::new());
            }
        }

        /// One frame with these events; the modifiers held go with it.
        pub fn frame_with(&mut self, events: Vec<Event>) {
            self.frames += 1;
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                events,
                focused: true,
                time: Some(self.frames as f64 / 60.0),
                ..Default::default()
            };
            let info = input.viewports.entry(ViewportId::ROOT).or_default();
            info.native_pixels_per_point = Some(1.0);
            info.monitor_size = Some(Vec2::new(2560.0, 1440.0));
            info.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
            info.focused = Some(true);
            // eframe hands the raw input to the app before egui sees it
            // (the Alt menu bar keys live there).
            eframe::App::raw_input_hook(&mut self.app, &self.ctx, &mut input);
            let app = &mut self.app;
            let frame = &mut self.frame;
            let mut output = self.ctx.run_ui(input, |ui| {
                eframe::App::logic(app, ui.ctx(), frame);
                eframe::App::ui(app, ui, frame);
            });
            output.textures_delta.clear();
            if let Some(update) = output.platform_output.accesskit_update.take() {
                self.named = update
                    .nodes
                    .iter()
                    .filter_map(|(_, node)| {
                        let b = node.bounds()?;
                        Some((
                            node.label()?.to_string(),
                            Rect::from_min_max(
                                Pos2::new(b.x0 as f32, b.y0 as f32),
                                Pos2::new(b.x1 as f32, b.y1 as f32),
                            ),
                        ))
                    })
                    .collect();
            }
            self.texts.clear();
            for clipped in &output.shapes {
                collect_texts(&clipped.shape, clipped.clip_rect, &mut self.texts);
            }
        }

        /// The egui key and modifiers that make `keys` (`QKeySequence`'s
        /// portable text, as `SHORTCUTS.md` writes it).
        fn key_for(keys: &str) -> (Key, Modifiers) {
            let mods = [
                Modifiers::NONE,
                Modifiers::SHIFT,
                ctrl(),
                ctrl() | Modifiers::SHIFT,
                Modifiers::ALT,
            ];
            for m in mods {
                for k in Key::ALL {
                    if portable_text(*k, m) == keys {
                        return (*k, m);
                    }
                }
            }
            panic!("no egui key makes {keys}")
        }

        fn key_event(&self, key: Key, pressed: bool) -> Event {
            Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: self.held,
            }
        }

        /// What eframe (`egui-winit`) sends for `key` going down with the
        /// modifiers held: the clipboard keys come as Cut, Copy and Paste
        /// and not as a key press (Paste only with text on the clipboard,
        /// which there is here).
        fn eframe_press(&self, key: Key) -> Event {
            let m = self.held;
            let windows = cfg!(target_os = "windows");
            let command_only = m.command && !m.shift && !m.alt;
            if command_only && key == Key::X || windows && m.shift && key == Key::Delete {
                Event::Cut
            } else if command_only && key == Key::C || windows && m.ctrl && key == Key::Insert {
                Event::Copy
            } else if command_only && key == Key::V || windows && m.shift && key == Key::Insert {
                Event::Paste("text on the clipboard".into())
            } else {
                self.key_event(key, true)
            }
        }

        /// Holds the modifiers down, presses and lets go of the key, lets
        /// go of the modifiers: a frame each, as a person typing them.
        pub fn press(&mut self, keys: &str) {
            let (key, mods) = Self::key_for(keys);
            // Shift, Ctrl, Alt, in the order they go down.
            let wanted = [
                (mods.shift, Key::ShiftLeft),
                (mods.command, Key::ControlLeft),
                (mods.alt, Key::AltLeft),
            ];
            let held = |n: usize| {
                let on = |i: usize| i < n && wanted[i].0;
                let mut m = Modifiers::NONE;
                if on(0) {
                    m |= Modifiers::SHIFT;
                }
                if on(1) {
                    m |= ctrl();
                }
                if on(2) {
                    m |= Modifiers::ALT;
                }
                m
            };
            // eframe reports a modifier as its key and as egui's
            // `ModifiersChanged`, which is what `InputState::modifiers` reads.
            for (i, (want, modifier)) in wanted.iter().enumerate() {
                if *want {
                    self.held = held(i + 1);
                    let event = self.key_event(*modifier, true);
                    self.frame_with(vec![Event::ModifiersChanged(self.held), event]);
                }
            }
            assert_eq!(self.held, mods, "{keys}");
            let press = self.eframe_press(key);
            self.frame_with(vec![press]);
            let release = self.key_event(key, false);
            self.frame_with(vec![release]);
            for (i, (want, modifier)) in wanted.iter().enumerate().rev() {
                if *want {
                    let event = self.key_event(*modifier, false);
                    self.held = held(i);
                    self.frame_with(vec![event, Event::ModifiersChanged(self.held)]);
                }
            }
        }

        /// Alt pressed and let go on its own, as eframe sends it.
        // Only the menu-bar tests use it, and macOS has no in-window bar.
        #[cfg_attr(target_os = "macos", allow(dead_code))]
        pub fn tap_alt(&mut self) {
            self.held = Modifiers::ALT;
            let down = self.key_event(Key::AltLeft, true);
            self.frame_with(vec![Event::ModifiersChanged(self.held), down]);
            let up = self.key_event(Key::AltLeft, false);
            self.held = Modifiers::NONE;
            self.frame_with(vec![up, Event::ModifiersChanged(self.held)]);
        }

        /// A plain key pressed and let go.
        pub fn key(&mut self, key: Key) {
            let down = self.key_event(key, true);
            self.frame_with(vec![down]);
            let up = self.key_event(key, false);
            self.frame_with(vec![up]);
            self.frames(2);
        }

        /// Types `text` into whatever has the focus.
        pub fn type_text(&mut self, text: &str) {
            self.frame_with(vec![Event::Text(text.to_string())]);
        }

        /// The actions the keyboard ran since the last call.
        pub fn ran(&mut self) -> Vec<Action> {
            self.app
                .take_key_actions()
                .into_iter()
                .map(|(a, _)| a)
                .collect()
        }

        /// Clicks the last-painted text `label` that `pick` accepts.
        pub fn click_text(&mut self, label: &str, pick: impl Fn(&Rect) -> bool) {
            let rect = self
                .texts
                .iter()
                .rev()
                .find(|(t, r)| t == label && pick(r))
                .map(|(_, r)| *r)
                .unwrap_or_else(|| {
                    panic!(
                        "no {label:?} on screen: {:?}",
                        self.texts.iter().map(|(t, _)| t).collect::<Vec<_>>()
                    )
                });
            self.click(rect.center());
        }

        /// Clicks the control screen readers hear as `name` (a tool button
        /// with a picture and a tool tip, no painted text).
        pub fn click_named(&mut self, name: &str) {
            let rect = self
                .named
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| {
                    panic!(
                        "nothing named {name:?}: {:?}",
                        self.named.iter().map(|(n, _)| n).collect::<Vec<_>>()
                    )
                });
            self.click(rect.center());
        }

        pub fn click(&mut self, pos: Pos2) {
            self.frame_with(vec![Event::PointerMoved(pos)]);
            let button = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame_with(vec![button(true)]);
            self.frame_with(vec![button(false)]);
            self.frame_with(vec![Event::PointerGone]);
        }

        /// Clicks `dx` points right of the topmost painted `caption` (the
        /// field beside a label in a dialog).
        pub fn click_beside(&mut self, caption: &str, dx: f32) {
            let rect = self
                .texts
                .iter()
                .rev()
                .find(|(t, _)| t == caption)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("no {caption:?} on screen"));
            self.click(Pos2::new(rect.right() + dx, rect.center().y));
        }

        /// Clicks into the Inspector's Label field (right of its caption).
        pub fn click_inspector_label(&mut self) {
            let caption = self
                .texts
                .iter()
                .rev()
                .find(|(t, r)| t == "Label" && r.min.x > 1190.0)
                .map(|(_, r)| *r)
                .expect("the Inspector shows Label");
            self.click(Pos2::new(caption.right() + 80.0, caption.center().y));
        }

        /// Scrolls the panel under `pos` by `dy` points, a wheel turn a frame.
        pub fn scroll(&mut self, pos: Pos2, dy: f32, turns: usize) {
            for _ in 0..turns {
                self.frame_with(vec![
                    Event::PointerMoved(pos),
                    Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: Vec2::new(0.0, dy),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            self.frame_with(vec![Event::PointerGone]);
        }

        /// How many times `text` is painted right of `min_x`.
        pub fn count(&self, text: &str, min_x: f32) -> usize {
            self.texts
                .iter()
                .filter(|(t, r)| t == text && r.min.x > min_x)
                .count()
        }

        pub fn shows(&self, text: &str) -> bool {
            self.texts.iter().any(|(t, _)| t == text)
        }

        /// A rundown row labelled `label` is painted.
        pub fn shows_row(&self, label: &str) -> bool {
            self.texts
                .iter()
                .any(|(t, r)| t == label && r.min.x < 1100.0 && r.min.x > 280.0)
        }

        pub fn active_tab(&mut self) -> Option<caspar_rundown_tabs::TabId> {
            self.app.hosted().rundown.model.active_tab()
        }

        /// The labels of the rundown in front, every row in order.
        pub fn labels(&mut self) -> Vec<String> {
            let rundown = self.app.hosted().rundown.model.rundown();
            rundown
                .tree()
                .all()
                .into_iter()
                .map(|id| rundown.tree().item(id).label.clone())
                .collect()
        }

        pub fn find(&mut self, label: &str) -> Option<ItemId> {
            self.all(label).into_iter().next()
        }

        pub fn all(&mut self, label: &str) -> Vec<ItemId> {
            let rundown = self.app.hosted().rundown.model.rundown();
            rundown
                .tree()
                .all()
                .into_iter()
                .filter(|id| rundown.tree().item(*id).label == label)
                .collect()
        }

        pub fn parent(&mut self, id: ItemId) -> Option<ItemId> {
            self.app.hosted().rundown.model.rundown().tree().parent(id)
        }

        pub fn with_item<R>(
            &mut self,
            id: ItemId,
            f: impl FnOnce(&caspar_commands::Command) -> R,
        ) -> R {
            f(self.app.hosted().rundown.model.rundown().tree().command(id))
        }

        pub fn disabled(&mut self, label: &str) -> bool {
            let id = self.find(label).expect(label);
            self.with_item(id, |c| c.disabled())
        }

        pub fn current_label(&mut self) -> Option<String> {
            let rundown = self.app.hosted().rundown.model.rundown();
            rundown
                .current()
                .map(|id| rundown.tree().item(id).label.clone())
        }

        /// Clicks the row labelled `label`.
        pub fn select(&mut self, label: &str) {
            self.click_text(label, |r| r.min.x < 1100.0 && r.min.x > 280.0);
            assert_eq!(self.current_label().as_deref(), Some(label));
        }

        /// Makes `id` the current row (a group, whose label is not painted
        /// on its own).
        pub fn select_id(&mut self, id: ItemId) {
            self.app
                .hosted()
                .rundown
                .model
                .edit(|r| r.select(Some(id), &[id]));
            self.frames(1);
        }

        /// Draws frames until the client has connected to the fake server.
        pub fn wait_connected(&mut self, heard: &Arc<Mutex<Vec<String>>>) {
            self.wait_for(heard, |_| true);
            // The connection's own INFO / VERSION round.
            for _ in 0..20 {
                self.frames(1);
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        /// Draws frames until the server heard a line `want` accepts.
        pub fn wait_for(
            &mut self,
            heard: &Arc<Mutex<Vec<String>>>,
            want: impl Fn(&str) -> bool,
        ) -> String {
            let end = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(line) = heard.lock().unwrap().iter().find(|l| want(l)) {
                    return line.clone();
                }
                assert!(
                    Instant::now() < end,
                    "the server heard only {:?}",
                    heard.lock().unwrap()
                );
                self.frames(1);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    fn collect_texts(shape: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_texts(s, clip, out)),
            egui::Shape::Text(t) => {
                let text = t.galley.text().trim().to_string();
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                if !text.is_empty() && clip.intersects(rect) {
                    out.push((text, rect.intersect(clip)));
                }
            }
            _ => {}
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            self.app.shut_down();
        }
    }
}
