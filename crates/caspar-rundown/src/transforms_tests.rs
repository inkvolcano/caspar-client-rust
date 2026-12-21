// Absorb and Extract Transforms on BasicCommand. The byte-for-byte checks
// against the original run on caspar-commands' Command in
// tests/transforms_golden.rs; these state the rules and the deliberate
// differences.

use super::*;
use crate::testkit::*;
use crate::Effect;

/// A rundown from an outline, with rows retyped: `("m", "MOVIE")` makes the
/// row labelled m a movie.
fn rundown(outline: &str, kinds: &[(&str, &str)]) -> R {
    let mut r = build(outline);
    for &(label, type_name) in kinds {
        let row = id(&r, label);
        r.tree_mut().node_mut(row).item.type_name = type_name.to_string();
    }
    r
}

fn set(r: &mut R, label: &str, values: &[Transform]) {
    cmd(r, label).transforms = values.to_vec();
}

fn types_in(r: &R, group: &str) -> Vec<String> {
    let g = id(r, group);
    r.tree()
        .children(Some(g))
        .iter()
        .map(|&c| r.tree().item(c).type_name.clone())
        .collect()
}

fn statuses(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Statusbar { message, .. } => Some(message.clone()),
            _ => None,
        })
        .collect()
}

const FILL: Transform = Transform::Fill {
    x: 0.25,
    y: 0.5,
    scale_x: 0.5,
    scale_y: 0.5,
    mipmap: true,
};

// ----- absorb -----

#[test]
fn absorb_takes_transform_rows_on_the_same_layer_and_removes_them() {
    let mut r = rundown(
        "G[o f m x]",
        &[
            ("o", "OPACITY"),
            ("f", "FILL"),
            ("m", "MOVIE"),
            ("x", "SEPARATOR"),
        ],
    );
    set(&mut r, "o", &[Transform::Opacity(0.5)]);
    set(&mut r, "f", &[FILL]);
    pick(&mut r, "m");
    assert_eq!(r.absorb_transforms(), Some(2));
    assert_eq!(outline(&r), "G[m x]");
    assert_eq!(
        cmd(&mut r, "m").transforms,
        vec![Transform::Opacity(0.5), FILL]
    );
    let effects = r.take_effects();
    assert_eq!(statuses(&effects), ["Absorbed 2 transform(s) into item"]);
    assert!(effects.contains(&Effect::StructureChanged));
}

#[test]
fn absorb_leaves_rows_on_another_channel_or_layer() {
    let mut r = rundown(
        "G[a b c m]",
        &[
            ("a", "OPACITY"),
            ("b", "OPACITY"),
            ("c", "OPACITY"),
            ("m", "STILL"),
        ],
    );
    cmd(&mut r, "a").channel = 2;
    cmd(&mut r, "b").videolayer = 20;
    pick(&mut r, "m");
    assert_eq!(r.absorb_transforms(), Some(1));
    assert_eq!(outline(&r), "G[a b m]");
}

// difference: rundown/absorb-extract-compare-copy-effective-channel
#[test]
fn absorb_compares_the_effective_channel_like_get_channel() {
    let mut r = rundown("G[a m]", &[("a", "OPACITY"), ("m", "MOVIE")]);
    cmd(&mut r, "a").channel = 3;
    cmd(&mut r, "m").channel_override = 3;
    pick(&mut r, "m");
    assert_eq!(r.absorb_transforms(), Some(1));
}

#[test]
fn a_later_row_of_a_kind_wins_and_disabled_rows_count() {
    let mut r = rundown(
        "G[a m b]",
        &[("a", "OPACITY"), ("m", "TEMPLATE"), ("b", "OPACITY")],
    );
    set(&mut r, "a", &[Transform::Opacity(0.2)]);
    set(&mut r, "b", &[Transform::Opacity(0.7)]);
    cmd(&mut r, "b").disabled = true;
    pick(&mut r, "m");
    assert_eq!(r.absorb_transforms(), Some(2));
    assert_eq!(cmd(&mut r, "m").transforms, vec![Transform::Opacity(0.7)]);
}

