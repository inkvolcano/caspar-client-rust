//! `src/Shell/Mac/AppNap.mm`: keeps macOS from putting the client in App Nap.
//!
//! App Nap throttles timers and network reads of an app whose windows are
//! hidden or covered, which would delay AMCP, OSC and GPI work while the
//! client sits in the background during a show. The original holds an
//! `NSProcessInfo` activity for the whole of `main`; so does this guard.

use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

/// The `beginActivityWithOptions:reason:` options of the original.
pub const OPTIONS: NSActivityOptions =
    NSActivityOptions(NSActivityOptions::LatencyCritical.0 | NSActivityOptions::UserInitiated.0);

/// The reason the original gives.
pub const REASON: &str = "Disable App Nap";

/// `AppNap`: App Nap is off while this lives and back on when it is dropped.
#[must_use = "App Nap is only off while the guard lives"]
pub struct AppNap {
    activity: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

// A side effect on construction makes a `Default` impl misleading.
#[allow(clippy::new_without_default)]
impl AppNap {
    /// `AppNap::AppNap`: begins the activity.
    pub fn new() -> Self {
        let reason = NSString::from_str(REASON);
        let activity =
            NSProcessInfo::processInfo().beginActivityWithOptions_reason(OPTIONS, &reason);
        Self { activity }
    }
}

impl Drop for AppNap {
    /// `AppNap::~AppNap`: ends the activity.
    fn drop(&mut self) {
        // SAFETY: `endActivity:` is unsafe only because it takes any
        // NSObject; it must be a token `beginActivityWithOptions:reason:`
        // returned and not yet ended. `activity` is exactly that: it is set
        // only in `new`, is private, and this is the one place it is ended,
        // once, as the guard drops.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.activity) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_the_originals() {
        // NSActivityLatencyCritical | NSActivityUserInitiated.
        assert_eq!(OPTIONS.0, 0xFF_0000_0000 | 0x00FF_FFFF);
        assert!(OPTIONS.contains(NSActivityOptions::IdleSystemSleepDisabled));
    }

    #[test]
    fn begin_and_end() {
        let guard = AppNap::new();
        drop(guard);
        // A second activity can begin after the first ended.
        let _again = AppNap::new();
    }
}
