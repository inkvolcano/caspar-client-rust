//! Where `listWidgetAction` puts its tiles.
//!
//! `ActionWidget.ui` makes the list a `QListWidget` in `IconMode` with
//! `movement` `Static`, `flow` `LeftToRight`, `isWrapping` and `spacing` 8.
//! A static icon-mode list is laid out by Qt's `QListModeViewBase`, and each
//! tile's size comes from `QStyledItemDelegate::sizeHint` plus the
//! `#listWidgetAction::item` box from the theme (`min-width`/`min-height` 64,
//! a 1 px border). Both are ported here and checked against the original
//! (`oracle/panel_action`).

/// `spacing` in ActionWidget.ui: the gap around and between tiles.
pub const SPACING: i32 = 8;
/// `min-width` and `min-height` of `#listWidgetAction::item` in every theme.
pub const ITEM_MIN: i32 = 64;
/// `border-width` of `#listWidgetAction::item` in every theme.
pub const ITEM_BORDER: i32 = 1;
/// `QStyledItemDelegate`'s text margin on each side
/// (`PM_FocusFrameHMargin` + 1).
pub const TEXT_MARGIN: i32 = 3;

/// A width and height in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Size {
    /// Width in pixels.
    pub w: i32,
    /// Height in pixels.
    pub h: i32,
}

impl Size {
    /// A size `w` wide and `h` high.
    pub const fn new(w: i32, h: i32) -> Self {
        Self { w, h }
    }
}

/// A tile's place in the list's content (before scrolling).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
}

impl Rect {
    /// The first x past the right edge (`x + w`).
    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    /// The first y past the bottom edge (`y + h`).
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    /// The horizontal centre, rounded down.
    pub fn center_x(&self) -> i32 {
        self.x + self.w / 2
    }
}

/// The tile size for a label whose laid-out text is `text` (the widest line's
/// natural width, rounded up, by the total line height).
///
/// The delegate asks for the text plus its margins; the style sheet then
/// raises that to the 64 px minimum and adds the border.
pub fn item_size(text: Size) -> Size {
    Size {
        w: (text.w + 2 * TEXT_MARGIN).max(ITEM_MIN) + 2 * ITEM_BORDER,
        h: text.h.max(ITEM_MIN) + 2 * ITEM_BORDER,
    }
}

/// The tiles' rectangles and the size of everything they cover.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Layout {
    /// One rectangle per tile, in list order.
    pub rects: Vec<Rect>,
    /// Content size including the trailing spacing, as the scroll range sees it.
    pub content: Size,
}

/// Lays the tiles out the way `QListModeViewBase::doStaticLayout` does for a
/// wrapping left-to-right list.
///
/// `viewport_width` is the viewport's width with no scroll bar showing
/// (`maximumViewportSize`). For a left-to-right wrapping list Qt always keeps
/// room for a vertical scroll bar, `scrollbar_extent` wide, whether or not one
/// shows, so the wrap points do not move when one appears.
///
/// Tiles go left to right from `SPACING`, `SPACING` apart. A tile whose right
/// edge plus spacing would pass the last pixel column starts a new row, unless
/// it is the first in its row. A row is as tall as its tallest tile; each tile
/// keeps its own height.
pub fn layout(sizes: &[Size], viewport_width: i32, scrollbar_extent: i32) -> Layout {
    // layoutBounds.right(): a QRect's right is its width - 1.
    let seg_end = viewport_width - scrollbar_extent - 1;
    let mut rects = Vec::with_capacity(sizes.len());
    let mut x = SPACING;
    let mut y = SPACING;
    let mut row_height = 0;
    let mut widest = 0;
    for size in sizes {
        if x > SPACING && x + size.w + SPACING > seg_end {
            y += row_height + SPACING;
            x = SPACING;
            row_height = 0;
        }
        rects.push(Rect {
            x,
            y,
            w: size.w,
            h: size.h,
        });
        x += size.w + SPACING;
        widest = widest.max(x);
        row_height = row_height.max(size.h);
    }
    let content = if rects.is_empty() {
        Size::default()
    } else {
        Size::new(widest, y + row_height + SPACING)
    };
    Layout { rects, content }
}

/// The tile a key press moves to from `current`, as `QListView::moveCursor`
/// does in a static, wrapping, left-to-right icon-mode list: left and right
/// step through the order, home and end go to the first and last, and up and
/// down slide the current tile's rectangle a tile height at a time until it
/// overlaps other tiles (`QIconModeViewBase::intersectingSet`), then take the
/// closest of those (`QListViewPrivate::closestIndex`). A tile with nothing
/// above or below its own columns stays put, as in Qt.
pub fn move_cursor(rects: &[Rect], current: Option<usize>, key: Move) -> Option<usize> {
    if rects.is_empty() {
        return None;
    }
    let last = rects.len() - 1;
    let Some(cur) = current.filter(|&c| c <= last) else {
        return Some(0);
    };
    match key {
        Move::Home => Some(0),
        Move::End => Some(last),
        Move::Left => Some(cur.saturating_sub(1)),
        Move::Right => Some((cur + 1).min(last)),
        Move::Up | Move::Down => Some(move_vertically(rects, cur, key == Move::Up)),
    }
}

/// A `QRect`: inclusive right and bottom edges, integer centre.
#[derive(Debug, Clone, Copy)]
struct QRect {
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
}