#[test]
fn a_transform_row_with_no_value_of_its_own_absorbs_its_default() {
    let mut r = rundown("G[a m]", &[("a", "VOLUME"), ("m", "AUDIO")]);
    pick(&mut r, "m");
    r.absorb_transforms();
    assert_eq!(cmd(&mut r, "m").transforms, vec![Transform::Volume(1.0)]);
}

#[test]
fn absorb_only_looks_at_the_items_own_group() {
    let mut r = rundown(
        "a G[m H[b]]",
        &[("a", "OPACITY"), ("m", "MOVIE"), ("b", "OPACITY")],
    );
    pick(&mut r, "m");
    assert_eq!(r.absorb_transforms(), Some(0));
    assert_eq!(outline(&r), "a G[m H[b]]");
    assert!(r.take_effects().is_empty());
    assert_eq!(r.undo_stack().count(), 0);
}

#[test]
fn absorb_does_nothing_at_top_level_or_on_a_row_that_is_not_media() {
    let mut r = rundown("a m G[b c]", &[("m", "MOVIE")]);
    pick(&mut r, "m");
    assert_eq!(r.absorb_transforms(), None);
    pick(&mut r, "c");
    assert_eq!(r.absorb_transforms(), None);
    r.set_current(None);
    assert_eq!(r.absorb_transforms(), None);
    assert_eq!(outline(&r), "a m G[b c]");
}

// difference: rundown/absorb-extract-transforms-undo-steps
#[test]
fn absorb_is_one_undo_step() {
    let mut r = rundown(
        "G[a m b]",
        &[("a", "OPACITY"), ("m", "MOVIE"), ("b", "FILL")],
    );
    pick(&mut r, "m");
    r.absorb_transforms();
    assert_eq!(r.undo_stack().count(), 1);
    assert!(r.undo());
    assert_eq!(outline(&r), "G[a m b]");
    assert!(cmd(&mut r, "m").transforms.is_empty());
}

// ----- extract -----

// difference: rundown/extracted-fill-keeps-mipmap
// difference: rundown/extract-transforms-status-line-counts-commit
// difference: rundown/rows-extract-makes-read-volume-saturation
#[test]
fn extract_puts_rows_above_the_item_last_first_with_a_commit() {
    let mut r = rundown("G[x m]", &[("m", "MOVIE")]);
    set(
        &mut r,
        "m",
        &[
            Transform::Volume(0.5),
            Transform::Opacity(0.25),
            FILL,
            Transform::Rotation(45.0),
            Transform::Brightness(1.5),
            Transform::Contrast(0.75),
            Transform::Saturation(0.0),
        ],
    );
    cmd(&mut r, "m").channel = 2;
    cmd(&mut r, "m").videolayer = 30;
    pick(&mut r, "m");
    assert_eq!(r.extract_transforms(), Some(8));
    assert_eq!(
        types_in(&r, "G"),
        [
            "OPACITY", // x
            "ANCHOR",  // the middle the rotation turned about
            "VOLUME",
            "SATURATION",
            "CONTRAST",
            "BRIGHTNESS",
            "ROTATION",
            "OPACITY",
            "FILL",
            "COMMIT",
            "MOVIE"
        ]
    );
    assert!(cmd(&mut r, "m").transforms.is_empty());
    assert_eq!(
        statuses(&r.take_effects()),
        ["Extracted 9 transform(s) from item"]
    );

    let g = id(&r, "G");
    let rows = r.tree().children(Some(g)).to_vec();
    let fill = r.tree().item(rows[8]);
    assert_eq!((fill.label.as_str(), fill.name.as_str()), ("FILL", "FILL"));
    assert_eq!(fill.device_name, "srv");
    assert_eq!(fill.command.transforms, vec![FILL]);
    for &row in &rows[1..10] {
        let c = r.tree().command(row);
        assert_eq!((c.channel, c.videolayer), (2, 30));
    }
    assert_eq!(r.current(), Some(id(&r, "m")));
}

// difference: rundown/absorb-extract-compare-copy-effective-channel
#[test]
fn extract_takes_the_effective_channel_as_the_new_rows_channel() {
    let mut r = rundown("G[m]", &[("m", "MOVIE")]);
    set(&mut r, "m", &[Transform::Opacity(0.5)]);
    cmd(&mut r, "m").channel_override = 4;
    pick(&mut r, "m");
    r.extract_transforms();
    let g = id(&r, "G");
    let first = r.tree().children(Some(g))[0];
    assert_eq!(r.tree().command(first).channel, 4);
}

