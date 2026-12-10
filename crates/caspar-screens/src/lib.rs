//! The screens the client's windows can be on, and the rules the original
//! uses to keep a window on one of them.
//!
//! The C++ client asks Qt (`QScreen::availableGeometry`, `screenAt`,
//! `primaryScreen`). egui only tells a window the size of the monitor it is
//! on, not where that monitor is, nor the part of it the task bar, the dock
//! or the menu bar leave free. [`query`] reads those from the OS the way Qt's
//! platform plugins do:
//!
//! | OS | Screens | Work area | Units |
//! |---|---|---|---|
//! | Windows | `EnumDisplayMonitors` | `MONITORINFO::rcWork` | physical pixels |
//! | macOS | `NSScreen.screens` | `visibleFrame` | points (flipped to top-left) |
//! | X11 | RandR monitors | `_NET_WORKAREA` of desktop 0, cut to each monitor | physical pixels |
//! | Wayland | - | - | positions are not exposed: [`query`] returns `None` |
//!
//! Everything here is in the desktop's own [`Units`], so screens with
//! different scale factors side by side (100% beside 200%) come out right:
//! winit reports window positions in physical pixels on Windows and X11 and
//! in points on macOS, and [`Screens::units_per_point`] converts egui's
//! points to whichever it is.
//!
//! [`constrain_to_screen`] is `MainWindow::constrainToScreen`; [`bring_back`]
//! is new (DIFFERENCES.md). `DialogPosition::moveNearCursor` is not here:
//! egui dialogs open inside the main window, so
//! `caspar_panel_inspector::dialog_position` clamps them to the window.

#![deny(missing_docs)]
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]

pub mod modal;
mod platform;
mod rules;
pub mod sound;

pub use rules::{
    bring_back, constrain_to_screen, fit_inside, opening, opening_screen, Constrained, Opening,
};

/// A point on the desktop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    /// Distance from the desktop's left edge.
    pub x: i32,
    /// Distance from the desktop's top edge.
    pub y: i32,
}

impl Point {
    /// A point at `x`, `y`.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// A width and a height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Size {
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

impl Size {
    /// A size of `width` by `height`.
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }
}

/// A rectangle as `QRect` holds it: [`Rect::right`] and [`Rect::bottom`] are
/// the last column and row inside it, one less than `x + width`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

impl Rect {
    /// A rectangle at `x`, `y` of `width` by `height`.
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// A rectangle at `top_left` of `size`.
    pub const fn from_point_size(top_left: Point, size: Size) -> Self {
        Self::new(top_left.x, top_left.y, size.width, size.height)
    }

    /// `QRect::left`.
    pub const fn left(&self) -> i32 {
        self.x
    }

    /// `QRect::top`.
    pub const fn top(&self) -> i32 {
        self.y
    }

    /// `QRect::right`: `x + width - 1`.
    pub const fn right(&self) -> i32 {
        self.x + self.width - 1
    }

    /// `QRect::bottom`: `y + height - 1`.
    pub const fn bottom(&self) -> i32 {
        self.y + self.height - 1
    }

    /// The top-left corner.
    pub const fn top_left(&self) -> Point {
        Point::new(self.x, self.y)
    }

    /// The size.
    pub const fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    /// `QRect::isEmpty`.
    pub const fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// `QRect::contains(QPoint)`.
    pub const fn contains(&self, p: Point) -> bool {
        !self.is_empty()
            && p.x >= self.left()
            && p.x <= self.right()
            && p.y >= self.top()
            && p.y <= self.bottom()
    }

    /// `QRect::operator&`: the part both cover, or an empty rectangle.
    pub fn intersected(&self, other: &Rect) -> Rect {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        if right <= left || bottom <= top {
            Rect::default()
        } else {
            Rect::new(left, top, right - left, bottom - top)
        }
    }

    /// The area both cover, in square units.
    pub fn overlap(&self, other: &Rect) -> i64 {
        let r = self.intersected(other);
        i64::from(r.width) * i64::from(r.height)
    }

