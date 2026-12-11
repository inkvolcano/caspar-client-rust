//! The panels' texts against what the original writes, recorded by
//! `oracle/status_panels`. Cases where the port differs on purpose are listed
//! in DIFFERENCES.md and checked here as differences.

use caspar_common::log_lines;
use caspar_core::events::DurationChangedEvent as DurationChanged;
use caspar_panel_status::clock::{gmt_offset_string, timezone_menu, Zone};
use caspar_panel_status::duration::Duration;
use caspar_panel_status::http_log::{playout_entry, response_entry};
use caspar_panel_status::log_viewer::day_label;
use caspar_panel_status::performance::percent_text;
use caspar_panel_status::server_status::lock_look;
use chrono::{NaiveDate, TimeZone, Utc};

const GOLDEN: &str = include_str!("golden/status_panels.txt");

const LOG: &str = "[2026-11-15 09:38:20.246] [8990] [D] Starting CasparCG Client 2.3.1.fc570e46a6\r\n\
[2026-11-15 09:38:23.785] [8990] [W] QObject::connect: No such slot RundownWidget::tabCloseRequested(int)\r\n\
text before nothing\r\n\
[2026-11-15 09:38:25.001] [8990] [C] Failed to execute sql query: SELECT 1\r\n    second line of the same message\r\n\
[2026-11-15 09:38:27.314] [8990] [X] not a level\n\
[2026-11-15 09:38:27.314] [8990] [F]no space";

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn cases(section: &str) -> Vec<(String, String)> {
    GOLDEN
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '|');
            let (s, input, output) = (parts.next()?, parts.next()?, parts.next()?);
            (s == section).then(|| (unescape(input), unescape(output)))
        })
        .collect()
}

#[test]
fn log_lines_read_and_format_as_the_original() {
    let expected = cases("loglines");
    let entries = log_lines::parse(LOG);
    assert_eq!(entries.len(), expected.len());
    for (entry, (input, output)) in entries.iter().zip(&expected) {
        assert_eq!(&format!("{} {}", entry.time, entry.level), input);
        assert_eq!(&log_lines::format(entry), output);
    }
}

#[test]
fn duration_counts_down_as_the_original_in_drop_frame() {
    let expected = cases("duration-df");
    assert!(!expected.is_empty());
    for (ms, text) in expected {
        let mut d = Duration::new(true);
        d.duration_changed(
            DurationChanged {
                duration: ms.parse().unwrap(),
            },
            0,
        );
        let shown = if ms == "0" {
            d.display(0)
        } else {
            d.total_text()
        };
        assert_eq!(shown, text, "{ms} ms");
    }
}

// difference: panel-status/duration-countdown-without-drop-frame-notation
#[test]
fn duration_without_drop_frame_differs_on_purpose() {
    // The original parses "00:00:00:00" as a QTime, which is invalid, so it
    // shows ":00" whatever the duration. DIFFERENCES.md.
    for (ms, text) in cases("duration") {
        assert_eq!(text, ":00");
        let mut d = Duration::new(false);
        d.duration_changed(
            DurationChanged {
                duration: ms.parse().unwrap(),
            },
            0,
        );
        assert_ne!(d.total_text(), text);
    }
}

#[test]
fn the_timezone_menu_stores_and_reads_back_the_same() {
    let summer = Utc.with_ymd_and_hms(2026, 7, 1, 12, 0, 5).unwrap();
    let expected = cases("tzmenu");
    let menu = timezone_menu();
    assert_eq!(menu.len(), expected.len());
    for ((label, id), (qt_label, qt_out)) in menu.iter().zip(expected) {
        assert_eq!(label, &qt_label);
        assert_eq!(
            format!("{} {}", id, Zone::parse(id).offset_at(summer)),
            qt_out
        );
    }
    for (id, text) in cases("tzlabel") {
        assert_eq!(
            gmt_offset_string(Zone::parse(&id).offset_at(summer)),
            text,
            "{id}"
        );
    }
}

#[test]
fn day_labels_read_as_the_original() {
    let today = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
    for (date, text) in cases("daylabel") {
        assert_eq!(day_label(&format!("Client_{date}.log"), today), text);
    }
}

// difference: panel-status/http-log-lines-keep-n-from
#[test]
fn http_log_lines_match_except_for_resubstitution() {
    for (url, text) in cases("http") {
        let ours = response_entry("09:00:01", "GET", &url, 200, "");
        if url.contains("%3A") {
            // Chained arg() put the status into "%3A". DIFFERENCES.md.
            assert_ne!(ours, text);
            assert_eq!(ours, format!("[09:00:01] GET {url} \u{2192} 200"));
        } else {
            assert_eq!(ours, text);
        }
    }
    for (label, text) in cases("playout") {
        let ours = playout_entry("09:00:01", "PLAY", &label, "Main", 1, 20);
        if label.contains('%') {
            assert_ne!(ours, text);
        } else {
            assert_eq!(ours, text);
        }
    }
}

#[test]
fn percentages_and_lock_countdowns() {
    for (value, text) in cases("percent") {
        assert_eq!(percent_text(value.parse().unwrap()), text, "{value}");
    }
    for (secs, text) in cases("lock") {
        assert_eq!(lock_look(true, true, secs.parse().unwrap()).text, text);
    }
}
