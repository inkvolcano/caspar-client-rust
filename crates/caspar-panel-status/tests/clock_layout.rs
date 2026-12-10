//! The Clock panel's card geometry against the C++ `ClockWidget` (item 429).
//!
//! `tests/visual/status/run.sh` grabs the real C++ panel for each
//! `tests/visual/status/fixtures/clock*.fixture` and writes every LCD and
//! label rectangle it shows to `tests/visual/status/golden/<name>.txt` (the
//! oracle nightly refreshes them). The content under the tab bar starts at
//! y 24 there; `clock::card_layout` must put every label and digit where
//! the C++ layout put it.

use std::path::{Path, PathBuf};

use caspar_panel_status::clock::{card_layout, ClockSettings};
use chrono::{TimeZone, Utc};

fn visual() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/visual/status")
}

/// Where the dock puts the Clock's content in the panel, as the C++ page
/// does: 1 px gap, 22 px tab bar and 1 px pane frame above, the pane frame
/// and the 1 px page margin at each side. `caspar_ui::dock`'s test
/// `a_ported_panel_frame_is_the_cpp_tab_widget` pins the same numbers on
/// `PanelFrame::for_panel("Clock")`.
const CONTENT_TOP: f32 = 24.0;
const CONTENT_SIDE: f32 = 2.0;

struct Fixture {
    width: f32,
    settings: ClockSettings,
}

fn fixture(name: &str) -> Fixture {
    let text = std::fs::read_to_string(visual().join(format!("fixtures/{name}.fixture"))).unwrap();
    let mut width = 300.0;
    let mut config = std::collections::HashMap::new();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split('|').map(str::trim).collect();
        match f[0] {
            "size" => width = f[1].parse().unwrap(),
            "config" => {
                config.insert(f[1].to_string(), f[2].to_string());
            }
            _ => {}
        }
    }
    let get = |k: &str| config.get(k).map_or("", String::as_str);
    Fixture {
        width,
        settings: ClockSettings::from_config(
            get("ClockTimezone1"),
            get("ClockTimezone2"),
            get("ClockDualMode"),
            get("ClockShowLabels"),
            get("ClockStacked"),
            [None; 3],
        ),
    }
}

/// (text, x, y, w, h) of every rectangle the C++ grab recorded.
fn golden(name: &str) -> Vec<(String, f32, f32, f32, f32)> {
    std::fs::read_to_string(visual().join(format!("golden/{name}.txt")))
        .unwrap()
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let n = |i: usize| f[i].parse::<f32>().unwrap();
            (f[0].to_string(), n(1), n(2), n(3), n(4))
        })
        .collect()
}

#[test]
fn cards_sit_where_clockwidget_puts_them() {
    let summer = Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap();
    for name in [
        "clock",
        "clock-narrow",
        "clock-wide",
        "clock-stacked",
        "clock-single",
    ] {
        let f = fixture(name);
        let height = f.settings.expanded_height() as f32 - 25.0;
        let layout = card_layout(&f.settings, f.width - 2.0 * CONTENT_SIDE, height);
        let cpp = golden(name);

        // The digits: 40x44 LCDs at x 3, 45 and 87 in each frame, y 4.
        let mut ours: Vec<(f32, f32)> = layout
            .cards
            .iter()
            .flat_map(|c| {
                [3.0, 45.0, 87.0].map(|x| {
                    (
                        c.frame.left() + x + CONTENT_SIDE,
                        c.frame.top() + 4.0 + CONTENT_TOP,
                    )
                })
            })
            .collect();
        let mut theirs: Vec<(f32, f32)> = cpp
            .iter()
            .filter(|r| r.0 == "[lcd]" && r.4 == 44.0)
            .map(|r| (r.1, r.2))
            .collect();
        ours.sort_by(|a, b| a.partial_cmp(b).unwrap());
        theirs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(ours, theirs, "{name}: digit LCDs");

        // The zone labels: same place, same height, width within a pixel
        // (at the 200 px minimum Qt gives the second card one more pixel).
        let zones = [f.settings.zone1, f.settings.zone2];
        for (card, zone) in layout.cards.iter().zip(zones) {
            let text = caspar_panel_status::clock::gmt_offset_string(zone.offset_at(summer));
            let found = cpp.iter().find(|r| r.0 == text);
            match (card.label, found) {
                (Some(label), Some(r)) => {
                    assert_eq!(
                        (
                            label.left() + CONTENT_SIDE,
                            label.top() + CONTENT_TOP,
                            label.height()
                        ),
                        (r.1, r.2, r.4),
                        "{name}: label {text}"
                    );
                    assert!(
                        (label.width() - r.3).abs() <= 1.0,
                        "{name}: label {text} width"
                    );
                }
                (None, None) => {}
                (ours, theirs) => panic!("{name}: label {text}: {ours:?} against {theirs:?}"),
            }
        }
    }
}

// difference: panel-status/clocks-turn-over-on-the-second
#[test]
fn the_digits_turn_over_on_the_second() {
    use caspar_panel_status::clock::until_next_second;
    let at = |ms: u32| {
        Utc.with_ymd_and_hms(2026, 12, 10, 12, 34, 56).unwrap()
            + chrono::Duration::milliseconds(ms.into())
    };
    assert_eq!(until_next_second(at(0)).as_millis(), 1000);
    assert_eq!(until_next_second(at(250)).as_millis(), 750);
    assert_eq!(until_next_second(at(999)).as_millis(), 1);
    // Woken a hair early, the panel asks again for the rest.
    let early = Utc.with_ymd_and_hms(2026, 12, 10, 12, 34, 56).unwrap()
        + chrono::Duration::nanoseconds(999_999_000);
    assert_eq!(until_next_second(early).as_micros(), 1);
}
