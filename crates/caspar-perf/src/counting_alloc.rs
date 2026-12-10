//! A global allocator that counts, per thread, the allocations made on it
//! (and, when asked, keeps the stack of every Nth), for the per-frame
//! allocation gates ([`caspar-perf-gates`'s `work::alloc`]).
//!
//! Only `perf-gates` installs it (`#[global_allocator]` in `main.rs`); the
//! client never does. Every call goes straight to [`System`]; the counts are
//! plain thread-local cells, so reading them costs nothing and other threads
//! (the AMCP runtime, the OSC listener) never show in the window thread's
//! figures.

use std::alloc::{GlobalAlloc, Layout, System};
use std::backtrace::Backtrace;
use std::cell::{Cell, RefCell};

thread_local! {
    static CALLS: Cell<u64> = const { Cell::new(0) };
    static BYTES: Cell<u64> = const { Cell::new(0) };
    /// Every how many allocations a stack is kept (0: never).
    static SAMPLE_EVERY: Cell<u64> = const { Cell::new(0) };
    /// Set while a stack is taken, so its own allocations are not sampled.
    static SAMPLING: Cell<bool> = const { Cell::new(false) };
    static SAMPLES: RefCell<Vec<Backtrace>> = const { RefCell::new(Vec::new()) };
}

/// The allocator: [`System`], counting.
#[derive(Debug, Clone, Copy, Default)]
pub struct CountingAlloc;

fn count(bytes: usize) {
    // `try_with`: a thread being torn down may still free and allocate.
    let calls = CALLS
        .try_with(|c| {
            let n = c.get().wrapping_add(1);
            c.set(n);
            n
        })
        .unwrap_or(0);
    let _ = BYTES.try_with(|b| b.set(b.get().wrapping_add(bytes as u64)));
    let every = SAMPLE_EVERY.try_with(Cell::get).unwrap_or(0);
    if every > 0 && calls.is_multiple_of(every) && !SAMPLING.try_with(Cell::get).unwrap_or(true) {
        SAMPLING.set(true);
        let stack = Backtrace::force_capture();
        let _ = SAMPLES.try_with(|s| s.borrow_mut().push(stack));
        SAMPLING.set(false);
    }
}

/// Keeps the stack of every `every`th allocation on this thread from now on
/// (0 stops), to find where allocations come from (`perf-gates
/// alloc-window --sample N`). Slow: for looking, not for the gates.
pub fn sample_this_thread(every: u64) {
    SAMPLE_EVERY.set(every);
}

/// The stacks kept on this thread so far; they are forgotten here.
pub fn take_samples() -> Vec<Backtrace> {
    SAMPLING.set(true);
    let taken = SAMPLES.with(|s| std::mem::take(&mut *s.borrow_mut()));
    SAMPLING.set(false);
    taken
}

// SAFETY: every method forwards its arguments unchanged to `System`, which
// upholds `GlobalAlloc`'s contract. Counting touches only const-initialised
// thread-local cells, which neither allocate nor unwind. Sampling, which only
// a thread that asked for it does, takes a stack and keeps it: that
// allocates again, through this allocator, with `SAMPLING` set so it is not
// sampled in turn.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: the caller's `layout` contract is passed on as it is.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: as for `alloc`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System` through this allocator with
        // `layout`, as the caller promises.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count(new_size);
        // SAFETY: as for `dealloc`, and `new_size` is the caller's.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

/// Allocations (including reallocations) and bytes asked for on this thread
/// since it started. Subtract two readings to count a stretch of work.
pub fn this_thread() -> (u64, u64) {
    (
        CALLS.try_with(Cell::get).unwrap_or(0),
        BYTES.try_with(Cell::get).unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_this_thread_only() {
        let layout = Layout::from_size_align(24, 8).unwrap();
        let before = this_thread();
        // SAFETY: a non-zero layout; the block is grown with the same layout
        // and freed once with the layout it then has.
        unsafe {
            let p = CountingAlloc.alloc(layout);
            assert!(!p.is_null());
            p.write_bytes(7, 24);
            let p = CountingAlloc.realloc(p, layout, 48);
            assert!(!p.is_null());
            assert_eq!(*p.add(23), 7);
            CountingAlloc.dealloc(p, Layout::from_size_align(48, 8).unwrap());
            let z = CountingAlloc.alloc_zeroed(layout);
            assert_eq!(*z.add(5), 0);
            CountingAlloc.dealloc(z, layout);
        }
        assert_eq!(this_thread(), (before.0 + 3, before.1 + 24 + 48 + 24));
        let other = std::thread::spawn(this_thread).join().unwrap();
        assert_eq!(other, (0, 0));
    }
}
