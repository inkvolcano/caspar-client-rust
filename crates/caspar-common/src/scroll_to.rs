//! Where the C++ client's lists scroll to (work item 424), as Qt 6.4 moves
//! them. Recorded by `oracle/scroll_to/build.sh`; the replay is
//! `tests/scroll_to.rs`, the write-up `docs/parity/scroll-to.md`.
//!
//! - **Item views.** The rundown and the Library are `QTreeWidget`s, the
//!   rundown and the Library's Tools tree in `ScrollPerPixel` mode, the
//!   Library's media trees in the default `ScrollPerItem` mode
//!   ([`tree_per_item`]). Whenever the current row changes on a shown
//!   tree, `QAbstractItemView::currentChanged` calls `scrollTo(current,
//!   EnsureVisible)`; on a hidden one (a rundown tab not in front) the
//!   scroll waits until the tree is shown. The rundown also calls
//!   `scrollToItem` itself: `EnsureVisible` after a gateway jump and a
//!   search hit, `PositionAtTop`/`PositionAtBottom` when the first or last
//!   row is selected by hotkey. [`tree_per_pixel`] is
//!   `QTreeView::scrollTo`'s vertical part.
//! - **Mouse presses** do not scroll at once: `mousePressEvent` switches
//!   auto-scroll off while it sets the current row, and starts a timer of
//!   [`delayed_auto_scroll_ms`]; if the pressed row is still current when
//!   it fires, the view scrolls it into view then. Any key press stops it.
//! - **Rows rebuilt** (undo/redo's `restoreFromSnapshot`, the Library's
//!   `clear()` and refill on refresh or search) keep the scroll value,
//!   clamped to the new range: the layout is deferred, so the range never
//!   shrinks to nothing in between.
//! - **Log Viewer** (`LogViewerDialog::refreshView`): within two lines of
//!   the bottom it follows the end; otherwise `setPlainText` puts it back
//!   at the top. See [`log_viewer_after_refresh`].
//! - **HTTP log** (`HttpResponsePanelWidget`): every new line scrolls to the
//!   bottom, wherever the operator had scrolled to.
//!
//! The Activity panel has no scroll area in either client: its rows grow
//! the panel.

/// `QAbstractItemView::ScrollHint`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum ScrollHint {
    /// Scroll as little as shows the row.
    #[default]
    EnsureVisible,
    /// The row at the top of the view.
    PositionAtTop,
    /// The row at the bottom of the view.
    PositionAtBottom,
    /// The row in the middle of the view.
    PositionAtCenter,
}

/// `QTreeView::scrollTo` in `ScrollPerPixel` mode, vertically: the new
/// scroll value for the row whose top is `row_top` (from the top of all
/// rows) and whose height is `row_height`, with the view `viewport` high,
/// scrolled to `value` and able to scroll to `max`.
///
/// Qt works in `QRect`s, whose `bottom()` is one pixel above the edge, so
/// a row brought in from below ends one pixel under the view's bottom edge,
/// and a row taller than the view is put at the top. Rows of no height do
/// not move the view.
pub fn tree_per_pixel(
    row_top: i64,
    row_height: i64,
    value: i64,
    viewport: i64,
    max: i64,
    hint: ScrollHint,
) -> i64 {
    if row_height <= 0 {
        return value;
    }
    // In viewport coordinates, as `visualRect` gives them.
    let top = row_top - value;
    let bottom = top + row_height - 1;
    let area_bottom = viewport - 1;
    let contains = top >= 0 && bottom <= area_bottom;
    if hint == ScrollHint::EnsureVisible && contains {
        return value;
    }
    let above = hint == ScrollHint::EnsureVisible && (top < 0 || viewport < row_height);
    let below = hint == ScrollHint::EnsureVisible && bottom > area_bottom && row_height < viewport;
    let mut next = value;
    if hint == ScrollHint::PositionAtTop || above {
        next += top;
    } else if hint == ScrollHint::PositionAtBottom || below {
        next += bottom - viewport;
    } else if hint == ScrollHint::PositionAtCenter {
        next += top - (viewport - row_height) / 2;
    }
    // `QAbstractSlider::setValue` keeps it in range.
    next.clamp(0, max.max(0))
}

/// [`tree_per_pixel`] over a list of row heights (whole pixels, top to
/// bottom, as the view shows them): the new value for row `row`.
pub fn tree_rows(heights: &[i64], row: usize, value: i64, viewport: i64, hint: ScrollHint) -> i64 {
    let total: i64 = heights.iter().sum();
    let max = (total - viewport).max(0);
    let Some(&height) = heights.get(row) else {
        return value;
    };
    let top: i64 = heights[..row].iter().sum();
    tree_per_pixel(top, height, value, viewport, max, hint)
}

