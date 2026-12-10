//! Every dialog opens as the original's does: modal or not, its size, the
//! smallest it can be made, fixed or not (`caspar_common::dialog_behaviour`),
//! and where Qt's `QDialog::adjustPosition` puts it
//! (`os_window::adjust_position`), against what the C++ client did under
//! Xvfb (tests/golden/dialog_behaviour.golden, written by
//! oracle/dialog_behaviour/build.sh).

use std::collections::HashMap;

const GOLDEN: &str = include_str!("golden/dialog_behaviour.golden");

#[derive(Default, Debug)]
struct Recorded {
    modal: bool,
    size: (f32, f32),
    minimum: (f32, f32),
    hint: (f32, f32),
    maximum: (f32, f32),
    parent: Option<(f32, f32, f32, f32)>,
    top_left: (f32, f32),
    focus: String,
    default: String,
    enter: String,
    esc: String,
    reopened: String,
}

fn pair(text: &str, sep: char) -> (f32, f32) {
    let text = text.replace("max", "M");
    let (a, b) = text
        .split_once(sep)
        .unwrap_or_else(|| panic!("pair in {text:?}"));
    let num = |v: &str| {
        if v == "M" {
            f32::INFINITY
        } else {
            v.trim().parse().unwrap()
        }
    };
    (num(a), num(b))
}

fn recorded() -> HashMap<String, Recorded> {
    let mut all = HashMap::new();
    let mut name = None;
    let mut r = Recorded::default();
    for line in GOLDEN.lines() {
        if let Some(rest) = line.strip_prefix('[') {
            name = Some(rest.split(']').next().unwrap().to_string());
            r = Recorded::default();
        } else if line.is_empty() {
            if let Some(name) = name.take() {
                all.insert(name, std::mem::take(&mut r));
            }
        } else if let Some(v) = line.strip_prefix("modal ") {
            r.modal = v == "yes";
        } else if let Some(v) = line.strip_prefix("size grip ") {
            assert_eq!(v, "no", "no dialog of the original has a size grip");
        } else if let Some(v) = line.strip_prefix("size ") {
            r.size = pair(v, 'x');
        } else if let Some(v) = line.strip_prefix("minimum ") {
            let (min, hint) = v.split_once(" hint ").unwrap();
            r.minimum = pair(min, 'x');
            r.hint = pair(hint, 'x');
        } else if let Some(v) = line.strip_prefix("maximum ") {
            r.maximum = pair(v, 'x');
        } else if let Some(v) = line.strip_prefix("parent geometry ") {
            let (at, size) = v.split_once(' ').unwrap();
            let (x, y) = pair(at, ',');
            let (w, h) = pair(size, 'x');
            r.parent = Some((x, y, w, h));
        } else if let Some(v) = line.strip_prefix("centre from screen ") {
            r.top_left = pair(v.split(" top-left ").nth(1).unwrap(), ',');
        } else if let Some(v) = line.strip_prefix("focus ") {
            r.focus = v.to_string();
        } else if let Some(v) = line.strip_prefix("default ") {
            r.default = v.to_string();
        } else if let Some(v) = line.strip_prefix("enter: ") {
            r.enter = v.to_string();
        } else if let Some(v) = line.strip_prefix("esc: ") {
            r.esc = v.to_string();
        } else if let Some(v) = line.strip_prefix("reopened ") {
            r.reopened = v.to_string();
        }
    }
    all
}

#[test]
fn every_dialog_opens_at_the_originals_size_and_modality() {
    let all = recorded();
    for b in caspar_common::dialog_behaviour::ALL {
        let r = all
            .get(b.name)
            .unwrap_or_else(|| panic!("{} not in the golden file", b.name));
        assert_eq!(b.modal, r.modal, "{}: modal", b.name);
        assert_eq!((b.size[0], b.size[1]), r.size, "{}: size", b.name);
        let fixed = r.maximum == r.minimum && r.maximum.0.is_finite();
        assert_eq!(b.fixed, fixed, "{}: fixed size", b.name);
        // A fixed size wins over the layout's hint (the Server dialog's hint
        // is wider than its fixed size: Qt clips it).
        let min = if fixed {
            r.minimum
        } else {
            (r.minimum.0.max(r.hint.0), r.minimum.1.max(r.hint.1))
        };
        assert_eq!((b.min[0], b.min[1]), min, "{}: smallest size", b.name);
    }
}

#[test]
fn every_dialog_of_the_original_has_a_row() {
    let all = recorded();
    let listed: Vec<&str> = caspar_common::dialog_behaviour::ALL
        .iter()
        .map(|b| b.name)
        .collect();
    // Not in the table: the Live panel's own window (LiveDialog, the Live
    // panel's), the QInputDialogs (caspar_common::dialog::input_box sizes
    // them to their contents, as Qt does), and the parent-at-the-edge case.
    for name in all.keys() {
        let elsewhere = name == "live" || name.starts_with("input-") || name.ends_with("-at-edge");
        assert!(
            elsewhere || listed.contains(&name.as_str()),
            "{name}: no row in dialog_behaviour"
        );
    }
}

#[test]
fn no_dialog_keeps_where_it_was_moved_or_its_size() {
    // A new QDialog each time: centred again, at its size again (a fixed
    // one cannot be resized, so its size is the same either way).
    for (name, r) in recorded() {
        if name.ends_with("-at-edge") {
            continue;
        }
        assert!(
            r.reopened.starts_with("moved reset"),
            "{name}: {}",
            r.reopened
        );
    }
}

#[test]
fn esc_closes_every_dialog() {
    for (name, r) in recorded() {
        if name.ends_with("-at-edge") {
            continue;
        }
        assert_eq!(r.esc, "finished rejected; open no", "{name}");
    }
}

#[cfg(feature = "egui")]
#[test]
fn dialogs_are_placed_where_qt_places_them() {
    use caspar_common::os_window::adjust_position;
    use egui::{Pos2, Rect, Vec2};
    // Xvfb: no window manager, so no frames, so Qt's 10 x 40 guess; the
    // screen is 1920 x 1080.
    let desk = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
    let mut checked = 0;
    for (name, r) in recorded() {
        let Some((x, y, w, h)) = r.parent else {
            continue;
        };
        let parent = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
        let size = Vec2::new(r.size.0, r.size.1);
        let at = adjust_position(parent, Vec2::ZERO, size, Some(desk));
        assert_eq!((at.x, at.y), r.top_left, "{name}");
        checked += 1;
    }
    assert!(checked >= 28, "{checked}");
    // With a real frame (8 x 31 on Windows 10/11) the contents are centred
    // exactly on the opener's contents.
    let parent = Rect::from_min_size(Pos2::new(60.0, 40.0), Vec2::new(1200.0, 700.0));
    let at = adjust_position(
        parent,
        Vec2::new(8.0, 31.0),
        Vec2::new(400.0, 200.0),
        Some(desk),
    );
    assert_eq!(at + Vec2::new(8.0, 31.0), Pos2::new(460.0, 290.0));
}
