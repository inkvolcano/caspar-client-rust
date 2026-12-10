//! Page Up and Page Down in a list, as Qt's item views move them (work item
//! 340).
//!
//! The C++ client's lists are `QTreeWidget`s (the rundown, the Library, the
//! Open Rundown dialog, Find and Replace's results, the Settings server and
//! OSC output tables) and `QListWidget`s (the Settings section list, its
//! search results, the relay packs). Neither overrides Page Up/Down, so
//! `QAbstractItemView::keyPressEvent` asks the view's `moveCursor`, and the
//! two views answer differently:
//!
//! - `QTreeView` (`QTreeViewPrivate::pageUp`/`pageDown`, Qt 6.4
//!   `qtreeview.cpp`): the row under the point one viewport height above or
//!   below the current row's top; past the first row it is the first, past
//!   the last row the last.
//! - `QListView` (`moveCursor`, `MovePageUp`/`MovePageDown`): the furthest
//!   row that still lies wholly within one viewport height of the current
//!   row, counted from the current row's bottom going up or its top going
//!   down; a row as tall as the viewport moves one step.
//!
//! Rows are given as their heights, top to bottom, in the order the view
//! shows them (a collapsed group's children left out). Positions are in
//! whole pixels, as Qt's are. With Shift the selection extends from the
//! anchor in a view that has extended selection (`selectionCommand` gives
//! `SelectCurrent`); without it the new row is the only one selected.

/// Which Qt view the list stands in for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// A `QTreeView` / `QTreeWidget`.
    Tree,
    /// A `QListView` / `QListWidget` in list mode.
    List,
}

/// The tops of the rows, in whole pixels, and the total height.
fn tops(heights: &[f32]) -> (Vec<i64>, i64) {
    let mut tops = Vec::with_capacity(heights.len());
    let mut y = 0i64;
    for h in heights {
        tops.push(y);
        y += h.round() as i64;
    }
    (tops, y)
}

/// The row Page Up (`down` false) or Page Down (`down` true) makes current
/// in a view of rows `heights` whose viewport is `viewport` pixels high, from
/// the row `current`. `None` when there are no rows; with no current row,
/// the first row (as `moveCursor` starts from the first row then).
pub fn target(
    view: View,
    heights: &[f32],
    current: Option<usize>,
    viewport: f32,
    down: bool,
) -> Option<usize> {
    if heights.is_empty() {
        return None;
    }
    let Some(i) = current.filter(|&i| i < heights.len()) else {
        return Some(0);
    };
    let (tops, total) = tops(heights);
    let vh = viewport.round() as i64;
    let last = heights.len() - 1;
    let height = |k: usize| heights[k].round() as i64;
    Some(match view {
        View::Tree => {
            // `itemAtCoordinate(coordinateForItem(i) -/+ viewport->height())`.
            let y = if down { tops[i] + vh } else { tops[i] - vh };
            if y < 0 {
                0
            } else if y >= total {
                last
            } else {
                // The row whose bottom is the first past y.
                tops.iter()
                    .zip(heights)
                    .position(|(&top, _)| top > y)
                    .map_or(last, |next| next - 1)
            }
        }
        View::List => {
            if height(i) >= vh {
                // `moveCursor(MoveUp/MoveDown)`.
                return Some(if down {
                    (i + 1).min(last)
                } else {
                    i.saturating_sub(1)
                });
            }
            if down {
                // The last row whose bottom is within a viewport of the
                // current row's top.
                (i..=last)
                    .rev()
                    .find(|&k| tops[k] + height(k) <= tops[i] + vh)
                    .unwrap_or(i)
            } else {
                // The first row whose top is within a viewport of the
                // current row's bottom.
                (0..=i)
                    .find(|&k| tops[k] >= tops[i] + height(i) - vh)
                    .unwrap_or(i)
            }
        }
    })
}

/// Page Up or Page Down pressed this frame with no Ctrl, Alt or Command
/// (those belong to the window's shortcuts), consumed: `Some((down, shift))`.
#[cfg(feature = "egui")]
pub fn take(ui: &egui::Ui) -> Option<(bool, bool)> {
    use egui::Key;
    ui.input_mut(|i| {
        let mut found = None;
        i.events.retain(|event| match event {
            egui::Event::Key {
                key: key @ (Key::PageUp | Key::PageDown),
                pressed: true,
                modifiers,
                ..
            } if found.is_none()
                && !modifiers.ctrl
                && !modifiers.alt
                && !modifiers.command
                && !modifiers.mac_cmd =>
            {
                found = Some((*key == Key::PageDown, modifiers.shift));
                false
            }
            _ => true,
        });
        found
    })
}

