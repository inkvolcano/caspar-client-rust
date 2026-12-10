//! Grouping rows and playing the group with Auto Play: two images, each
//! given a duration in the Inspector, are grouped with Ctrl+G; the group's
//! Auto Play is ticked; F2 on the group plays the first image, and the
//! second follows on its own when the first one's duration is over.

use std::time::Instant;

use crate::common::*;
use eframe::egui::{Key, Modifiers};

#[test]
fn a_grouped_autoplay_chain_hands_over_when_each_duration_ends() {
    // Settings > "Duration in: Milliseconds" saved once. A new database has
    // no DurationUnit row at all (Schema.sql starts at version 239, past
    // ChangeScript-232 that adds it; docs/known-issues-in-cpp-client.md),
    // and then the rows show a duration in frames while it plays in
    // milliseconds, in the C++ client and here.
    let mut op = Operator::start_with(
        vec![Clip::still("ONE"), Clip::still("TWO")],
        &[("DurationUnit", "Milliseconds")],
    );
    for clip in ["ONE", "TWO"] {
        let end = op.rundown_end();
        op.drag_clip("Images", clip, end);
        op.select_row(clip, Modifiers::NONE);
        // The row's own Duration (the Inspector's first), in milliseconds.
        op.set_number("Duration", 0, 700.0);
    }

    op.select_row("ONE", Modifiers::NONE);
    op.select_row("TWO", Modifiers::SHIFT);
    op.press(ctrl(), Key::G);
    let rows = op.rundown_rows();
    assert_eq!(rows.len(), 3, "a group and its two rows: {rows:?}");
    let group = rows[0].clone();
    assert!(group.starts_with("Group"), "{rows:?}");
    assert!(
        rows[1].starts_with("ONE") && rows[2].starts_with("TWO"),
        "{rows:?}"
    );

    op.select_row("Group", Modifiers::NONE);
    op.toggle("Auto play");
    assert!(op.is_ticked("Auto play"));
    let area = op.rundown_area();
    op.snapshot("group_autoplay", area);

    let mark = op.server.mark();
    let started = Instant::now();
    op.press(Modifiers::NONE, Key::F2);
    op.expect_amcp(
        mark,
        &[
            "PLAY 1-10 \"ONE\" CUT 0 Linear RIGHT",
            "PLAY 1-10 \"TWO\" CUT 0 Linear RIGHT",
        ],
    );
    // The hand-over waits for the first image's 700 ms.
    assert!(
        started.elapsed().as_millis() >= 650,
        "TWO played after {:?}",
        started.elapsed()
    );
}
