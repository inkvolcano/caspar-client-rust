//! Replays `tests/golden/scroll_to.golden` (oracle/scroll_to/build.sh): where
//! Qt 6.4 scrolls the client's trees and plain text logs (work item 424).

use caspar_common::scroll_to::{
    after_rebuild, double_click_interval_ms, log_viewer_after_refresh, per_item_range,
    tree_offset_per_item, tree_per_item, tree_rows, ScrollHint,
};
use std::collections::HashMap;

const GOLDEN: &str = include_str!("golden/scroll_to.golden");

/// `key=value` fields of a line, and what comes after `->`.
fn fields(line: &str) -> (HashMap<&str, &str>, Vec<&str>) {
    let (left, right) = line.split_once(" -> ").expect("a result");
    let mut map = HashMap::new();
    for part in left.split(' ').skip(1) {
        if let Some((k, v)) = part.split_once('=') {
            map.insert(k, v);
        }
    }
    (map, right.split(' ').collect())
}

fn int(map: &HashMap<&str, &str>, key: &str) -> i64 {
    map[key].parse().unwrap_or_else(|_| panic!("{key}"))
}

fn heights(text: &str) -> Vec<i64> {
    text.split(',').map(|h| h.parse().unwrap()).collect()
}

fn lines(kind: &str) -> Vec<&'static str> {
    let found: Vec<_> = GOLDEN
        .lines()
        .filter(|l| l.split(' ').next() == Some(kind))
        .collect();
    assert!(!found.is_empty(), "no {kind} cases");
    found
}

/// The view's own maximum is checked too: Rust works it out from the rows.
fn check_max(map: &HashMap<&str, &str>, h: &[i64]) {
    let total: i64 = h.iter().sum();
    assert_eq!(
        (total - int(map, "viewport")).max(0),
        int(map, "max"),
        "maximum"
    );
}

#[test]
fn scroll_to_every_hint_like_qtreeview() {
    for line in lines("tree") {
        let (map, out) = fields(line);
        let h = heights(map["heights"]);
        check_max(&map, &h);
        let hint = match map["hint"] {
            "E" => ScrollHint::EnsureVisible,
            "T" => ScrollHint::PositionAtTop,
            "B" => ScrollHint::PositionAtBottom,
            "C" => ScrollHint::PositionAtCenter,
            other => panic!("{other}"),
        };
        let got = tree_rows(
            &h,
            int(&map, "row") as usize,
            int(&map, "value"),
            int(&map, "viewport"),
            hint,
        );
        assert_eq!(got.to_string(), out[0], "{line}");
    }
}

fn hint(text: &str) -> ScrollHint {
    match text {
        "E" => ScrollHint::EnsureVisible,
        "T" => ScrollHint::PositionAtTop,
        "B" => ScrollHint::PositionAtBottom,
        "C" => ScrollHint::PositionAtCenter,
        other => panic!("{other}"),
    }
}

#[test]
fn scroll_to_every_hint_per_item_like_qtreeview() {
    let mut uniform = 0;
    for line in lines("item") {
        let (map, out) = fields(line);
        let h = heights(map["heights"]);
        let viewport = int(&map, "viewport");
        assert_eq!(
            per_item_range(&h, viewport),
            (int(&map, "max"), int(&map, "page")),
            "{line}"
        );
        let row = int(&map, "row") as usize;
        let value = int(&map, "value");
        let got = tree_per_item(&h, row, value, viewport, hint(map["hint"]));
        assert_eq!(got.to_string(), out[0], "{line}");
        // The Library's rows are all one height: the same in egui offsets.
        if h.iter().all(|&x| x == h[0]) {
            uniform += 1;
            let next = tree_offset_per_item(
                row,
                h.len(),
                h[0] as f32,
                (value * h[0]) as f32,
                viewport as f32,
                hint(map["hint"]),
            )
            .map_or(value, |y| y as i64 / h[0]);
            assert_eq!(next.to_string(), out[0], "{line}");
        }
    }
    assert!(uniform > 100, "{uniform}");
}

#[test]
fn a_new_current_row_is_ensured_visible_shown_or_on_show() {
    for kind in ["current", "hidden"] {
        for line in lines(kind) {
            let (map, out) = fields(line);
            let h = heights(map["heights"]);
            let row = int(&map, "row") as usize;
            // Row 0 was current already: no change, no scroll.
            let expected = if row == 0 {
                int(&map, "value")
            } else {
                tree_rows(
                    &h,
                    row,
                    int(&map, "value"),
                    int(&map, "viewport"),
                    ScrollHint::EnsureVisible,
                )
            };
            if kind == "hidden" {
                // Nothing moves while the tree is hidden.
                assert_eq!(int(&map, "hidden"), int(&map, "value"), "{line}");
            }
            assert_eq!(out[0], expected.to_string(), "{line}");
        }
    }
}

#[test]
fn a_pressed_row_scrolls_into_view_only_after_the_delay() {
    assert!(GOLDEN.starts_with(&format!("doubleClickInterval {}\n", 400)));
    if cfg!(target_os = "linux") {
        assert_eq!(double_click_interval_ms(), 400);
    }
    for kind in ["press", "key"] {
        for line in lines(kind) {
            let (map, out) = fields(line);
            let h = heights(map["heights"]);
            let value = int(&map, "value");
            // Not on the press, the release, or just before the timer.
            for at in ["press", "release", "before"] {
                assert_eq!(int(&map, at), value, "{line}");
            }
            let expected = if kind == "key" {
                // A key press stops the delayed scroll.
                value
            } else {
                tree_rows(
                    &h,
                    int(&map, "row") as usize,
                    value,
                    int(&map, "viewport"),
                    ScrollHint::EnsureVisible,
                )
            };
            assert_eq!(out[0], expected.to_string(), "{line}");
        }
    }
}

#[test]
fn rebuilt_rows_keep_the_scroll_value() {
    for line in lines("restore") {
        let (map, out) = fields(line);
        let after = heights(map["after"]);
        let new_max = (after.iter().sum::<i64>() - int(&map, "viewport")).max(0);
        assert_eq!(out[1], format!("max={new_max}"), "{line}");
        assert_eq!(
            out[0],
            after_rebuild(int(&map, "value"), new_max).to_string(),
            "{line}"
        );
    }
    for line in lines("refill") {
        let (map, out) = fields(line);
        assert_eq!(out[0], map["value"], "{line}");
        // No row is current after a Library refill.
        assert_eq!(out[1], "current=-1", "{line}");
    }
}

#[test]
fn log_viewer_follows_near_the_end_or_jumps_to_the_top() {
    for line in lines("log") {
        let (map, out) = fields(line);
        let new_max: i64 = out[1].trim_start_matches("max=").parse().unwrap();
        let expected = log_viewer_after_refresh(int(&map, "value"), int(&map, "max"), new_max);
        let got: i64 = out[0].parse().unwrap();
        if expected == 0 {
            assert_eq!(got, 0, "{line}");
        } else {
            // `moveCursor(End)` brings the last line fully into view, which
            // is the maximum or one line short of it when the bottom line
            // is cut by the view: the end either way.
            assert!(got == expected || got == expected - 1, "{line}");
        }
        // Already there when refreshView returns.
        assert_eq!(out[2], format!("sync={got}"), "{line}");
    }
}

#[test]
fn http_log_always_goes_to_the_bottom() {
    for line in lines("http") {
        let (_, out) = fields(line);
        assert_eq!(out[1], format!("max={}", out[0]), "{line}");
    }
}
