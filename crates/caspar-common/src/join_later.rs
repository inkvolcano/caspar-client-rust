//! Letting a worker thread finish without the caller waiting for it.
//!
//! The window stops workers (a preview decoder, a stream reader) as the
//! operator moves on, and joining them there holds the frame until the
//! worker next looks at its stop flag (up to a read timeout, 100 ms for the
//! Live stream). [`join_later`] joins at once when the worker has finished
//! already and otherwise leaves the join to a thread of its own.

use std::thread::JoinHandle;

/// Join `handle` now if its thread has finished, or on a new thread named
/// `join-<what>` if not. A worker that cannot be handed over (no thread to
/// be had) is joined here.
pub fn join_later<T: Send + 'static>(handle: JoinHandle<T>, what: &str) {
    if handle.is_finished() {
        let _ = handle.join();
        return;
    }
    let slot = std::sync::Arc::new(std::sync::Mutex::new(Some(handle)));
    let for_thread = std::sync::Arc::clone(&slot);
    let spawned = std::thread::Builder::new()
        .name(format!("join-{what}"))
        .spawn(move || {
            let handle = for_thread.lock().unwrap_or_else(|p| p.into_inner()).take();
            if let Some(handle) = handle {
                let _ = handle.join();
            }
        });
    if spawned.is_err() {
        let handle = slot.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[test]
    fn a_slow_worker_is_not_waited_for_and_still_finishes() {
        let done = Arc::new(AtomicBool::new(false));
        let for_worker = Arc::clone(&done);
        let worker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            for_worker.store(true, Ordering::SeqCst);
        });
        let start = Instant::now();
        join_later(worker, "test");
        assert!(start.elapsed() < Duration::from_millis(200));
        let end = Instant::now() + Duration::from_secs(10);
        while !done.load(Ordering::SeqCst) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(done.load(Ordering::SeqCst));
    }

    #[test]
    fn a_finished_worker_is_joined_at_once() {
        let worker = std::thread::spawn(|| 7);
        while !worker.is_finished() {
            std::thread::sleep(Duration::from_millis(1));
        }
        join_later(worker, "test");
    }
}
