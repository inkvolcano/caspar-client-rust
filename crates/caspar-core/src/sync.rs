//! Locking that carries on past a panicked holder.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Lock a mutex, carrying on with the data if a holder panicked.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The primitives the parts checked under loom are built on (item 355):
/// `Bus<T>` and the GPI handle/runtime pair. Normally std and tokio; built
/// with `RUSTFLAGS="--cfg caspar_loom"` they are loom's, so the loom models
/// in `tests/loom.rs` explore every interleaving of the real code. See
/// docs/concurrency.md.
pub(crate) mod shim {
    #[cfg(not(caspar_loom))]
    pub(crate) use std::sync::atomic::{AtomicBool, Ordering};
    #[cfg(not(caspar_loom))]
    pub(crate) use std::sync::{Arc, Mutex};
    #[cfg(not(caspar_loom))]
    pub(crate) use tokio::sync::mpsc;

    #[cfg(caspar_loom)]
    pub(crate) use super::loom_mpsc as mpsc;
    #[cfg(caspar_loom)]
    pub(crate) use loom::sync::atomic::{AtomicBool, Ordering};
    #[cfg(caspar_loom)]
    pub(crate) use loom::sync::{Arc, Mutex};

    /// [`super::lock`] for the shim's mutex.
    pub(crate) fn lock<T>(mutex: &Mutex<T>) -> crate::sync::shim::Guard<'_, T> {
        mutex
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[cfg(not(caspar_loom))]
    pub(crate) type Guard<'a, T> = std::sync::MutexGuard<'a, T>;
    #[cfg(caspar_loom)]
    pub(crate) type Guard<'a, T> = loom::sync::MutexGuard<'a, T>;
}

/// tokio's unbounded mpsc channel, the parts of it the client uses, on loom
/// primitives: a queue under a mutex and an `AtomicWaker`. Only built for
/// the loom models; the client itself always runs tokio's.
#[cfg(caspar_loom)]
pub mod loom_mpsc {
    use std::collections::VecDeque;
    use std::task::{Context, Poll};

    use loom::future::AtomicWaker;
    use loom::sync::{Arc, Mutex};

    pub use tokio::sync::mpsc::error::{SendError, TryRecvError};

    struct State<T> {
        queue: VecDeque<T>,
        senders: usize,
        receiver: bool,
    }

    struct Chan<T> {
        state: Mutex<State<T>>,
        waker: AtomicWaker,
    }

    /// `tokio::sync::mpsc::UnboundedSender`.
    pub struct UnboundedSender<T>(Arc<Chan<T>>);
    /// `tokio::sync::mpsc::UnboundedReceiver`.
    pub struct UnboundedReceiver<T>(Arc<Chan<T>>);

    /// `tokio::sync::mpsc::unbounded_channel`.
    pub fn unbounded_channel<T>() -> (UnboundedSender<T>, UnboundedReceiver<T>) {
        let chan = Arc::new(Chan {
            state: Mutex::new(State {
                queue: VecDeque::new(),
                senders: 1,
                receiver: true,
            }),
            waker: AtomicWaker::new(),
        });
        (UnboundedSender(chan.clone()), UnboundedReceiver(chan))
    }

    impl<T> Clone for UnboundedSender<T> {
        fn clone(&self) -> Self {
            self.0.state.lock().unwrap().senders += 1;
            UnboundedSender(self.0.clone())
        }
    }

    impl<T> Drop for UnboundedSender<T> {
        fn drop(&mut self) {
            let last = {
                let mut state = self.0.state.lock().unwrap();
                state.senders -= 1;
                state.senders == 0
            };
            if last {
                self.0.waker.wake();
            }
        }
    }

    impl<T> UnboundedSender<T> {
        /// `send`.
        pub fn send(&self, value: T) -> Result<(), SendError<T>> {
            {
                let mut state = self.0.state.lock().unwrap();
                if !state.receiver {
                    return Err(SendError(value));
                }
                state.queue.push_back(value);
            }
            self.0.waker.wake();
            Ok(())
        }

        /// `is_closed`.
        pub fn is_closed(&self) -> bool {
            !self.0.state.lock().unwrap().receiver
        }
    }

    impl<T> Drop for UnboundedReceiver<T> {
        fn drop(&mut self) {
            let mut state = self.0.state.lock().unwrap();
            state.receiver = false;
            state.queue.clear();
        }
    }

    impl<T> UnboundedReceiver<T> {
        /// `try_recv`.
        pub fn try_recv(&mut self) -> Result<T, TryRecvError> {
            let mut state = self.0.state.lock().unwrap();
            match state.queue.pop_front() {
                Some(value) => Ok(value),
                None if state.senders == 0 => Err(TryRecvError::Disconnected),
                None => Err(TryRecvError::Empty),
            }
        }

        /// `poll_recv`.
        pub fn poll_recv(&mut self, cx: &mut Context<'_>) -> Poll<Option<T>> {
            self.0.waker.register_by_ref(cx.waker());
            match self.try_recv() {
                Ok(value) => Poll::Ready(Some(value)),
                Err(TryRecvError::Disconnected) => Poll::Ready(None),
                Err(TryRecvError::Empty) => Poll::Pending,
            }
        }

        /// `recv`.
        pub async fn recv(&mut self) -> Option<T> {
            std::future::poll_fn(|cx| self.poll_recv(cx)).await
        }

        /// `blocking_recv`.
        pub fn blocking_recv(&mut self) -> Option<T> {
            loom::future::block_on(self.recv())
        }

        /// `len`.
        pub fn len(&self) -> usize {
            self.0.state.lock().unwrap().queue.len()
        }

        /// `is_empty`.
        pub fn is_empty(&self) -> bool {
            self.len() == 0
        }
    }
}
