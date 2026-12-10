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

/// The Qt signals a command emits, queued by name for the owner to collect.
#[derive(Debug, Default)]
pub struct Signals {
    blocked: bool,
    pending: Vec<&'static str>,
}

impl Signals {
    /// Queues signal `name`, unless signals are blocked.
    pub fn emit(&mut self, name: &'static str) {
        if !self.blocked {
            self.pending.push(name);
        }
    }

    /// Everything emitted since the last take, oldest first.
    pub fn take(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.pending)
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
