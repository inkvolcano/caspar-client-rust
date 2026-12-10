//! `MainWindow::constrainToScreen`, and bringing back a window whose screen
//! is gone.

use crate::{Point, Rect, Screen, Screens, Size, Units};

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

/// Where Qt opens a new top-level window that has no position of its own
/// (`QPlatformWindow::initialGeometry`, which the Windows and macOS plugins
/// call when they create the window; X11 leaves it to the window manager).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// Where the top-left corner of the window's inside goes (desktop
    /// units).
    pub inside: Point,
    /// Whether it was centred in the work area. A window of at least 8/9 of
    /// the work area across or down is not: it keeps the position it was
    /// given, 0,0 in device-independent pixels, mapped to the screen's
    /// pixels. On Windows a window whose inside lands on 0,0 has its frame
    /// there instead (`QWindowCreationContext` takes 0,0 to mean "default"
    /// and does not move the frame out by its borders).
    pub centred: bool,
}

/// `qRound`: halves go up (-2.5 is -2), unlike `f64::round`.
fn q_round(d: f64) -> i32 {
    (d + 0.5).floor() as i32
}

/// The screen Qt opens a new window on (`effectiveScreen` in
/// qplatformwindow.cpp): the primary one, unless there are several and the
/// mouse pointer is on another, which is then the one.
pub fn opening_screen(screens: &Screens, cursor: Option<Point>) -> Option<&Screen> {
    let primary = screens.primary()?;
    if screens.screens.len() > 1 {
        if let Some(on) = cursor.and_then(|c| screens.screen_at(c)) {
            return Some(on);
        }
    }
    Some(primary)
}

/// `QPlatformWindow::initialGeometry` for a top-level window whose inside is
/// `size` device-independent pixels (egui points) and whose position is
/// automatic, as the C++ main window is (MainWindow.ui only sets a size).
/// `cursor` is the mouse pointer in desktop units, when known. `None` when
/// there are no screens.
///
/// Qt works in device-independent pixels and maps them to the screen's
/// pixels around its top-left corner (`QHighDpi::toNativePixels`), which is
/// what this does with the screen's scale on Windows; macOS is in points
/// already.
pub fn opening(size: Size, screens: &Screens, cursor: Option<Point>) -> Option<Opening> {
    let screen = opening_screen(screens, cursor)?;
    let factor = match screens.units {
        Units::Physical => screen.scale.unwrap_or(1.0),
        Units::Logical => 1.0,
    };
    let origin = screen.geometry.top_left();
    // QHighDpi::scale: device-independent and native pixels share the
    // screen's top-left corner; the scaled offset from it is rounded with
    // qRound (`QPoint * qreal`), then the corner added back.
    let to_dip = |native: i32, origin: i32| q_round(f64::from(native - origin) / factor) + origin;
    let to_native = |dip: i32, origin: i32| q_round(f64::from(dip - origin) * factor) + origin;
    let a = screen.available;
    let available = Rect::new(
        to_dip(a.x, origin.x),
        to_dip(a.y, origin.y),
        q_round(f64::from(a.width) / factor),
        q_round(f64::from(a.height) / factor),
    );
    let centred = size.height < available.height * 8 / 9 && size.width < available.width * 8 / 9;
    let (left, top) = if centred {
        // QRect::moveCenter: x1 = cx - (x2 - x1) / 2.
        let center = available.center();
        (
            center.x - (size.width - 1) / 2,
            center.y - (size.height - 1) / 2,
        )
    } else {
        (0, 0)
    };
    Some(Opening {
        inside: Point::new(to_native(left, origin.x), to_native(top, origin.y)),
        centred,
    })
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
    /// `initialGeometry` on Windows desks (physical pixels): Qt centres
    /// MainWindow.ui's 1460x950 only where it is under 8/9 of the work area.
    /// tests/opening_oracle.rs checks many more against Qt itself.
    #[test]
    fn opening_centres_only_a_window_well_inside_the_work_area() {
        let size = Size::new(1460, 950);
        let one = |w, h, avail_h, scale| Screens {
            screens: vec![{
                let mut s = Screen::whole("one", Rect::new(0, 0, w, h), scale, true);
                s.available = Rect::new(0, 0, w, avail_h);
                s
            }],
            units: Units::Physical,
        };
        let at = |x, y, centred| {
            Some(Opening {
                inside: Point::new(x, y),
                centred,
            })
        };
        // 1920x1080 at 100% with a 40 px task bar: 950 is not under 924.
        assert_eq!(
            opening(size, &one(1920, 1080, 1040, 1.0), None),
            at(0, 0, false)
        );
        // 2560x1440 at 100%: centred in 2560x1400.
        assert_eq!(
            opening(size, &one(2560, 1440, 1400, 1.0), None),
            at(550, 225, true)
        );
        // 3840x2160 at 150%: 2560x1413 dip, centred there, back to pixels.
        assert_eq!(
            opening(size, &one(3840, 2160, 2120, 1.5), None),
            at(825, 348, true)
        );
        // 2560x1440 at 125%: 2048x1120 dip.
        assert_eq!(
            opening(size, &one(2560, 1440, 1400, 1.25), None),
            at(368, 106, true)
        );
        let none = Screens {
            screens: vec![],
            units: Units::Physical,
        };
        assert_eq!(opening(size, &none, None), None);
    }

    #[test]
    fn q_round_takes_halves_up() {
        assert_eq!(
            (q_round(2.5), q_round(-2.5), q_round(-2.6), q_round(0.49)),
            (3, -2, -3, 0)
        );
    }

    #[test]
    fn opening_uses_the_screen_under_the_pointer_when_there_are_several() {
        let mut screens = laptop_and_monitor();
        let size = Size::new(1460, 950);
        let primary = opening_screen(&screens, None).map(|s| s.name.clone());
        assert_eq!(
            primary.as_deref(),
            screens.primary().map(|s| s.name.as_str())
        );
        let other = screens
            .screens
            .iter()
            .find(|s| !s.primary)
            .cloned()
            .unwrap();
        let inside = Point::new(other.geometry.x + 10, other.geometry.y + 10);
        assert_eq!(opening_screen(&screens, Some(inside)), Some(&other));
        // Off every screen: the primary.
        assert_eq!(
            opening_screen(&screens, Some(Point::new(-99_999, 0))).map(|s| &s.name),
            screens.primary().map(|s| &s.name)
        );
        // One screen: the pointer does not matter.
        screens.screens.retain(|s| s.primary);
        assert_eq!(
            opening_screen(&screens, Some(inside)).map(|s| s.primary),
            Some(true)
        );
        assert!(opening(size, &screens, Some(inside)).is_some());
    }
}