/// The same in egui's floating-point offsets: the offset to set, or `None`
/// when the view stays where it is. Positions are rounded to whole pixels
/// first, as Qt's are.
pub fn tree_offset(
    row_top: f32,
    row_height: f32,
    offset: f32,
    viewport: f32,
    content: f32,
    hint: ScrollHint,
) -> Option<f32> {
    let value = offset.round() as i64;
    let max = (content - viewport).round() as i64;
    let next = tree_per_pixel(
        row_top.round() as i64,
        row_height.round() as i64,
        value,
        viewport.round() as i64,
        max,
        hint,
    );
    (next != value).then_some(next as f32)
}

/// `QTreeViewPrivate::updateScrollBars` in `ScrollPerItem` mode: the
/// scroll bar's maximum and page step, in rows. The page is the rows that
/// fit whole in the view counted back from the last one (at least one).
pub fn per_item_range(heights: &[i64], viewport: i64) -> (i64, i64) {
    let mut fit = 0i64;
    let mut sum = 0i64;
    for &h in heights.iter().rev() {
        sum += h;
        if sum > viewport {
            break;
        }
        fit += 1;
    }
    if !heights.is_empty() {
        fit = fit.max(1);
    }
    ((heights.len() as i64 - fit).max(0), fit)
}

/// `QTreeView::scrollTo` in `ScrollPerItem` mode, vertically: the new
/// scroll value (the index of the top row) for row `row`, with the view
/// `viewport` high and scrolled to `value`. The Library's media trees
/// scroll this way; only its Tools tree and the rundown are per pixel.
///
/// `EnsureVisible` from below and `PositionAtBottom` count back from the
/// row while the rows fill the view, so the row ends whole at the bottom.
pub fn tree_per_item(
    heights: &[i64],
    row: usize,
    value: i64,
    viewport: i64,
    hint: ScrollHint,
) -> i64 {
    let Some(&height) = heights.get(row) else {
        return value;
    };
    let (max, page) = per_item_range(heights, viewport);
    let item = row as i64;
    let next = if hint == ScrollHint::EnsureVisible && item >= value && item < value + page {
        return value;
    } else if hint == ScrollHint::PositionAtTop
        || (hint == ScrollHint::EnsureVisible && item < value)
    {
        item
    } else {
        let mut y = if hint == ScrollHint::PositionAtCenter {
            viewport / 2 + height - 1
        } else {
            viewport
        };
        let mut item = item;
        if y > height {
            while item >= 0 {
                y -= heights[item as usize];
                if y < 0 {
                    item += 1;
                    break;
                }
                item -= 1;
            }
        }
        item
    };
    next.clamp(0, max)
}

/// [`tree_per_item`] for `rows` rows all `row_height` high, in egui's
/// offsets (the top row times the row height): the offset to set, or
/// `None` when the view stays where it is.
///
/// Qt's per-item scroll bar always stands on a whole row; egui's wheel can
/// leave the offset between rows. Then a row the edge cuts is not in view:
/// `EnsureVisible` leaves the view alone only for a row wholly in it, and
/// otherwise puts the row at the top (cut at the top or above) or, as the
/// per-item rule does, whole at the bottom.
pub fn tree_offset_per_item(
    row: usize,
    rows: usize,
    row_height: f32,
    offset: f32,
    viewport: f32,
    hint: ScrollHint,
) -> Option<f32> {
    let height = row_height.round() as i64;
    if height <= 0 || row >= rows {
        return None;
    }
    let heights = vec![height; rows];
    let viewport_px = viewport.round() as i64;
    let value = (offset / height as f32).round() as i64;
    let next = if (offset - (value * height) as f32).abs() < 0.5 {
        tree_per_item(&heights, row, value, viewport_px, hint)
    } else if hint == ScrollHint::EnsureVisible {
        let top = (row as i64 * height) as f32;
        if top >= offset - 0.5 && top + height as f32 <= offset + viewport + 0.5 {
            return None;
        }
        if top < offset {
            row as i64
        } else {
            tree_per_item(&heights, row, 0, viewport_px, ScrollHint::PositionAtBottom)
        }
    } else {
        tree_per_item(&heights, row, value, viewport_px, hint)
    };
    let (max, _) = per_item_range(&heights, viewport_px);
    let y = (next.clamp(0, max) * height) as f32;
    ((y - offset).abs() >= 0.5).then_some(y)
}

/// The vertical offset, as it stood after the last frame, of the
/// `egui::ScrollArea` built in `ui` with `.id_salt(salt)`: that area keeps
/// its state at `ui.make_persistent_id(IdSalt::new(salt))`, so `salt` is
/// hashed twice. Zero before its first frame.
#[cfg(feature = "egui")]
pub fn area_offset(ui: &egui::Ui, salt: impl egui::AsIdSalt) -> f32 {
    let id = ui.make_persistent_id(egui::IdSalt::new(salt));
    egui::scroll_area::State::load(ui.ctx(), id).map_or(0.0, |s| s.clamped_offset().y)
}

/// `QApplication::doubleClickInterval()` as Qt reads it by default on this
/// OS: 400 ms from the generic Unix theme, the system's default (500 ms) on
/// Windows and macOS. The user's own setting is not read.
pub const fn double_click_interval_ms() -> u64 {
    if cfg!(any(windows, target_os = "macos")) {
        500
    } else {
        400
    }
}