/// For a list drawn as one focusable widget per row (egui buttons or
/// selectable labels): when one of `rows` has the keyboard focus and Page
/// Up/Down is pressed, the row that becomes current, given the focus, and
/// whether Shift was held. `viewport` is the height of the list's visible
/// area (its scroll area's inner rect). A clicked row takes the keyboard
/// focus, as a Qt item view does.
#[cfg(feature = "egui")]
pub fn focused_rows(
    ui: &egui::Ui,
    view: View,
    rows: &[egui::Response],
    viewport: f32,
) -> Option<(usize, bool)> {
    // A click gives an item view the keyboard (`Qt::StrongFocus`); an egui
    // button does not take it on its own.
    if let Some(row) = rows.iter().find(|r| r.clicked()) {
        row.request_focus();
    }
    let at = rows.iter().position(|r| r.has_focus())?;
    let (down, shift) = take(ui)?;
    let heights: Vec<f32> = rows.iter().map(|r| r.rect.height()).collect();
    let to = target(view, &heights, Some(at), viewport, down)?;
    rows[to].request_focus();
    ui.scroll_to_rect(rows[to].rect, None);
    Some((to, shift))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TREE: View = View::Tree;
    const LIST: View = View::List;

    #[test]
    fn a_tree_moves_a_whole_viewport() {
        // 20 px rows, 100 px viewport: five rows on screen.
        let rows = [20.0; 30];
        assert_eq!(target(TREE, &rows, Some(0), 100.0, true), Some(5));
        assert_eq!(target(TREE, &rows, Some(5), 100.0, true), Some(10));
        assert_eq!(target(TREE, &rows, Some(10), 100.0, false), Some(5));
        // 110 px: y = 110 is inside row 5.
        assert_eq!(target(TREE, &rows, Some(0), 110.0, true), Some(5));
        // From row 7 up by 110: y = 30, row 1 (Qt's ceil).
        assert_eq!(target(TREE, &rows, Some(7), 110.0, false), Some(1));
        // Past either end: the first or the last row.
        assert_eq!(target(TREE, &rows, Some(2), 100.0, false), Some(0));
        assert_eq!(target(TREE, &rows, Some(27), 100.0, true), Some(29));
        assert_eq!(target(TREE, &rows, Some(29), 100.0, true), Some(29));
    }

    #[test]
    fn a_list_keeps_both_rows_on_one_screen() {
        // 17 px rows in a 100 px viewport: five fit, so four steps.
        let rows = [17.0; 30];
        assert_eq!(target(LIST, &rows, Some(0), 100.0, true), Some(4));
        assert_eq!(target(LIST, &rows, Some(10), 100.0, false), Some(6));
        assert_eq!(target(LIST, &rows, Some(2), 100.0, false), Some(0));
        assert_eq!(target(LIST, &rows, Some(27), 100.0, true), Some(29));
        // Exactly five rows of 20 in 100: four steps.
        assert_eq!(target(LIST, &[20.0; 30], Some(0), 100.0, true), Some(4));
        // A row as tall as the viewport: one step.
        assert_eq!(target(LIST, &[120.0; 5], Some(1), 100.0, true), Some(2));
        assert_eq!(target(LIST, &[120.0; 5], Some(1), 100.0, false), Some(0));
    }

    #[test]
    fn rows_of_different_heights() {
        // A rundown: 49 px items, a 92 px group, compact 30 px rows.
        let rows = [49.0, 92.0, 49.0, 30.0, 30.0, 30.0, 49.0, 49.0];
        // Tops: 0, 49, 141, 190, 220, 250, 280, 329 (end 378).
        assert_eq!(target(TREE, &rows, Some(0), 200.0, true), Some(3));
        assert_eq!(target(TREE, &rows, Some(3), 200.0, true), Some(7));
        assert_eq!(target(TREE, &rows, Some(6), 200.0, false), Some(1));
        assert_eq!(target(LIST, &rows, Some(0), 200.0, true), Some(2));
        assert_eq!(target(LIST, &rows, Some(6), 200.0, false), Some(2));
    }

    #[test]
    fn no_rows_or_no_current_row() {
        assert_eq!(target(TREE, &[], None, 100.0, true), None);
        assert_eq!(target(TREE, &[20.0; 3], None, 100.0, true), Some(0));
        assert_eq!(target(LIST, &[20.0; 3], None, 100.0, false), Some(0));
    }
}
