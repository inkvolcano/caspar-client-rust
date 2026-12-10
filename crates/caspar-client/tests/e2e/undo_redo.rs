//! Undo and redo across the window: a row removed with Delete and a label
//! typed in the Inspector are both steps of the rundown's one history, the
//! Edit menu names the step Ctrl+Z will undo, and what plays afterwards is
//! the restored row.

use crate::common::*;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};

/// The Edit menu's Undo entry as it reads now, e.g. "Undo Remove".
fn undo_entry(op: &mut Operator) -> String {
    op.click("Edit");
    op.frames(2);
    let text = op
        .harness
        .query_by_label_contains("Undo")
        .and_then(|n| n.accesskit_node().label())
        .unwrap_or_default();
    op.press(Modifiers::NONE, Key::Escape);
    op.frames(2);
    // "    Undo Remove Ctrl+Z": the menu's indent and shortcut column.
    text.trim().trim_end_matches("Ctrl+Z").trim().to_string()
}

#[test]
fn delete_and_inspector_edits_undo_and_redo_in_order() {
    let mut op = Operator::start(vec![Clip::movie("AMB", 268), Clip::movie("GO1080P25", 250)]);
    for clip in ["AMB", "GO1080P25"] {
        let end = op.rundown_end();
        op.drag_clip("Videos", clip, end);
    }
    let both = [
        "AMB, movie, main, channel 1, layer 10",
        "GO1080P25, movie, main, channel 1, layer 10",
    ];
    assert_eq!(op.rundown_rows(), both);
    // The undo step's name is a QAction text: its "& " is a mnemonic on the
    // space, so Qt draws (and reads out) "Undo Drag  Drop".
    let drag_and_drop = caspar_common::mnemonic::strip("Undo Drag & Drop");
    assert_eq!(undo_entry(&mut op), drag_and_drop);

    let mark = op.server.mark();
    op.select_row("GO1080P25", Modifiers::NONE);
    op.press(Modifiers::NONE, Key::Delete);
    assert_eq!(op.rundown_rows(), &both[..1]);
    let removed = undo_entry(&mut op);
    assert!(removed.starts_with("Undo "), "{removed}");
    assert_ne!(removed, drag_and_drop);

    op.select_row("AMB", Modifiers::NONE);
    op.type_into("Label", "Opener");
    assert_eq!(
        op.rundown_rows(),
        ["Opener, movie, main, channel 1, layer 10"]
    );
    // Enter keeps the focus in the Label field (QLineEdit), where Ctrl+Z
    // would be the field's own undo; the operator goes back to the rundown.
    op.select_row("Opener", Modifiers::NONE);

    // Ctrl+Z: the label first, then the removed row.
    op.press(ctrl(), Key::Z);
    assert_eq!(op.rundown_rows(), &both[..1]);
    assert_eq!(undo_entry(&mut op), removed);
    op.press(ctrl(), Key::Z);
    assert_eq!(op.rundown_rows(), both);
    let area = op.rows_area();
    op.snapshot("undo_redo_restored", area);

    // Ctrl+Y: the row goes again, then the label comes back.
    op.press(ctrl(), Key::Y);
    assert_eq!(op.rundown_rows(), &both[..1]);
    op.press(ctrl(), Key::Y);
    assert_eq!(
        op.rundown_rows(),
        ["Opener, movie, main, channel 1, layer 10"]
    );
    // None of it went to the server.
    op.expect_no_more_amcp(mark, &[]);

    // The row that is there plays what it holds.
    op.select_row("Opener", Modifiers::NONE);
    let mark = op.server.mark();
    op.press(Modifiers::NONE, Key::F2);
    op.expect_amcp(mark, &["PLAY 1-10 \"AMB\" CUT 0 Linear RIGHT"]);
}
