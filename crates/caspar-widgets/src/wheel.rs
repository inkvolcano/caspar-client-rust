//! Which box under the mouse takes the wheel itself.
//!
//! The window turns each wheel notch into Qt's pixel scroll before egui sees
//! it (several point events, the modifiers taken off). A combo box or spin
//! box steps once a notch, and Ctrl+wheel steps a spin box ten times, so
//! they need the notch as it came. A box that would take the wheel claims
//! its rect each pass; the window leaves the wheel as it is while the
//! pointer is over the rect claimed in the last pass. In the first pass
//! under the pointer (no claim yet) the window hands the notches over as
//! they came ([`set_frame_notches`]).

use egui::{Context, Id, Pos2, Rect};

fn claim_id() -> Id {
    Id::NULL.with("caspar-widgets wheel claim")
}

fn frame_id() -> Id {
    Id::NULL.with("caspar-widgets frame notches")
}

/// A touchpad's (pixel-precise) wheel deltas per notch: Qt's Cocoa plugin
/// makes 2 angle units of each point of `scrollingDeltaY`
/// (`pixelsToDegrees`), and a box steps per 120 of them.
pub const TOUCHPAD_POINTS_PER_NOTCH: f32 = 60.0;

/// A wheel notch as the window got it, before it cut it into pixels: its
/// line delta and the modifiers held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notch {
    /// Lines (1 a notch), signed as egui's: up is positive.
    pub lines: f32,
    /// Ctrl or Cmd: a spin box's step modifier (ten steps).
    pub ctrl: bool,
}

/// For the window's raw input hook: the notches it is about to turn into
/// pixels this pass (with Shift/Ctrl turned into a page and the modifiers
/// dropped), so that a box the wheel lands on in its first frame, before it
/// could claim it, still steps once a notch with its modifiers. An empty
/// list says the window rewrote nothing.
pub fn set_frame_notches(ctx: &Context, notches: &[Notch]) {
    ctx.data_mut(|d| {
        if notches.is_empty() {
            d.remove::<std::sync::Arc<[Notch]>>(frame_id());
        } else {
            d.insert_temp(frame_id(), std::sync::Arc::<[Notch]>::from(notches));
        }
    });
}

/// The notches the window rewrote this pass, if it rewrote any: the wheel
/// events the box sees are then the window's pixels, not the notches.
pub(crate) fn frame_notches(ctx: &Context) -> Option<std::sync::Arc<[Notch]>> {
    ctx.data(|d| d.get_temp::<std::sync::Arc<[Notch]>>(frame_id()))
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
