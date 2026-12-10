//! `RundownItemFactory` (`src/Widgets/Rundown/RundownItemFactory.cpp`) and
//! the widget constructors it calls (`Rundown*Widget.cpp`).
//!
//! `tests/golden/item_factory.types` is written by
//! `oracle/item_factory/build.sh`: the `Rundown::` constants the original
//! factory tests, in order, printed from the compiled original `Global.h`.

use caspar_commands::item_factory::{self, FactorySettings, LibraryItem};
use caspar_commands::item_types;
use caspar_commands::Command;

const TYPES: &str = include_str!("golden/item_factory.types");

fn item(item_type: &str) -> LibraryItem {
    LibraryItem {
        item_type: item_type.to_string(),
        device_name: "Server A".to_string(),
        label: "folder/Opener".to_string(),
        name: "FOLDER/OPENER".to_string(),
        timecode: "00:00:10:05".to_string(),
    }
}

#[test]
fn makes_exactly_the_original_types_in_its_order() {
    let original: Vec<&str> = TYPES.lines().collect();
    let port: Vec<&str> = item_factory::types().collect();
    assert_eq!(port, original);
}

#[test]
fn every_original_type_makes_a_row_of_that_type() {
    for t in TYPES.lines() {
        let row = item_factory::create(&item(t), FactorySettings::default())
            .unwrap_or_else(|| panic!("no row for {t}"));
        assert_eq!(row.item_type, t);
        assert_eq!(row.device_name, "Server A");
        assert_eq!(row.label, "folder/Opener");
        assert_eq!(row.name, "FOLDER/OPENER");
        assert_eq!(row.color, item_types::default_color(t));
        assert!(row.children.is_empty());
        assert!(!row.expanded);
    }
}

#[test]
fn group_and_unknown_types_make_nothing() {
    // The factory has no GROUP branch and returns NULL for anything else,
    // compared case-sensitively.
    for t in ["GROUP", "", "movie", "Movie", "UNKNOWN", " MOVIE"] {
        assert!(
            item_factory::create(&item(t), FactorySettings::default()).is_none(),
            "{t:?}"
        );
        assert!(!item_factory::knows(t), "{t:?}");
    }
}

#[test]
fn media_rows_take_the_library_name() {
    let settings = FactorySettings::default();
    let name = |t: &str| -> String {
        match item_factory::create(&item(t), settings).unwrap().command {
            Command::Audio(c) => c.audio_name().to_string(),
            Command::ImageScroller(c) => c.image_scroller_name().to_string(),
            Command::Movie(c) => c.video_name().to_string(),
            Command::Still(c) => c.image_name().to_string(),
            Command::Template(c) => c.template_name().to_string(),
            other => panic!("{t} made {other:?}"),
        }
    };
    for t in ["AUDIO", "IMAGESCROLLER", "MOVIE", "STILL", "TEMPLATE"] {
        assert_eq!(name(t), "FOLDER/OPENER", "{t}");
    }
}

#[test]
fn other_rows_keep_the_command_defaults() {
    let skip = ["AUDIO", "IMAGESCROLLER", "MOVIE", "STILL", "TEMPLATE"];
    for t in TYPES.lines().filter(|t| !skip.contains(t)) {
        let row = item_factory::create(&item(t), FactorySettings::default()).unwrap();
        assert_eq!(Some(row.command), Command::for_item_type(t), "{t}");
    }
}

#[test]
fn movie_rows_freeze_on_load_from_the_setting_and_keep_the_timecode() {
    for on in [false, true] {
        let settings = FactorySettings::from_config(|name| {
            if name == "UseFreezeOnLoad" && on {
                "true".to_string()
            } else {
                String::new()
            }
        });
        let row = item_factory::create(&item("MOVIE"), settings).unwrap();
        let Command::Movie(c) = &row.command else {
            panic!("not a movie command")
        };
        assert_eq!(c.freeze_on_load(), on);
        assert_eq!(row.timecode, "00:00:10:05");
    }
    // Only the movie widget keeps the timecode.
    let row = item_factory::create(&item("STILL"), FactorySettings::default()).unwrap();
    assert_eq!(row.timecode, "");
}

#[test]
fn freeze_setting_must_be_exactly_true() {
    for value in ["True", "1", "yes", " true"] {
        let s = FactorySettings::from_config(|_| value.to_string());
        assert!(!s.use_freeze_on_load, "{value:?}");
    }
}
