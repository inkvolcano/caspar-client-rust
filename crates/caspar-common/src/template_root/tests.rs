//! Ported from `tools/test-templateroot.cpp`, check for check, with its
//! wording. The cases that matter are the ones where an answer of "here" is
//! wrong: empty, whitespace, and relative.

use super::*;

/// A folder that certainly exists, whatever machine this runs on.
fn real_folder() -> String {
    clean_path(&std::env::temp_dir().to_string_lossy())
}

#[test]
fn nothing_set_is_not_the_folder_we_happen_to_be_in() {
    let root = resolve("");
    assert!(!root.usable, "an empty field is not a folder");
    assert!(!root.problem.is_empty(), "and says so");
    assert!(root.path.is_empty(), "and offers no path");
    assert!(!resolve("   ").usable, "and neither is one of only spaces");
    assert!(!resolve("\t\n").usable, "or of only whitespace");
}

#[test]
fn a_relative_path_is_the_same_trap() {
    assert!(!resolve("templates").usable, "a bare name is refused");
    assert!(
        !resolve("./templates").usable,
        "and so is an explicit relative path"
    );
    assert!(!resolve("../templates").usable, "and one that climbs");
    assert!(
        resolve("templates").problem.contains("relative"),
        "and the message says why"
    );
}

#[test]
fn a_real_folder_is_accepted() {
    let root = resolve(&real_folder());
    assert!(root.usable, "a real absolute folder is usable");
    assert!(root.problem.is_empty(), "with nothing to complain about");
    assert!(!root.path.is_empty(), "and a path to use");
    assert!(
        resolve(&format!("  {}  ", real_folder())).usable,
        "a pasted path with spaces around it still works"
    );
}

#[test]
fn a_folder_that_is_not_there_says_so() {
    let missing = format!("{}/no-such-templates-folder-xyz", real_folder());
    let root = resolve(&missing);
    assert!(!root.usable, "a folder that does not exist is refused");
    assert!(
        root.problem.contains("does not exist"),
        "and the message says which way it is wrong"
    );
}

#[test]
fn every_pack_path_stays_inside_the_root() {
    let root = resolve(&real_folder());
    assert!(root.usable, "the root under test is usable");

    let ok = pack_path(&root, "SEVILLE");
    assert!(!ok.is_empty(), "an ordinary pack name resolves");
    assert!(ok.starts_with(&clean_path(&root.path)), "inside the root");

    for pack in [
        "..",
        ".",
        "",
        "   ",
        "../evil",
        "../../evil",
        "sub/evil",
        "sub\\evil",
        "C:/windows",
        "/etc",
    ] {
        assert!(
            pack_path(&root, pack).is_empty(),
            "pack \"{pack}\" is refused"
        );
    }
}

#[test]
fn an_unusable_root_yields_no_pack_path_at_all() {
    let empty = resolve("");
    assert!(
        pack_path(&empty, "platforms").is_empty(),
        "no root means no pack path, even for a plausible name"
    );
    assert!(
        pack_path(&empty, "SEVILLE").is_empty(),
        "and not for a real one either"
    );
    let relative = resolve("templates");
    assert!(
        pack_path(&relative, "SEVILLE").is_empty(),
        "and a relative root gives none"
    );
}

#[test]
fn the_qt_runtime_case_specifically() {
    let none = resolve("");
    for folder in [
        "generic",
        "iconengines",
        "imageformats",
        "multimedia",
        "networkinformation",
        "platforminputcontexts",
        "platforms",
        "plugins",
        "position",
        "qml",
        "qmltooling",
        "resources",
    ] {
        assert!(
            pack_path(&none, folder).is_empty(),
            "\"{folder}\" cannot be pushed from an unset root"
        );
    }
}

#[test]
fn a_pack_path_is_cleaned_rather_than_left_odd() {
    let root = resolve(&real_folder());
    assert_eq!(
        pack_path(&root, "SEVILLE"),
        clean_path(&format!("{}/SEVILLE", root.path)),
        "the pack path is the cleaned join of root and name"
    );
}

#[test]
fn a_file_is_not_a_folder() {
    let file = std::env::temp_dir().join(format!("caspar-root-{}.txt", std::process::id()));
    std::fs::write(&file, b"x").unwrap();
    let typed = file.to_string_lossy().to_string();
    assert_eq!(
        resolve(&typed).problem,
        format!("\"{typed}\" is a file, not a folder.")
    );
    std::fs::remove_file(&file).ok();
}
