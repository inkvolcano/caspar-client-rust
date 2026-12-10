//! Waking the window when something arrives for it.
//!
//! The Qt client never polls: a queued signal wakes its event loop. The
//! window here only draws when egui is asked for a frame, so whatever hands
//! the window something to show (an event on a [`Bus`](crate::bus::Bus), an
//! OSC message for a subscriber, a GPI pulse) calls [`wake`], and the window
//! installs the one waker that asks for the frame ([`set_waker`]). With no
//! waker installed (tests, tools without a window) [`wake`] does nothing.

use std::sync::{Arc, RwLock};

type Waker = Arc<dyn Fn() + Send + Sync>;

static WAKER: RwLock<Option<Waker>> = RwLock::new(None);

/// Install the waker, replacing any before it. The window calls this once it
/// has a context to ask for frames on.
pub fn set_waker(waker: impl Fn() + Send + Sync + 'static) {
    *WAKER.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(waker));
}

/// Remove the waker.
pub fn clear_waker() {
    *WAKER.write().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Something arrived that the window may want to show. Cheap, callable from
/// any thread, as often as things arrive: the waker coalesces.
pub fn wake() {
    let waker = WAKER.read().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(waker) = waker {
        waker();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_publish_wakes_the_window_and_nothing_wakes_without_a_waker() {
        static WOKEN: AtomicUsize = AtomicUsize::new(0);
        let bus = crate::bus::Bus::new();
        let mut heard = bus.subscribe();
        set_waker(|| {
            WOKEN.fetch_add(1, Ordering::SeqCst);
        });
        bus.publish(1);
        assert!(WOKEN.load(Ordering::SeqCst) >= 1);
        clear_waker();
        let cleared = WOKEN.load(Ordering::SeqCst);
        bus.publish(2);
        wake();
        assert_eq!(WOKEN.load(Ordering::SeqCst), cleared);
        assert_eq!(heard.drain(), vec![1, 2]);
    }
}
