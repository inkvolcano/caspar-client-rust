//! Playing the selected row from the keyboard: F3 loads, F2 plays, F1
//! stops, each sending the row's command to its server. With Settings >
//! "Hotkeys fire on release" a held F2 shows what it will do and sends only
//! when let go, and Esc while it is held sends nothing.

use crate::common::*;
use eframe::egui::{Key, Modifiers};

fn one_row(op: &mut Operator) {
    let end = op.rundown_end();
    op.drag_clip("Videos", "AMB", end);
    op.select_row("AMB", Modifiers::NONE);
}

#[test]
fn f3_loads_f2_plays_and_f1_stops_the_selected_row() {
    let mut op = Operator::start(vec![Clip::movie("AMB", 268)]);
    one_row(&mut op);

    let mark = op.server.mark();
    op.press(Modifiers::NONE, Key::F3);
    op.expect_amcp(mark, &["LOADBG 1-10 \"AMB\" CUT 0 Linear RIGHT"]);

    // Loaded: Play only starts what is in the background.
    let mark = op.server.mark();
    op.press(Modifiers::NONE, Key::F2);
    op.expect_amcp(mark, &["PLAY 1-10"]);
    op.wait_for("the row to be on air", |op| {
        op.rundown_rows()[0].ends_with(", on air")
    });

    let mark = op.server.mark();
    op.press(Modifiers::NONE, Key::F1);
    op.expect_amcp(mark, &["STOP 1-10"]);
    op.expect_no_more_amcp(mark, &["STOP 1-10"]);
}

#[test]
fn with_hotkeys_on_release_a_held_f2_sends_when_let_go_and_esc_cancels() {
    let mut op = Operator::start_with(
        vec![Clip::movie("AMB", 268)],
        &[("HotkeyOnRelease", "true")],
    );
    one_row(&mut op);

    let mark = op.server.mark();
    op.key(Modifiers::NONE, Key::F2, true);
    op.frames(5);
    let hint = "Play 'AMB' to PROGRAM - let go of F2 to send, Esc cancels, hold Shift for preview";
    let banner = op
        .text_rect(hint)
        .unwrap_or_else(|| panic!("no release banner: {:?}", op.texts()));
    op.snapshot("play_keys_release_banner", banner.expand(12.0));
    op.expect_no_more_amcp(mark, &[]);
    op.key(Modifiers::NONE, Key::F2, false);
    op.expect_amcp(mark, &["PLAY 1-10 \"AMB\" CUT 0 Linear RIGHT"]);
    assert!(
        op.text_rect(hint).is_none(),
        "the banner goes when F2 is let go"
    );

    // Held, then Esc: nothing goes out, and letting go does not send either.
    let mark = op.server.mark();
    op.key(Modifiers::NONE, Key::F2, true);
    op.frames(3);
    op.press(Modifiers::NONE, Key::Escape);
    op.wait_for("the cancel notice", |op| {
        // The status line is one painted line, its time then the message,
        // as the C++ client's single QLabel shows it.
        op.texts()
            .iter()
            .any(|(t, _)| t.ends_with("Hotkey cancelled: nothing was sent"))
    });
    op.key(Modifiers::NONE, Key::F2, false);
    op.expect_no_more_amcp(mark, &[]);
}
