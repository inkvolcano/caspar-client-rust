//! `DialogPosition::moveNearCursor` from src/Widgets/Inspector/DialogPosition.h.
//!
//! Place a dialog near the cursor (above-left), clamped to the screen the
//! cursor is on so it can never open outside the visible area.

/// A screen's available geometry, in Qt's terms: `right()` is
/// `left + width - 1`, `bottom()` is `top + height - 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenRect {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

impl ScreenRect {
    /// The first x past the right edge.
    pub fn right(&self) -> i32 {
        self.left + self.width - 1
    }
    /// The first y past the bottom edge.
    pub fn bottom(&self) -> i32 {
        self.top + self.height - 1
    }
}

/// Where the dialog's top-left corner goes. `screen` is the screen under the
/// cursor, or the primary screen when there is none under it, or `None` when
/// there is no screen at all (the position is then not clamped).
pub fn move_near_cursor(
    cursor: (i32, i32),
    dialog: (i32, i32),
    screen: Option<ScreenRect>,
) -> (i32, i32) {
    let (width, height) = dialog;
    let mut x = cursor.0 - width + 40;
    let mut y = cursor.1 - height - 10;

    if let Some(available) = screen {
        x = qtcompat::q_bound(available.left, x, available.right() - width);
        y = qtcompat::q_bound(available.top, y, available.bottom() - height);
    }

    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: ScreenRect = ScreenRect {
        left: 0,
        top: 0,
        width: 1920,
        height: 1080,
    };

    #[test]
    fn opens_above_left_of_the_cursor() {
        assert_eq!(
            move_near_cursor((1000, 600), (300, 200), Some(SCREEN)),
            (740, 390)
        );
    }

    #[test]
    fn clamped_to_the_top_left() {
        assert_eq!(move_near_cursor((10, 10), (300, 200), Some(SCREEN)), (0, 0));
    }

    #[test]
    fn clamped_to_the_bottom_right_one_pixel_in() {
        // Qt's right() is one less than left + width, so the dialog stops a pixel short.
        assert_eq!(
            move_near_cursor((5000, 5000), (300, 200), Some(SCREEN)),
            (1619, 879)
        );
    }

    #[test]
    fn a_dialog_larger_than_the_screen_sticks_to_the_top_left() {
        // qBound returns min when max < min.
        assert_eq!(
            move_near_cursor((500, 500), (3000, 2000), Some(SCREEN)),
            (0, 0)
        );
    }

    #[test]
    fn a_second_screen_offsets_the_clamp() {
        let right = ScreenRect {
            left: 1920,
            top: 0,
            width: 1280,
            height: 1024,
        };
        assert_eq!(
            move_near_cursor((1930, 50), (300, 200), Some(right)),
            (1920, 0)
        );
    }

    #[test]
    fn no_screen_means_no_clamp() {
        assert_eq!(move_near_cursor((10, 10), (300, 200), None), (-250, -200));
    }
}
