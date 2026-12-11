//! One test per entry of DIFFERENCES.md that no oracle case already pins
//! (work item 219). Each names its entry with a `// difference:` comment;
//! `tools/differences-index.py` lists them in docs/differences-index.md.

use caspar_common::bug_report_rules::{choose_dumps, DumpFile};
use caspar_common::layout_preset::sanitise_name;
use caspar_common::ndi_input_rules;
use caspar_common::qt_json::{self, Json};
use caspar_common::server_config_xml;
use caspar_common::startup_guard::parse_marker;
use chrono::NaiveDate;

// difference: common/lone-utf-16-surrogate-json-reads
#[test]
fn a_lone_surrogate_in_json_reads_as_the_replacement_character() {
    let parsed = qt_json::parse(br#"["\ud800", "a\udc00b", "\ud83d\ude00"]"#).unwrap();
    let Json::Array(values) = parsed else {
        panic!("{parsed:?}")
    };
    assert_eq!(values[0], Json::String("\u{FFFD}".into()));
    assert_eq!(values[1], Json::String("a\u{FFFD}b".into()));
    // A whole pair is still one character.
    assert_eq!(values[2], Json::String("😀".into()));

    // Read as QString::toUtf8 hands it on, the half is a question mark.
    let parsed = qt_json::parse_as_utf8(br#"["\ud800", "a\udc00b", "\ud83d\ude00"]"#).unwrap();
    assert_eq!(
        parsed,
        Json::Array(vec![
            Json::String("?".into()),
            Json::String("a?b".into()),
            Json::String("😀".into()),
        ])
    );
}

// difference: common/n-inside-names-not-re-substituted
#[test]
fn a_percent_in_an_ndi_source_or_transition_is_sent_as_written() {
    let text = ndi_input_rules::command(
        "PLAY",
        1,
        10,
        "CAM %1 (%2)",
        "MIX",
        20,
        "Linear%1",
        "RIGHT",
        false,
    );
    assert_eq!(
        text,
        r#"PLAY 1-10 [NDI] "CAM %1 (%2)" MIX 20 Linear%1 RIGHT"#
    );
}

// difference: common/equal-keys-keep-their-input-order
#[test]
fn dumps_with_the_same_time_keep_their_order() {
    let when = NaiveDate::from_ymd_opt(2026, 12, 1)
        .unwrap()
        .and_hms_opt(10, 0, 0);
    let now = NaiveDate::from_ymd_opt(2026, 12, 2)
        .unwrap()
        .and_hms_opt(10, 0, 0)
        .unwrap();
    let dump = |pid: u32| DumpFile {
        name: format!("casparcg-client.exe.{pid}.dmp"),
        size: 1,
        modified: when,
    };
    for order in [[1, 2, 3], [3, 1, 2], [2, 3, 1]] {
        let chosen = choose_dumps(order.iter().map(|&p| dump(p)).collect(), now, None);
        let names: Vec<_> = chosen.iter().map(|d| d.name.clone()).collect();
        let expected: Vec<_> = order.iter().map(|&p| dump(p).name).collect();
        assert_eq!(names, expected);
    }
}

// difference: common/half-surrogate-pair-becomes-u-fffd
#[test]
fn a_name_cut_inside_an_emoji_ends_in_the_replacement_character() {
    // 59 letters then an emoji: the 60-unit cut falls between its halves.
    let name = format!("{}😀tail", "a".repeat(59));
    let cut = sanitise_name(&name);
    assert_eq!(cut, format!("{}\u{FFFD}", "a".repeat(59)));
    assert_eq!(cut.encode_utf16().count(), 60);
}

// difference: common/config-reader-re-implementation-qxmlstreamreader-not
#[test]
fn an_entity_from_the_internal_subset_is_text_not_markup() {
    let document = server_config_xml::parse(
        r#"<!DOCTYPE configuration [<!ENTITY e "<b>x</b>">]><configuration><a>&e;</a></configuration>"#,
    );
    assert!(document.ok, "{}", document.error);
    let root = document.root.clone();
    assert_eq!(server_config_xml::value(root.as_ref(), "a"), "<b>x</b>");
    assert!(server_config_xml::find(root.as_ref(), "a/b").is_none());
}

// difference: common/invalid-qdatetime-none
#[test]
fn an_unreadable_date_is_none() {
    let marker = parse_marker("pid=12\nwhen=not a date\nbuild=330\n");
    assert!(marker.present);
    assert_eq!(marker.pid, 12);
    assert_eq!(marker.when, None);
    let marker = parse_marker("pid=12\nwhen=2026-12-10T08:00:00\nbuild=330\n");
    assert!(marker.when.is_some());
}

// difference: common/delayed-scroll-default-double-click
#[test]
fn a_pressed_row_scrolls_after_the_default_double_click_interval() {
    use caspar_common::scroll_to::{delayed_auto_scroll_ms, double_click_interval_ms};
    let interval = if cfg!(any(windows, target_os = "macos")) {
        500
    } else {
        400
    };
    assert_eq!(double_click_interval_ms(), interval);
    assert_eq!(delayed_auto_scroll_ms(), interval + 100);
}