impl QRect {
    fn from(r: Rect) -> Self {
        Self {
            x1: r.x,
            y1: r.y,
            x2: r.x + r.w - 1,
            y2: r.y + r.h - 1,
        }
    }

    fn height(&self) -> i32 {
        self.y2 - self.y1 + 1
    }

    /// `QRect::center`.
    fn center(&self) -> (i32, i32) {
        (
            ((i64::from(self.x1) + i64::from(self.x2)) / 2) as i32,
            ((i64::from(self.y1) + i64::from(self.y2)) / 2) as i32,
        )
    }

    /// `QRect::intersects` for normalized rectangles.
    fn intersects(&self, other: &QRect) -> bool {
        self.x1 <= other.x2 && other.x1 <= self.x2 && self.y1 <= other.y2 && other.y1 <= self.y2
    }
}

/// `QListViewPrivate::closestIndex`: by the vertical distance of the centres
/// when one centre lies in the other's columns, by the horizontal distance
/// when it lies in its rows, else by the Manhattan distance; the first of
/// equals wins.
fn closest(rects: &[Rect], target: QRect, candidates: &[usize]) -> usize {
    let (tx, ty) = target.center();
    let mut shortest = i32::MAX;
    let mut closest = candidates[0];
    for &i in candidates {
        let r = QRect::from(rects[i]);
        let (cx, cy) = r.center();
        let distance = if (tx >= r.x1 && tx < r.x2) || (cx >= target.x1 && cx < target.x2) {
            (cy - ty).abs()
        } else if (ty >= r.y1 && ty < r.y2) || (cy >= target.y1 && cy < target.y2) {
            (cx - tx).abs()
        } else {
            (cx - tx).abs() + (cy - ty).abs()
        };
        if distance < shortest {
            shortest = distance;
            closest = i;
        }
    }
    closest
}

/// `QListView::moveCursor`'s `MoveUp` and `MoveDown`.
fn move_vertically(rects: &[Rect], current: usize, up: bool) -> usize {
    // `QIconModeViewBase::doDynamicLayout`: the items' bounding box from the
    // origin, plus the spacing below.
    let contents_height = rects.iter().map(Rect::bottom).max().unwrap_or(0) + SPACING;
    let initial = QRect::from(rects[current]);
    let mut rect = initial;
    loop {
        let h = rect.height();
        if up {
            rect.y1 -= h;
            rect.y2 -= h;
            if rect.y2 <= 0 {
                return current;
            }
            rect.y1 = rect.y1.max(0);
        } else {
            rect.y1 += h;
            rect.y2 += h;
            if rect.y1 >= contents_height {
                return current;
            }
            // `setBottom(contents.height())`.
            rect.y2 = rect.y2.min(contents_height);
        }
        // Every tile overlapping the area, in list order, but the current.
        let set: Vec<usize> = (0..rects.len())
            .filter(|&i| i != current && QRect::from(rects[i]).intersects(&rect))
            .collect();
        if !set.is_empty() {
            return closest(rects, initial, &set);
        }
    }
}

/// A cursor key in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// To the tile before (Left arrow).
    Left,
    /// To the tile after (Right arrow).
    Right,
    /// To the nearest tile in the row above.
    Up,
    /// To the nearest tile in the row below.
    Down,
    /// To the first tile.
    Home,
    /// To the last tile.
    End,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_labels_get_the_minimum_tile() {
        assert_eq!(item_size(Size::new(0, 17)), Size::new(66, 66));
        assert_eq!(item_size(Size::new(58, 17)), Size::new(66, 66));
        assert_eq!(item_size(Size::new(59, 17)), Size::new(67, 66));
    }

    #[test]
    fn empty_list_has_no_content() {
        assert_eq!(layout(&[], 400, 17), Layout::default());
    }

    #[test]
    fn first_tile_in_a_row_never_wraps() {
        let l = layout(&[Size::new(300, 66), Size::new(66, 66)], 100, 12);
        assert_eq!(
            l.rects[0],
            Rect {
                x: 8,
                y: 8,
                w: 300,
                h: 66
            }
        );
        assert_eq!(
            l.rects[1],
            Rect {
                x: 8,
                y: 82,
                w: 66,
                h: 66
            }
        );
    }

    #[test]
    fn cursor_moves() {
        let sizes = vec![Size::new(66, 66); 5];
        let l = layout(&sizes, 8 + 74 * 3 + 17 + 1, 17);
        assert_eq!(l.rects[3].y, 82);
        assert_eq!(move_cursor(&l.rects, None, Move::Right), Some(0));
        assert_eq!(move_cursor(&l.rects, Some(1), Move::Down), Some(4));
        // Nothing below its own columns: it stays, as in Qt.
        assert_eq!(move_cursor(&l.rects, Some(2), Move::Down), Some(2));
        assert_eq!(move_cursor(&l.rects, Some(4), Move::Up), Some(1));
        assert_eq!(move_cursor(&l.rects, Some(0), Move::Up), Some(0));
        assert_eq!(move_cursor(&l.rects, Some(4), Move::Right), Some(4));
        assert_eq!(move_cursor(&l.rects, Some(0), Move::Left), Some(0));
        assert_eq!(move_cursor(&l.rects, Some(2), Move::End), Some(4));
        assert_eq!(move_cursor(&[], Some(2), Move::End), None);
    }
}