// difference: rundown/extract-transforms-keeps-what-cannot-make
#[test]
fn extract_makes_rows_of_clip_crop_and_anchor_too() {
    // The original cleared these three without making rows for them.
    let clip = Transform::Clip {
        x: 0.1,
        y: 0.1,
        width: 0.5,
        height: 0.5,
    };
    let crop = Transform::Crop {
        left: 0.1,
        top: 0.0,
        right: 1.0,
        bottom: 1.0,
    };
    let anchor = Transform::Anchor { x: 0.25, y: 0.75 };
    let mut r = rundown("G[m]", &[("m", "MOVIE")]);
    set(&mut r, "m", &[clip, crop, anchor, FILL]);
    pick(&mut r, "m");
    assert_eq!(r.extract_transforms(), Some(4));
    assert_eq!(
        types_in(&r, "G"),
        ["ANCHOR", "CROP", "CLIP", "FILL", "COMMIT", "MOVIE"]
    );
    assert!(cmd(&mut r, "m").transforms.is_empty());
}

// difference: rundown/extracted-rotation-stays-in-place
#[test]
fn an_extracted_rotation_brings_the_anchor_and_fill_it_played_with() {
    let mut r = rundown("G[m]", &[("m", "MOVIE")]);
    set(&mut r, "m", &[Transform::Rotation(45.0)]);
    pick(&mut r, "m");
    assert_eq!(r.extract_transforms(), Some(3));
    assert_eq!(
        types_in(&r, "G"),
        ["ANCHOR", "ROTATION", "FILL", "COMMIT", "MOVIE"]
    );
    let rows = r.tree().children(Some(id(&r, "G"))).to_vec();
    assert_eq!(
        r.tree().command(rows[0]).transforms,
        [Transform::Anchor { x: 0.5, y: 0.5 }]
    );
    assert_eq!(
        r.tree().command(rows[2]).transforms,
        [Transform::Fill {
            x: 0.5,
            y: 0.5,
            scale_x: 1.0,
            scale_y: 1.0,
            mipmap: false
        }]
    );
}

#[test]
fn extract_does_nothing_without_transforms_at_top_level_or_on_other_rows() {
    let mut r = rundown("m G[n o]", &[("m", "MOVIE"), ("n", "MOVIE")]);
    set(&mut r, "m", &[Transform::Opacity(0.5)]);
    pick(&mut r, "m");
    assert_eq!(r.extract_transforms(), None);
    pick(&mut r, "n");
    assert_eq!(r.extract_transforms(), None);
    pick(&mut r, "o");
    assert_eq!(r.extract_transforms(), None);
    assert!(r.take_effects().is_empty());
}

// difference: rundown/absorb-extract-transforms-undo-steps
#[test]
fn extract_is_one_undo_step() {
    let mut r = rundown("G[m]", &[("m", "MOVIE")]);
    set(
        &mut r,
        "m",
        &[Transform::Opacity(0.5), Transform::Volume(0.0)],
    );
    pick(&mut r, "m");
    r.extract_transforms();
    assert_eq!(r.undo_stack().count(), 1);
    assert!(r.undo());
    assert_eq!(types_in(&r, "G"), ["MOVIE"]);
    assert_eq!(cmd(&mut r, "m").transforms.len(), 2);
}

#[test]
fn absorbing_what_was_extracted_gives_the_item_back() {
    let mut r = rundown("G[m]", &[("m", "MOVIE")]);
    let values = vec![FILL, Transform::Opacity(0.5), Transform::Volume(0.25)];
    set(&mut r, "m", &values);
    pick(&mut r, "m");
    r.extract_transforms();
    r.absorb_transforms();
    // The Commit is not a transform row and stays.
    assert_eq!(types_in(&r, "G"), ["COMMIT", "MOVIE"]);
    let mut got = cmd(&mut r, "m").transforms.clone();
    got.sort_by_key(Transform::extract_rank);
    assert_eq!(got, values);
}
