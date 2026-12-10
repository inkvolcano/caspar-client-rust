//! Ported from `tools/test-ograflibrary.cpp`, check for check, with its
//! wording: finding OGraf graphics in a template folder, and naming them in
//! the Library.

use super::*;

#[test]
fn the_name_is_what_the_resolver_will_look_up() {
    assert_eq!(
        item_name_for("l3rd.ograf.json"),
        "l3rd",
        "a manifest at the root becomes its bare name"
    );
    assert_eq!(
        item_name_for("SEVILLE/l3rd.ograf.json"),
        "SEVILLE/l3rd",
        "a manifest in a folder keeps the folder"
    );
    assert_eq!(
        item_name_for("a/b/scoreboard.ograf.json"),
        "a/b/scoreboard",
        "and keeps every folder above it"
    );
}

#[test]
fn the_name_survives_how_the_path_arrives() {
    assert_eq!(
        item_name_for("SEVILLE\\l3rd.ograf.json"),
        "SEVILLE/l3rd",
        "a backslash separator is normalised"
    );
    assert_eq!(
        item_name_for("/l3rd.ograf.json"),
        "l3rd",
        "a leading separator is dropped"
    );
    assert_eq!(
        item_name_for("///l3rd.ograf.json"),
        "l3rd",
        "and so are several"
    );
    assert_eq!(
        item_name_for("L3RD.OGRAF.JSON"),
        "L3RD",
        "an upper-case suffix is still a suffix"
    );
}

#[test]
fn the_library_shows_the_graphics_own_name() {
    assert_eq!(
        display_name_for("Lower 3rd - Name", "SEVILLE/l3rd.ograf.json"),
        "Lower 3rd - Name",
        "the manifest name is preferred"
    );
    assert_eq!(
        display_name_for("", "SEVILLE/l3rd.ograf.json"),
        "l3rd",
        "with no name, the leaf of the path stands in"
    );
    assert_eq!(
        display_name_for("   ", "SEVILLE/l3rd.ograf.json"),
        "l3rd",
        "and a name of only spaces is no name"
    );
    assert_eq!(
        display_name_for("", "l3rd.ograf.json"),
        "l3rd",
        "a manifest at the root falls back to itself"
    );
}

#[test]
fn things_inside_a_graphic_are_not_other_graphics() {
    for name in [
        "node_modules",
        "lib",
        "libs",
        "assets",
        "fonts",
        "images",
        "img",
        ".git",
        ".svn",
    ] {
        assert!(
            is_ignored_directory(name),
            "\"{name}\" is not descended into"
        );
    }
    assert!(is_ignored_directory("Node_Modules"), "case does not matter");
    assert!(is_ignored_directory("LIB"), "in either direction");
    assert!(is_ignored_directory(".vscode"), "a dot folder is skipped");
    assert!(
        !is_ignored_directory("SEVILLE"),
        "an ordinary folder is entered"
    );
    assert!(
        !is_ignored_directory("lower-thirds"),
        "and so is a plausible one"
    );
    assert!(
        !is_ignored_directory("library"),
        "a name merely starting with lib is not lib"
    );
}

#[test]
fn the_walk_is_capped() {
    assert!(
        max_depth() >= 2,
        "deep enough to find a graphic in its own folder"
    );
    assert!(max_depth() <= 4, "shallow enough not to walk an asset tree");
    assert!(max_graphics() >= 100, "room for a real estate of graphics");
    assert!(
        max_graphics() <= 5000,
        "but a ceiling, so a wrong folder cannot fill the Library"
    );
}

#[test]
fn a_name_and_a_path_round_trip_together() {
    let cases = [
        ("l3rd.ograf.json", "Lower 3rd", "l3rd"),
        ("SEVILLE/l3rd.ograf.json", "Lower 3rd", "SEVILLE/l3rd"),
        ("SEVILLE/l3rd.ograf.json", "", "SEVILLE/l3rd"),
        (
            "scoreboard/manifest.ograf.json",
            "Scoreboard",
            "scoreboard/manifest",
        ),
    ];
    for (path, manifest_name, item) in cases {
        assert_eq!(
            item_name_for(path),
            item,
            "\"{path}\" resolves to \"{item}\""
        );
        assert!(
            !display_name_for(manifest_name, path).is_empty(),
            "\"{path}\" has something to show"
        );
    }
}

#[test]
fn a_short_name_has_no_suffix_to_strip() {
    assert_eq!(item_name_for("json"), "json");
    assert_eq!(strip_suffix_ci("x.Ograf.Json", ".ograf.json"), Some("x"));
}