    /// How far `p` is from this rectangle (0 inside it), squared.
    fn distance_squared(&self, p: Point) -> i64 {
        let dx = if p.x < self.left() {
            self.left() - p.x
        } else if p.x > self.right() {
            p.x - self.right()
        } else {
            0
        };
        let dy = if p.y < self.top() {
            self.top() - p.y
        } else if p.y > self.bottom() {
            p.y - self.bottom()
        } else {
            0
        };
        i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy)
    }

    /// The middle, as `QRect::center` rounds it.
    pub const fn center(&self) -> Point {
        Point::new(
            ((self.x as i64 + self.right() as i64) / 2) as i32,
            ((self.y as i64 + self.bottom() as i64) / 2) as i32,
        )
    }
}

/// The unit of the desktop's coordinates, which is the unit winit reports
/// window positions in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Units {
    /// Device pixels (Windows, X11). A window at 200% has two of these to
    /// each egui point.
    Physical,
    /// Points, one per egui point at any scale (macOS).
    Logical,
}

/// One screen (`QScreen`).
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// The OS's name for it (`QScreen::name`), e.g. `\\.\DISPLAY2`, `HDMI-1`.
    pub name: String,
    /// The whole screen (`QScreen::geometry`).
    pub geometry: Rect,
    /// What the task bar, dock and menu bar leave free
    /// (`QScreen::availableGeometry`).
    pub available: Rect,
    /// Its scale factor (1.5 at 150%), where the OS says.
    pub scale: Option<f64>,
    /// Whether it is the primary screen (`QGuiApplication::primaryScreen`).
    pub primary: bool,
}

impl Screen {
    /// A screen whose work area is all of it.
    pub fn whole(name: &str, geometry: Rect, scale: f64, primary: bool) -> Self {
        Self {
            name: name.to_string(),
            geometry,
            available: geometry,
            scale: Some(scale),
            primary,
        }
    }
}

/// Every screen, in the OS's order.
#[derive(Clone, Debug, PartialEq)]
pub struct Screens {
    /// The screens.
    pub screens: Vec<Screen>,
    /// The unit their rectangles are in.
    pub units: Units,
}

impl Screens {
    /// `QGuiApplication::primaryScreen`: the one marked primary, else the
    /// first.
    pub fn primary(&self) -> Option<&Screen> {
        self.screens
            .iter()
            .find(|s| s.primary)
            .or_else(|| self.screens.first())
    }

    /// `QGuiApplication::screenAt`: the screen whose geometry holds `point`.
    /// For a window placed at the pointer, e.g. a second viewport.
    pub fn screen_at(&self, point: Point) -> Option<&Screen> {
        self.screens.iter().find(|s| s.geometry.contains(point))
    }

    /// The screen a window with this frame is on (`QWidget::screen`): the one
    /// it covers most of, else the nearest one, which is what Windows'
    /// `MonitorFromWindow(MONITOR_DEFAULTTONEAREST)` and Qt's other platform
    /// plugins answer.
    pub fn screen_of(&self, frame: Rect) -> Option<&Screen> {
        let best = self
            .screens
            .iter()
            .map(|s| (s.geometry.overlap(&frame), s))
            .filter(|(area, _)| *area > 0)
            .max_by_key(|(area, _)| *area);
        if let Some((_, screen)) = best {
            return Some(screen);
        }
        let center = frame.center();
        self.screens
            .iter()
            .min_by_key(|s| s.geometry.distance_squared(center))
    }

    /// Whether any screen shows any part of `frame`.
    pub fn shows(&self, frame: Rect) -> bool {
        self.screens.iter().any(|s| s.geometry.overlap(&frame) > 0)
    }

    /// Desktop units per egui point for a window at `pixels_per_point`.
    pub fn units_per_point(&self, pixels_per_point: f32) -> f32 {
        match self.units {
            Units::Physical => pixels_per_point,
            Units::Logical => 1.0,
        }
    }
}

/// The screens as the OS reports them now, or `None` where the OS does not
/// say where screens are (Wayland) or asking failed.
///
/// On Windows and X11 this is a round trip to the OS (on X11 a new
/// connection); ask when something changed, not every frame. On macOS it
/// must be called on the main thread, as eframe's `App` methods are.
pub fn query() -> Option<Screens> {
    platform::query().filter(|s| !s.screens.is_empty())
}

/// The mouse pointer in desktop units (`QCursor::pos`), where Qt asks for it
/// to choose the screen a new window opens on: Windows and macOS. `None`
/// elsewhere, and when asking failed. On macOS it must be called on the main
/// thread.
pub fn cursor() -> Option<Point> {
    platform::cursor()
}
