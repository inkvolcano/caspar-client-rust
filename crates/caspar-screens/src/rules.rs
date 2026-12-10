//! `MainWindow::constrainToScreen`, and bringing back a window whose screen
//! is gone.

use crate::{Point, Rect, Screens, Size};

/// What [`constrain_to_screen`] does to a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Constrained {
    /// The window's new maximum size (`setMaximumSize`).
    pub maximum: Size,
    /// Its new size, when it was larger than the screen (`resize`).
    pub size: Option<Size>,
    /// Its new frame position, when it started above or left of the work
    /// area (`move`).
    pub position: Option<Point>,
}

/// `MainWindow::constrainToScreen`, run at start-up and after every layout
/// rebuild. `position` is the window frame's top-left (`QWidget::pos`),
/// `size` the size inside the frame (`QWidget::size`), `available` the work
/// area of the screen the window is on.
///
/// The maximum becomes the work area's size, a larger window shrinks to it,
/// and a window that starts above or left of the work area moves to its
/// edge. A window hanging off the right or bottom stays where it is: the
/// original never moves it back that way.
pub fn constrain_to_screen(position: Point, size: Size, available: Rect) -> Constrained {
    let maximum = available.size();
    let resized = (size.height > available.height || size.width > available.width).then(|| {
        Size::new(
            size.width.min(available.width),
            size.height.min(available.height),
        )
    });
    let mut moved = position;
    if moved.y < available.y {
        moved = Point::new(moved.x, available.y);
    }
    if moved.x < available.x {
        moved = Point::new(available.x, moved.y);
    }
    Constrained {
        maximum,
        size: resized,
        position: (moved != position).then_some(moved),
    }
}

/// Where to put a window whose frame no screen shows any more (the monitor
/// it was on was unplugged, or a saved position belongs to a desk that is
/// not this one): centred in the primary screen's work area, or at its
/// top-left when the window is larger. `None` while some screen still shows
/// it, or when there are no screens.
///
/// The original has no counterpart: Qt and Windows move such windows
/// themselves on most systems, but X11 window managers and macOS after a
/// display change do not always.
pub fn bring_back(frame: Rect, screens: &Screens) -> Option<Point> {
    if screens.shows(frame) {
        return None;
    }
    let available = screens.primary()?.available;
    Some(Point::new(
        available.x + ((available.width - frame.width) / 2).max(0),
        available.y + ((available.height - frame.height) / 2).max(0),
    ))
}

/// Where Qt puts a new top-level window that nobody placed
/// (`QPlatformWindow::initialGeometry` with `positionAutomatic`, as the
/// C++ `MainWindow` is: `MainWindow.ui` only resizes it). `frame` is the
/// window's frame and `inside` the part inside the frame, both where the OS
/// opened it; `requested` is the size the window asked for (1460x950 points
/// in desktop units) and `available` its screen's work area.
///
/// When the requested size is under 8/9 of the work area both ways, the
/// inside is centred on the work area with `QRect::moveCenter`'s rounding.
/// Otherwise the window keeps the geometry's 0,0, which the Windows plugin
/// takes as the frame's top-left corner; here that is the work area's
/// top-left (the same on a primary screen with the task bar at the bottom or
/// side, and where `constrainToScreen` moves it when the task bar is on top).
pub fn initial_position(frame: Rect, inside: Rect, requested: Size, available: Rect) -> Point {
    if requested.height < available.height * 8 / 9 && requested.width < available.width * 8 / 9 {
        // QRect::center, then QRect::moveCenter for the inside's size.
        let cx = (available.x + (available.x + available.width - 1)) / 2;
        let cy = (available.y + (available.y + available.height - 1)) / 2;
        let x = cx - (inside.width - 1) / 2;
        let y = cy - (inside.height - 1) / 2;
        Point::new(x - (inside.x - frame.x), y - (inside.y - frame.y))
    } else {
        Point::new(available.x, available.y)
    }
}

