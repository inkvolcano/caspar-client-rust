//! Building a rundown from the Library with the mouse: clips dragged from
//! the Videos and Images pages land where they are dropped, take the
//! Library's default channel and layer, and name their clip, so the first
//! play sends it. A drop sends nothing to the server.

use crate::common::*;
use eframe::egui::{Key, Modifiers};

#[test]
fn clips_dragged_from_the_library_become_rows_that_play_their_clip() {
    let mut op = Operator::start(vec![
        Clip::movie("AMB", 268),
        Clip::movie("GO1080P25", 250),
        Clip::still("LOGO"),
    ]);
    let mark = op.server.mark();

    // Onto the empty rundown.
    let end = op.rundown_end();
    op.drag_clip("Videos", "AMB", end);
    assert_eq!(op.rundown_rows(), ["AMB, movie, main, channel 1, layer 10"]);

    // The Library's default channel and layer go with the next drop.
    op.set_number("Default channel", 0, 2.0);
    op.set_number("Default video layer", 0, 20.0);
    let end = op.rundown_end();
    op.drag_clip("Videos", "GO1080P25", end);

    // An image dropped on the upper half of the first row goes above it.
    let first = op.row_rect("AMB");
    op.drag_clip(
        "Images",
        "LOGO",
        first.center_top() + eframe::egui::vec2(0.0, 4.0),
    );
    assert_eq!(
        op.rundown_rows(),
        [
            "LOGO, still, main, channel 2, layer 20",
            "AMB, movie, main, channel 1, layer 10",
            "GO1080P25, movie, main, channel 2, layer 20",
        ]
    );
    // Dropping is an edit of the rundown only.
    op.expect_no_more_amcp(mark, &[]);
    let area = op.rundown_area();
    op.snapshot("library_drop", area);

    // Each row plays the clip it was made from, where it was dropped.
    for (row, play) in [
        ("AMB", "PLAY 1-10 \"AMB\" CUT 0 Linear RIGHT"),
        ("GO1080P25", "PLAY 2-20 \"GO1080P25\" CUT 0 Linear RIGHT"),
        ("LOGO", "PLAY 2-20 \"LOGO\" CUT 0 Linear RIGHT"),
    ] {
        op.select_row(row, Modifiers::NONE);
        let mark = op.server.mark();
        op.press(Modifiers::NONE, Key::F2);
        op.expect_amcp(mark, &[play]);
    }
}
