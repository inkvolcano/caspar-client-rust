//! When the window draws (work item 119).
//!
//! The Qt client redraws a widget when something changed and otherwise
//! sleeps. egui draws a frame when asked, so the window asks:
//!
//! * on input, which egui handles itself;
//! * when something arrives for it from the core (an event, an OSC batch, a
//!   GPI pulse): [`RepaintWaker`] is the waker `caspar_core::wake` calls;
//! * when a panel's own timer is due: each panel asks with
//!   `request_repaint_after` (the clock each second, a fading meter every
//!   40 ms, ...);
//! * and, as a safety net for the few queues nothing wakes for yet (a fetch
//!   finishing on a worker thread), every [`IDLE_POLL`].
//!
//! Before this the window asked for a frame every 50 ms whatever happened,
//! and re-sent its title every frame, which made egui draw flat out.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;

/// The longest the window goes without a frame when nothing asks for one.
pub const IDLE_POLL: Duration = Duration::from_millis(250);

/// The shortest gap between two frames that arrivals from the core ask for:
/// 25 a second, so a busy server cannot make the window draw faster than
/// the meters need. Input is not held back.
pub const BACKGROUND_GAP: Duration = Duration::from_millis(40);

/// How long to wait before the frame an arrival asks for, `since_last` after
/// the last frame began.
pub fn wake_delay(since_last: Duration) -> Duration {
    BACKGROUND_GAP.saturating_sub(since_last)
}

/// Asks for a frame when the core has something for the window, at most one
/// request until that frame begins.
#[derive(Clone)]
pub struct RepaintWaker {
    inner: Arc<Inner>,
}

struct Inner {
    ctx: egui::Context,
    epoch: Instant,
    /// When the last frame began, in µs since `epoch`.
    last_frame_us: AtomicU64,
    /// A frame has been asked for and has not begun.
    pending: AtomicBool,
}

impl RepaintWaker {
    /// A waker that asks `ctx` for frames.
    pub fn new(ctx: egui::Context) -> Self {
        Self {
            inner: Arc::new(Inner {
                ctx,
                epoch: Instant::now(),
                last_frame_us: AtomicU64::new(0),
                pending: AtomicBool::new(false),
            }),
        }
    }

    /// Make this the waker `caspar_core::wake::wake` calls.
    pub fn install(&self) {
        let waker = self.clone();
        caspar_core::wake::set_waker(move || waker.wake());
    }

    /// At the start of every frame.
    pub fn frame_began(&self) {
        let now = self.inner.epoch.elapsed().as_micros() as u64;
        self.inner.last_frame_us.store(now, Ordering::Relaxed);
        self.inner.pending.store(false, Ordering::Release);
    }

    /// Something arrived. From any thread.
    pub fn wake(&self) {
        if self.inner.pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let now = self.inner.epoch.elapsed().as_micros() as u64;
        let last = self.inner.last_frame_us.load(Ordering::Relaxed);
        let delay = wake_delay(Duration::from_micros(now.saturating_sub(last)));
        if delay.is_zero() {
            self.inner.ctx.request_repaint();
        } else {
            self.inner.ctx.request_repaint_after(delay);
        }
    }

    /// Whether a frame has been asked for since the last one began.
    pub fn is_pending(&self) -> bool {
        self.inner.pending.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arrival_after_a_quiet_spell_is_drawn_at_once() {
        assert_eq!(wake_delay(Duration::from_secs(2)), Duration::ZERO);
        assert_eq!(wake_delay(BACKGROUND_GAP), Duration::ZERO);
    }

    #[test]
    fn arrivals_close_behind_a_frame_wait_for_the_gap() {
        assert_eq!(
            wake_delay(Duration::from_millis(15)),
            Duration::from_millis(25)
        );
        assert_eq!(wake_delay(Duration::ZERO), BACKGROUND_GAP);
    }

    #[test]
    fn many_arrivals_ask_for_one_frame() {
        let ctx = egui::Context::default();
        let asked = Arc::new(AtomicU64::new(0));
        let counter = Arc::clone(&asked);
        ctx.set_request_repaint_callback(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let waker = RepaintWaker::new(ctx);
        waker.frame_began();
        for _ in 0..1000 {
            waker.wake();
        }
        assert!(waker.is_pending());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        waker.frame_began();
        assert!(!waker.is_pending());
        // The next arrival asks again.
        waker.wake();
        assert!(waker.is_pending());
    }
}
