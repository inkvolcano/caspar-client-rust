//! macOS: `NSScreen.screens`, as Qt's `QCocoaScreen` does. Cocoa measures in
//! points from the bottom-left of the primary screen (the first in the
//! list); Qt and winit flip that to top-left, and so does this.

use crate::{Rect, Screen, Screens, Units};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen};
use objc2_foundation::NSRect;

pub fn query() -> Option<Screens> {
    let mtm = MainThreadMarker::new()?;
    let all = NSScreen::screens(mtm);
    let primary_height = all.firstObject()?.frame().size.height;
    // qt_mac_flip: y measured down from the primary screen's top.
    let flip = |r: NSRect| {
        Rect::new(
            r.origin.x.round() as i32,
            (primary_height - (r.origin.y + r.size.height)).round() as i32,
            r.size.width.round() as i32,
            r.size.height.round() as i32,
        )
    };
    let screens = all
        .iter()
        .enumerate()
        .map(|(i, screen)| Screen {
            name: screen.localizedName().to_string(),
            geometry: flip(screen.frame()),
            available: flip(screen.visibleFrame()),
            scale: Some(screen.backingScaleFactor()),
            primary: i == 0,
        })
        .collect();
    Some(Screens {
        screens,
        units: Units::Logical,
    })
}

/// `QCursor::pos` (`NSEvent.mouseLocation`), flipped to top-left like the
/// screens.
pub fn cursor() -> Option<crate::Point> {
    let mtm = MainThreadMarker::new()?;
    let primary_height = NSScreen::screens(mtm).firstObject()?.frame().size.height;
    let at = NSEvent::mouseLocation();
    Some(crate::Point::new(
        at.x.floor() as i32,
        (primary_height - at.y).floor() as i32,
    ))
}
