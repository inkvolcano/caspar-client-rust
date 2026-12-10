//! Saving a rundown and opening it again: File > Save As writes the
//! rundown to the file the dialog names, Ctrl+S writes a later edit to the
//! same file without asking, and File > Open brings the same rows back in
//! a tab of their own, which play as they did before.

use crate::common::*;
use eframe::egui::{Key, Modifiers};

#[test]
fn a_saved_rundown_opens_again_with_the_same_rows_and_plays_the_same() {
    let mut op = Operator::start(vec![Clip::movie("AMB", 268), Clip::still("LOGO")]);
    let end = op.rundown_end();
    op.drag_clip("Videos", "AMB", end);
    let end = op.rundown_end();
    op.drag_clip("Images", "LOGO", end);
    op.select_row("AMB", Modifiers::NONE);
    op.type_into("Label", "Opener");

    let file = op.home().join("Show.xml");
    op.will_choose(&file);
    op.menu("File", "Save As...");
    op.wait_for("the rundown file", |_| file.exists());
    let xml = std::fs::read_to_string(&file).unwrap();
    assert!(xml.contains("<label>Opener</label>"), "{xml}");
    assert!(xml.contains("<name>AMB</name>"), "{xml}");
    assert!(xml.contains("<timecode>00:00:10:18</timecode>"), "{xml}");
    op.wait_for("the tab to be named after the file", |op| {
        op.text_rect("Show").is_some()
    });

    // An edit, then Ctrl+S: the same file, no dialog.
    op.select_row("LOGO", Modifiers::NONE);
    op.set_number("Channel", 0, 2.0);
    op.press(ctrl(), Key::S);
    op.wait_for("the edit to be saved", |_| {
        std::fs::read_to_string(&file).unwrap() != xml
    });
    let saved = op.rundown_rows();
    assert_eq!(
        saved,
        [
            "Opener, movie, main, channel 1, layer 10",
            "LOGO, still, main, channel 2, layer 10",
        ]
    );

    // A new tab, and the file opened into another.
    op.press(ctrl(), Key::N);
    op.wait_for("an empty new rundown", |op| op.rundown_rows().is_empty());
    op.will_choose(&file);
    op.press(ctrl(), Key::O);
    op.wait_for("the saved rows", |op| op.rundown_rows() == saved);
    let area = op.rundown_area();
    op.snapshot("save_reopen_opened", area);

    let mark = op.server.mark();
    for (row, play) in [
        ("Opener", "PLAY 1-10 \"AMB\" CUT 0 Linear RIGHT"),
        ("LOGO", "PLAY 2-10 \"LOGO\" CUT 0 Linear RIGHT"),
    ] {
        op.select_row(row, Modifiers::NONE);
        let mark = op.server.mark();
        op.press(Modifiers::NONE, Key::F2);
        op.expect_amcp(mark, &[play]);
    }
    let _ = mark;
}
