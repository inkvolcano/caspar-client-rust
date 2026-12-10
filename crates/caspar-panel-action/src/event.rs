//! `Core/Events/Action/AddActionItemEvent`.
//!
//! The original declares the event (one string, `getAction()`) and builds it
//! into the core library, but nothing posts it and nothing handles it. It is
//! carried over so the shell can route it if it ever does; [`crate::ActionList`]
//! (crate root) is what a handler would call.
//!
//! Stand-in: it belongs with the other event types in `caspar-core`'s
//! `events` module. This crate defines it locally because no panel crate
//! depends on another crate's UI-facing wiring; move it at merge.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddActionItemEvent {
    action: String,
}

impl AddActionItemEvent {
    pub fn new(action: &str) -> Self {
        Self {
            action: action.to_string(),
        }
    }

    pub fn action(&self) -> &str {
        &self.action
    }
}
