//! How far a mouse-wheel notch moves a list, as Qt 6.4 works it out (item
//! 282). The client's trees are `ScrollPerPixel`: `QTreeViewPrivate::
//! updateScrollBars` gives the scroll bar a single step of
//! `max(viewport / (rows in view + 1), 2)`, and `QAbstractSliderPrivate::
//! scrollByDelta` moves `wheelScrollLines x step` per notch.
//!
//! The window turns every notch into the rundown's move ([`REFERENCE_ROW`]);
//! a list with other rows scales it by [`list_factor`].

/// The rundown row (`Rundown::DEFAULT_ITEM_HEIGHT`), the step the window's
/// notch is made of.
pub const REFERENCE_ROW: f32 = 36.0;

/// The viewport the steps are compared in: a rundown of about 16 rows.
pub const REFERENCE_VIEWPORT: f32 = 600.0;

/// `QTreeViewPrivate::updateScrollBars` (`ScrollPerPixel`, uniform rows).
pub fn qt_single_step(viewport: f32, row_height: f32) -> f32 {
    let viewport = viewport.floor();
    let row = row_height.round();
    let rows_in_view = if row > 0.0 {
        (viewport / row).floor()
    } else {
        0.0
    };
    (viewport / (rows_in_view + 1.0)).floor().max(2.0)
}

/// What a list of `row_height` rows multiplies the window's notch by.
pub fn list_factor(row_height: f32) -> f32 {
    qt_single_step(REFERENCE_VIEWPORT, row_height)
        / qt_single_step(REFERENCE_VIEWPORT, REFERENCE_ROW)
}

/// What a `ScrollPerItem` list (`QListWidget`: the Settings sections and
/// search hits) of `row_height` rows multiplies the window's notch by: Qt
/// moves it `wheelScrollLines` whole rows.
pub fn per_item_factor(row_height: f32) -> f32 {
    row_height / qt_single_step(REFERENCE_VIEWPORT, REFERENCE_ROW)
}

#[cfg(feature = "egui")]
/// Where the window notes that this frame's wheel input came from notches.
fn notch_id() -> egui::Id {
    egui::Id::unique("caspar_common::wheel::notches")
}

#[cfg(feature = "egui")]
/// The window says whether this frame's wheel input is mouse-wheel notches
/// (not a touchpad's pixels, and not a Shift/Ctrl page).
pub fn mark_notches(ctx: &egui::Context, notches: bool) {
    ctx.data_mut(|d| d.insert_temp(notch_id(), notches));
}

#[cfg(feature = "egui")]
/// The `ScrollArea::wheel_scroll_multiplier` for a list whose notch is
/// `factor` times the window's: only wheel notches are scaled. Qt scrolls
/// a touchpad's `pixelDelta` by its pixels, and a page by the page.
pub fn multiplier(ctx: &egui::Context, factor: f32) -> egui::Vec2 {
    let notches = ctx
        .data(|d| d.get_temp::<bool>(notch_id()))
        .unwrap_or(false);
    egui::Vec2::splat(if notches { factor } else { 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_per_list() {
        assert_eq!(qt_single_step(600.0, 36.0), 35.0); // rundown
        assert_eq!(qt_single_step(600.0, 21.0), 20.0); // compact rundown
        assert_eq!(qt_single_step(600.0, 19.0), 18.0); // Library media
        assert_eq!(qt_single_step(600.0, 17.0), 16.0); // Library tools
        assert_eq!(qt_single_step(10.0, 36.0), 10.0);
        assert_eq!(qt_single_step(1.0, 36.0), 2.0);
        assert_eq!(list_factor(36.0), 1.0);
        assert!((list_factor(19.0) - 18.0 / 35.0).abs() < 1e-6);
    }
}