/// Where to put a window whose frame runs past the right or bottom edge of
/// `available` so that all of it is inside: moved left and up as far as it
/// has to, but never past the left or top edge (a frame larger than the
/// work area keeps its top-left corner there). `None` when it fits already.
///
/// For a window that has just opened or whose screen just changed: Windows
/// opens a window at its default cascade spot (e.g. 488,488 at 250%) without
/// checking that it fits, and Qt centres a new window that fits. Not used
/// after a layout rebuild, where the original moves only up and left.
pub fn fit_inside(frame: Rect, available: Rect) -> Option<Point> {
    let fit = |pos: i32, len: i32, start: i32, room: i32| pos.min(start + room - len).max(start);
    let to = Point::new(
        fit(frame.x, frame.width, available.x, available.width),
        fit(frame.y, frame.height, available.y, available.height),
    );
    (to != frame.top_left()).then_some(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, Units};

    fn laptop_and_monitor() -> Screens {
        // A 1920x1080 laptop at 150% on the left with a 48 px task bar, and a
        // 2560x1440 monitor at 100% to its right, top-aligned.
        let mut laptop = Screen::whole("\\\\.\\DISPLAY1", Rect::new(0, 0, 1920, 1080), 1.5, true);
        laptop.available = Rect::new(0, 0, 1920, 1032);
        let monitor = Screen::whole(
            "\\\\.\\DISPLAY2",
            Rect::new(1920, 0, 2560, 1440),
            1.0,
            false,
        );
        Screens {
            screens: vec![laptop, monitor],
            units: Units::Physical,
        }
    }

    #[test]
    fn constrain_caps_to_the_work_area_not_the_monitor() {
        let available = Rect::new(0, 0, 1366, 728); // 768 minus a 40 px task bar
        let c = constrain_to_screen(Point::new(10, 10), Size::new(1460, 950), available);
        assert_eq!(c.maximum, Size::new(1366, 728));
        assert_eq!(c.size, Some(Size::new(1366, 728)));
        assert_eq!(c.position, None);
    }

    #[test]
    fn constrain_moves_only_up_and_left_edges_back() {
        let available = Rect::new(0, 30, 1920, 1050); // menu bar on top
        let c = constrain_to_screen(Point::new(-20, 0), Size::new(800, 600), available);
        assert_eq!(c.size, None);
        assert_eq!(c.position, Some(Point::new(0, 30)));
        // Off the right and bottom: left where it is.
        let c = constrain_to_screen(Point::new(1800, 900), Size::new(800, 600), available);
        assert_eq!(c.position, None);
    }

    #[test]
    fn constrain_on_a_second_screen_uses_that_screens_origin() {
        let screens = laptop_and_monitor();
        let frame = Rect::new(1900, -5, 1460, 950);
        let screen = screens.screen_of(frame).unwrap();
        assert_eq!(screen.name, "\\\\.\\DISPLAY2");
        let c = constrain_to_screen(frame.top_left(), frame.size(), screen.available);
        assert_eq!(c.position, Some(Point::new(1920, 0)));
        assert_eq!(c.size, None);
    }

    // difference: screens/window-no-screen-shows-comes-back
    #[test]
    fn a_window_whose_monitor_is_gone_comes_back_to_the_primary() {
        let mut screens = laptop_and_monitor();
        let on_monitor = Rect::new(2200, 100, 1460, 950);
        assert_eq!(bring_back(on_monitor, &screens), None);
        screens.screens.pop(); // unplugged
        assert_eq!(
            bring_back(on_monitor, &screens),
            Some(Point::new((1920 - 1460) / 2, (1032 - 950) / 2))
        );
        // Larger than the work area: its top-left corner.
        assert_eq!(
            bring_back(Rect::new(3000, 0, 2400, 1300), &screens),
            Some(Point::new(0, 0))
        );
    }

    #[test]
    fn a_window_partly_on_a_screen_stays() {
        let screens = laptop_and_monitor();
        assert_eq!(bring_back(Rect::new(4400, 1400, 800, 600), &screens), None);
        assert_eq!(
            bring_back(Rect::new(4480, 0, 800, 600), &screens),
            Some(Point::new(560, 216))
        );
    }

    #[test]
    fn screen_of_takes_the_larger_overlap_then_the_nearest() {
        let screens = laptop_and_monitor();
        assert_eq!(
            screens
                .screen_of(Rect::new(1500, 0, 1000, 500))
                .unwrap()
                .name,
            "\\\\.\\DISPLAY2"
        );
        assert_eq!(
            screens
                .screen_of(Rect::new(1000, 0, 1000, 500))
                .unwrap()
                .name,
            "\\\\.\\DISPLAY1"
        );
        // Below the laptop, on no screen: the laptop is nearer.
        assert_eq!(
            screens
                .screen_of(Rect::new(100, 1500, 300, 200))
                .unwrap()
                .name,
            "\\\\.\\DISPLAY1"
        );
    }

    #[test]
    fn rect_matches_qrect() {
        let r = Rect::new(10, 20, 100, 50);
        assert_eq!((r.right(), r.bottom()), (109, 69));
        assert!(r.contains(Point::new(109, 69)));
        assert!(!r.contains(Point::new(110, 69)));
        assert_eq!(r.center(), Point::new(59, 44));
        assert_eq!(
            r.intersected(&Rect::new(100, 60, 50, 50)),
            Rect::new(100, 60, 10, 10)
        );
        assert!(Rect::new(0, 0, 10, 10)
            .intersected(&Rect::new(10, 0, 10, 10))
            .is_empty());
    }

    #[test]
    fn fit_inside_pulls_a_frame_back_from_the_right_and_bottom() {
        // 3840x2400 at 250% with a 120 px task bar; the window at Windows'
        // default spot.
        let available = Rect::new(0, 0, 3840, 2280);
        assert_eq!(
            fit_inside(Rect::new(488, 488, 3682, 2280), available),
            Some(Point::new(158, 0))
        );
        assert_eq!(fit_inside(Rect::new(10, 10, 800, 600), available), None);
        // Larger than the work area: its corner stays at the work area's.
        assert_eq!(
            fit_inside(Rect::new(300, 300, 4000, 2500), available),
            Some(Point::new(0, 0))
        );
        // On a second screen, within that screen.
        let right = Rect::new(3840, 0, 1920, 1040);
        assert_eq!(
            fit_inside(Rect::new(5000, 100, 1460, 950), right),
            Some(Point::new(4300, 90))
        );
    }

    #[test]
    fn a_new_window_too_big_to_centre_goes_to_the_work_area_corner() {
        // 3840x2400 at 250%: 1460x950 points is 3650x2375 px, more than 8/9
        // of the 3840x2280 work area's height.
        let available = Rect::new(0, 0, 3840, 2280);
        let frame = Rect::new(488, 488, 3682, 2280);
        let inside = Rect::new(504, 566, 3650, 2186);
        assert_eq!(
            initial_position(frame, inside, Size::new(3650, 2375), available),
            Point::new(0, 0)
        );
        // 1920x1080 at 100% with a 48 px task bar: 950 > 1032 * 8/9 = 917.
        assert_eq!(
            initial_position(
                Rect::new(26, 26, 1476, 989),
                Rect::new(34, 57, 1460, 950),
                Size::new(1460, 950),
                Rect::new(0, 0, 1920, 1032)
            ),
            Point::new(0, 0)
        );
    }

    #[test]
    fn a_new_window_that_fits_is_centred_on_its_inside() {
        // 2560x1440, 48 px task bar: 1460 < 2275 and 950 < 1237.
        let available = Rect::new(0, 0, 2560, 1392);
        let frame = Rect::new(26, 26, 1476, 989);
        let inside = Rect::new(34, 57, 1460, 950);
        // Centre (1279, 695); the inside goes to 1279 - 729 = 550,
        // 695 - 474 = 221, the frame 8 and 31 px further out.
        assert_eq!(
            initial_position(frame, inside, Size::new(1460, 950), available),
            Point::new(542, 190)
        );
    }
}