/// How long after a mouse press on a row the view scrolls that row into
/// view (`delayedAutoScroll`: `doubleClickInterval() + 100`).
pub const fn delayed_auto_scroll_ms() -> u64 {
    double_click_interval_ms() + 100
}

/// Whether a press `now` (seconds) is the second press of a double click:
/// `same` when it is on the row the press at `at` was on. Qt sends that
/// press as `mouseDoubleClickEvent`, which clears `pressedIndex`, so the
/// delayed scroll the first press started does nothing; a press on another
/// row is an ordinary press. The OS's double-click distance is not checked.
pub fn is_double_press(same: bool, at: f64, now: f64) -> bool {
    same && now >= at && now - at < double_click_interval_ms() as f64 / 1000.0
}

/// `LogViewerDialog::refreshView`'s "kept at the bottom when it was there":
/// at the end when the scroll value is at most two steps (lines) short of
/// the maximum.
pub fn log_viewer_at_end(value: i64, max: i64) -> bool {
    value >= max - 2
}

/// Where the Log Viewer is after a refresh: at the new end when it was at
/// the end ([`log_viewer_at_end`]), otherwise back at the top, because
/// `setPlainText` starts the text over and nothing scrolls it back.
pub fn log_viewer_after_refresh(value: i64, max: i64, new_max: i64) -> i64 {
    if log_viewer_at_end(value, max) {
        new_max.max(0)
    } else {
        0
    }
}

/// Where a list whose rows were all made again stays: the same value,
/// clamped to the new range.
pub fn after_rebuild(value: i64, new_max: i64) -> i64 {
    value.clamp(0, new_max.max(0))
}

#[cfg(test)]
mod tests {
    /// Between rows (egui's wheel), a row the edge cuts is not in view.
    #[test]
    fn per_item_between_rows_brings_cut_rows_in_whole() {
        let e = ScrollHint::EnsureVisible;
        // Rows of 19, view 380 (20 rows), 100 rows. At 48 px row 22 ends
        // at 437, under the edge at 428: whole at the bottom (top row 3).
        assert_eq!(
            tree_offset_per_item(22, 100, 19.0, 48.0, 380.0, e),
            Some(57.0)
        );
        // At 47 px row 2 (38..57) is cut at the top: to the top.
        assert_eq!(
            tree_offset_per_item(2, 100, 19.0, 47.0, 380.0, e),
            Some(38.0)
        );
        // A row wholly in view stays put.
        assert_eq!(tree_offset_per_item(10, 100, 19.0, 48.0, 380.0, e), None);
        // On a whole row, the per-item rule as Qt has it.
        assert_eq!(tree_offset_per_item(22, 100, 19.0, 57.0, 380.0, e), None);
        assert_eq!(
            tree_offset_per_item(23, 100, 19.0, 57.0, 380.0, e),
            Some(76.0)
        );
    }

    /// `area_offset` reads the state where `ScrollArea::id_salt` keeps it
    /// (the salt hashed twice), not at `make_persistent_id(salt)`.
    #[cfg(feature = "egui")]
    #[test]
    fn area_offset_reads_the_offset_the_scroll_area_keeps() {
        let ctx = egui::Context::default();
        let salt = egui::IdSalt::new(("rows", 7u64));
        let mut read = Vec::new();
        for frame in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(200.0, 100.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                read.push(area_offset(ui, salt));
                let mut area = egui::ScrollArea::vertical()
                    .id_salt(salt)
                    .auto_shrink([false, false]);
                if frame == 0 {
                    area = area.vertical_scroll_offset(60.0);
                }
                area.show(ui, |ui| ui.allocate_space(egui::vec2(100.0, 1000.0)));
            });
            out.textures_delta.clear();
        }
        assert_eq!(read, [0.0, 60.0, 60.0]);
    }

    use super::*;

    #[test]
    fn a_row_coming_in_from_below_ends_a_pixel_under_the_edge() {
        // Rows of 20, view 50 at the top: row 3 (60..80) is below.
        let heights = [20, 20, 20, 20, 20, 20];
        assert_eq!(tree_rows(&heights, 3, 0, 50, ScrollHint::EnsureVisible), 29);
        assert_eq!(tree_rows(&heights, 0, 29, 50, ScrollHint::EnsureVisible), 0);
        assert_eq!(tree_rows(&heights, 1, 0, 50, ScrollHint::EnsureVisible), 0);
    }

    #[test]
    fn a_row_taller_than_the_view_goes_to_the_top() {
        let heights = [20, 200, 20];
        assert_eq!(tree_rows(&heights, 1, 0, 50, ScrollHint::EnsureVisible), 20);
    }

    #[test]
    fn log_viewer_follows_only_near_the_end() {
        assert_eq!(log_viewer_after_refresh(58, 60, 62), 62);
        assert_eq!(log_viewer_after_refresh(57, 60, 62), 0);
    }
}
