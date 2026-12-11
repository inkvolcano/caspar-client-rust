//! The spin box half of a text field's context menu
//! (`QAbstractSpinBox::contextMenuEvent`): a spin box says each frame which
//! way it can step, the field's menu (`caspar_common::text_menu`) shows
//! Step up and Step down enabled to match, and the step chosen there comes
//! back to the spin box on its next frame.

use egui::{Context, Id};

fn spin_id(field: Id) -> Id {
    field.with("caspar-text-menu-spin")
}

fn step_id(field: Id) -> Id {
    field.with("caspar-text-menu-step")
}

/// A spin box whose line edit is `field` says it can step `up`/`down`
/// now. Returns the step the menu chose for it (true = up), to be done in
/// this frame.
pub fn spin(ctx: &Context, field: Id, up: bool, down: bool) -> Option<bool> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        d.insert_temp(spin_id(field), (up, down, pass));
        d.remove_temp::<bool>(step_id(field))
    })
}

/// Whether `field` is a spin box's line edit (it said so this pass or the
/// last), and which ways it can step.
pub fn spin_of(ctx: &Context, field: Id) -> Option<(bool, bool)> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(bool, bool, u64)>(spin_id(field)))
        .filter(|&(_, _, at)| at + 1 >= pass)
        .map(|(up, down, _)| (up, down))
}

/// The menu chose Step up (`true`) or Step down for `field`.
pub fn choose(ctx: &Context, field: Id, up: bool) {
    ctx.data_mut(|d| d.insert_temp(step_id(field), up));
}
