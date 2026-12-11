//! `src/Widgets/SafeStart`: a start with the parts most likely to fail on one
//! machine left off (the auto-save recovery offer, NDI, the sheet cache
//! server, the relay, the HTML template preview). Chosen by holding Shift at
//! start, or offered after a start that did not finish (StartupGuard). It
//! changes no setting: the next start is a normal one. Each of those places
//! asks [`active`].

use std::sync::atomic::{AtomicBool, Ordering};

static SAFE_START_ON: AtomicBool = AtomicBool::new(false);

/// Whether this start is a safe start.
pub fn active() -> bool {
    SAFE_START_ON.load(Ordering::Relaxed)
}

/// Marks this start as a safe start, or not.
pub fn set_active(on: bool) {
    SAFE_START_ON.store(on, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    #[test]
    fn off_until_set_and_back() {
        super::set_active(true);
        assert!(super::active());
        super::set_active(false);
        assert!(!super::active());
    }
}
