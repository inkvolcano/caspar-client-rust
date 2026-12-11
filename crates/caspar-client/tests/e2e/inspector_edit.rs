//! Editing a row in the Inspector: the label, target, channel, layer,
//! transition duration and Loop typed or set there show on the row at once
//! and go out with the next play.

use crate::common::*;
use eframe::egui::{accesskit::Role, Key, Modifiers};

#[test]
fn what_is_edited_in_the_inspector_is_what_plays() {
    let mut op = Operator::start(vec![Clip::movie("AMB", 268), Clip::movie("GO1080P25", 250)]);
    let end = op.rundown_end();
    op.drag_clip("Videos", "AMB", end);
    op.select_row("AMB", Modifiers::NONE);
    // The Inspector shows the selected row.
    assert_eq!(op.value_of(Role::TextInput, "Label", 0), "AMB");
    assert_eq!(op.value_of(Role::TextInput, "Target", 0), "AMB");

    let mark = op.server.mark();
    op.type_into("Label", "Opener");
    op.type_into("Target", "GO1080P25");
    op.set_number("Channel", 0, 2.0);
    op.set_number("Video layer", 0, 30.0);
    // The second Duration is the transition's (the first is the row's).
    op.set_number("Duration", 1, 25.0);
    op.toggle("Loop");
    assert!(op.is_ticked("Loop"));

    assert_eq!(
        op.rundown_rows(),
        // A looping movie shows the loop overlay (`labelLoopOverlay`).
        ["Opener, movie, main, channel 2, layer 30, loop"]
    );
    let row = op.row_rect("Opener");
    op.snapshot("inspector_edit_row", row);
    // Editing sends nothing.
    op.expect_no_more_amcp(mark, &[]);

    op.select_row("Opener", Modifiers::NONE);
    let mark = op.server.mark();
    op.press(Modifiers::NONE, Key::F2);
    // The empty seek and length keep their places, as the original sends.
    op.expect_amcp(
        mark,
        &["PLAY 2-30 \"GO1080P25\" CUT 25 Linear RIGHT   LOOP"],
    );
}
