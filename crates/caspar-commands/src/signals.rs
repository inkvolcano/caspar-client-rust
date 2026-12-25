//! The Qt signals a command emits, as a queue its owner drains.
//!
//! The C++ commands are `QObject`s whose setters emit `fooChanged` and
//! `propertyChanged`; the Inspector, OSC subscriptions and clone groups listen.
//! Here a setter records the signal's name, and whoever holds the command takes
//! them with [`Signals::take`]. `blockSignals(true)` is [`Signals::set_blocked`].
//!
//! Signals are not part of a command's value: a clone starts with none and two
//! commands compare equal whatever is queued, so undo snapshots that clone and
//! compare commands see only their properties.

//!
//! Every emission also takes a number from one counter shared by all commands
//! ([`next_sequence`]), so a listener that drains many commands at once can
//! still put their signals in the order Qt would have delivered them.

use std::sync::atomic::{AtomicU64, Ordering};

static SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// The next number of the counter every emission draws from. Numbers only
/// grow, so a smaller number was drawn earlier.
pub fn next_sequence() -> u64 {
    SEQUENCE.fetch_add(1, Ordering::Relaxed)
}

/// The Qt signals a command emits, queued by name for the owner to collect.
#[derive(Debug, Default)]
pub struct Signals {
    blocked: bool,
    pending: Vec<&'static str>,
    sequence: Vec<u64>,
    /// For each pending signal, what [`Signals::emit_linked`] said about the
    /// clone group id at that moment; `None` for a plain [`Signals::emit`].
    linked: Vec<Option<bool>>,
}

impl Signals {
    /// Queues signal `name`, unless signals are blocked.
    pub fn emit(&mut self, name: &'static str) {
        if !self.blocked {
            self.pending.push(name);
            self.sequence.push(next_sequence());
            self.linked.push(None);
        }
    }

    /// [`Signals::emit`] for `cloneGroupIdChanged`, noting whether the
    /// command has a clone group id from now on. A listener that only sees
    /// the queue later can then tell which of the signals before and after
    /// it were emitted while the command was linked, as the original's
    /// listener (`setupCloneSupport`) tells by reading the id at once.
    pub fn emit_linked(&mut self, name: &'static str, linked: bool) {
        if !self.blocked {
            self.pending.push(name);
            self.sequence.push(next_sequence());
            self.linked.push(Some(linked));
        }
    }

    /// Everything emitted since the last take, oldest first.
    pub fn take(&mut self) -> Vec<&'static str> {
        self.sequence.clear();
        self.linked.clear();
        std::mem::take(&mut self.pending)
    }

    /// Like [`Signals::take`], each signal with the number it drew from
    /// [`next_sequence`] when it was emitted.
    pub fn take_in_sequence(&mut self) -> Vec<(u64, &'static str)> {
        self.linked.clear();
        let sequence = std::mem::take(&mut self.sequence);
        sequence
            .into_iter()
            .zip(std::mem::take(&mut self.pending))
            .collect()
    }

    /// Like [`Signals::take_in_sequence`], each signal also with what
    /// [`Signals::emit_linked`] noted for it (`None` for the others).
    pub fn take_in_sequence_linked(&mut self) -> Vec<(u64, &'static str, Option<bool>)> {
        let sequence = std::mem::take(&mut self.sequence);
        let linked = std::mem::take(&mut self.linked);
        sequence
            .into_iter()
            .zip(std::mem::take(&mut self.pending))
            .zip(linked)
            .map(|((n, name), linked)| (n, name, linked))
            .collect()
    }

    /// What has been emitted and not yet taken.
    pub fn pending(&self) -> &[&'static str] {
        &self.pending
    }

    /// `QObject::blockSignals`.
    pub fn set_blocked(&mut self, blocked: bool) {
        self.blocked = blocked;
    }

    /// Whether signals are blocked (`QObject::signalsBlocked`).
    pub fn blocked(&self) -> bool {
        self.blocked
    }

    /// Whether a clone, which has no signals and blocks none, would not be
    /// all that this is.
    pub fn copy_differs(&self) -> bool {
        self.blocked || !self.pending.is_empty()
    }
}

impl Clone for Signals {
    fn clone(&self) -> Self {
        Signals::default()
    }
}

impl PartialEq for Signals {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
