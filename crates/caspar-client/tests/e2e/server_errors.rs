//! A server that refuses what the window sends. The C++ client shows a
//! refusal in one place only, the Server Status panel's failure line (its
//! newest refusal; the tooltip has them all), and logs the reply line; the
//! row still goes on air and the Activity panel still lists it, because
//! neither looks at replies, and no message box opens. The Rust window does
//! the same, except where the C++ parser misreads replies after a failure
//! (docs/parity/server-errors.md has the whole matrix against the C++ app).

use crate::common::*;
use eframe::egui::accesskit::Role;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;

fn one_row(op: &mut Operator) {
    let end = op.rundown_end();
    op.drag_clip("Videos", "AMB", end);
    op.select_row("AMB", Modifiers::NONE);
}

fn shows(op: &mut Operator, text: &str) {
    op.wait_for(text, |op| op.text_rect(text).is_some());
}

/// No message box or dialog opened over the window.
fn no_dialog(op: &Operator) {
    let dialogs = op
        .harness
        .query_all_by_role(Role::Dialog)
        .chain(op.harness.query_all_by_role(Role::AlertDialog))
        .count();
    assert_eq!(dialogs, 0, "a refusal opens no message box");
}

#[test]
fn a_refused_play_shows_in_server_status_and_the_row_still_goes_on_air() {
    let mut op = Operator::start(vec![Clip::movie("AMB", 268)]);
    one_row(&mut op);

    op.server.refuse_commands(Some(404));
    let mark = op.server.mark();
    op.press(Modifiers::NONE, Key::F2);
    op.expect_amcp(mark, &["PLAY 1-10 \"AMB\" CUT 0 Linear RIGHT"]);
    shows(&mut op, "404 PLAY ERROR");
    // As in the C++ client, which never looks at the reply to a play.
    op.wait_for("the row to be on air", |op| {
        op.rundown_rows()[0].ends_with(", on air")
    });
    no_dialog(&op);

    // The failure line is the newest refusal.
    // difference: amcp/parser-resets-after-failed-reply
    op.server.refuse_commands(Some(501));
    let mark = op.server.mark();
    op.press(Modifiers::NONE, Key::F1);
    op.expect_amcp(mark, &["STOP 1-10"]);
    shows(&mut op, "501 STOP FAILED");
    assert!(op.text_rect("404 PLAY ERROR").is_none());
    no_dialog(&op);
}

#[test]
fn after_a_400_the_window_still_hears_the_server() {
    // difference: amcp/parser-resets-after-failed-reply
    let mut op = Operator::start(vec![Clip::movie("AMB", 268)]);
    one_row(&mut op);

    op.server.refuse_commands(Some(400));
    let mark = op.server.mark();
    op.press(Modifiers::NONE, Key::F2);
    op.expect_amcp(mark, &["PLAY 1-10 \"AMB\" CUT 0 Linear RIGHT"]);
    shows(&mut op, "400 ERROR");

    // The C++ client reads nothing from this server after a 400 until it is
    // restarted; here the next refusal still arrives and is shown.
    op.server.refuse_commands(Some(403));
    let mark = op.server.mark();
    op.press(Modifiers::NONE, Key::F1);
    op.expect_amcp(mark, &["STOP 1-10"]);
    shows(&mut op, "403 STOP ERROR");
    no_dialog(&op);
}
