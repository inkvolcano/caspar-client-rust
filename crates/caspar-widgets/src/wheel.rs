//! Which box under the mouse takes the wheel itself.
//!
//! The window turns each wheel notch into Qt's pixel scroll before egui sees
//! it (several point events, the modifiers taken off). A combo box or spin
//! box steps once a notch, and Ctrl+wheel steps a spin box ten times, so
//! they need the notch as it came. A box that would take the wheel claims
//! its rect each pass; the window leaves the wheel as it is while the
//! pointer is over the rect claimed in the last pass.

use egui::{Context, Id, Pos2, Rect};

fn claim_id() -> Id {
    Id::NULL.with("caspar-widgets wheel claim")
}

fn notch_id() -> Id {
    Id::NULL.with("caspar-widgets points per notch")
}

/// egui points of a pixel-precise wheel that make one notch when the window
/// says nothing ([`set_points_per_notch`]).
pub const DEFAULT_POINTS_PER_NOTCH: f32 = 50.0;

/// The window's scroll for one wheel notch, in points: the boxes count
/// pixel deltas (a touchpad, or a notch the window cut into pixels) in
/// notches of this size.
pub fn set_points_per_notch(ctx: &Context, points: f32) {
    if points > 0.0 {
        ctx.data_mut(|d| d.insert_temp(notch_id(), points));
    }
}

/// See [`set_points_per_notch`].
pub(crate) fn points_per_notch(ctx: &Context) -> f32 {
    ctx.data(|d| d.get_temp(notch_id()))
        .unwrap_or(DEFAULT_POINTS_PER_NOTCH)
}

/// The box at `rect` takes the wheel this pass.
pub(crate) fn claim(ctx: &Context, rect: Rect) {
    ctx.data_mut(|d| d.insert_temp(claim_id(), rect));
}

/// For the window's raw input hook, before the pass: whether the wheel over
/// `pointer` belongs to a box that claimed it last pass. Forgets the claim,
/// which the box renews while it still takes the wheel.
pub fn take_wheel_claim(ctx: &Context, pointer: Option<Pos2>) -> bool {
    let claim = ctx.data_mut(|d| {
        let rect = d.get_temp::<Rect>(claim_id());
        d.remove::<Rect>(claim_id());
        rect
    });
    matches!((claim, pointer), (Some(r), Some(p)) if r.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claim_holds_for_its_rect_and_one_pass() {
        let ctx = Context::default();
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), egui::vec2(50.0, 22.0));
        claim(&ctx, rect);
        assert!(!take_wheel_claim(&ctx, Some(Pos2::new(5.0, 5.0))));
        claim(&ctx, rect);
        assert!(take_wheel_claim(&ctx, Some(Pos2::new(20.0, 20.0))));
        assert!(
            !take_wheel_claim(&ctx, Some(Pos2::new(20.0, 20.0))),
            "renewed only by the box"
        );
        assert!(!take_wheel_claim(&ctx, None));
    }
}
