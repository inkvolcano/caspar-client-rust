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
/// does in a static icon-mode list: left and right step through the order,
/// up and down go to the tile in the row above or below whose centre is
/// nearest, home and end to the first and last.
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
        Move::Up | Move::Down => {
            let here = rects[cur];
            let row_y = |want_above: bool| {
                rects
                    .iter()
                    .map(|r| r.y)
                    .filter(|&y| if want_above { y < here.y } else { y > here.y })
                    .fold(None, |best: Option<i32>, y| {
                        Some(match best {
                            None => y,
                            Some(b) if want_above => b.max(y),
                            Some(b) => b.min(y),
                        })
                    })
            };
            let Some(target_y) = row_y(key == Move::Up) else {
                return Some(cur);
            };
            rects
                .iter()
                .enumerate()
                .filter(|(_, r)| r.y == target_y)
                .min_by_key(|(_, r)| (r.center_x() - here.center_x()).abs())
                .map(|(i, _)| i)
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
        assert_eq!(move_cursor(&l.rects, Some(2), Move::Down), Some(4));
        assert_eq!(move_cursor(&l.rects, Some(4), Move::Up), Some(1));
        assert_eq!(move_cursor(&l.rects, Some(0), Move::Up), Some(0));
        assert_eq!(move_cursor(&l.rects, Some(4), Move::Right), Some(4));
        assert_eq!(move_cursor(&l.rects, Some(0), Move::Left), Some(0));
        assert_eq!(move_cursor(&l.rects, Some(2), Move::End), Some(4));
        assert_eq!(move_cursor(&[], Some(2), Move::End), None);
    }
}
