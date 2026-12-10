//! The Action panel, ported from `src/Widgets/Action/ActionWidget` and
//! `src/Core/Events/Action/AddActionItemEvent` of the C++ client.
//!
//! In the original this is a placeholder: an "Actions" tab with an empty
//! wrapping tile list, hidden by `MainWindow` at start, and an event type
//! nothing sends. The port reproduces it exactly (layout and colours are
//! checked against Qt by `oracle/panel_action`) so the shell can place it
//! where the original had it, under the rundown, and keep it hidden.
//!
//! * [`ActionPanel`] draws the panel over an [`ActionViewModel`].
//! * [`ActionList`] is a ready view model: a list of labels plus a theme,
//!   with [`ActionList::handle`] for [`AddActionItemEvent`].
//! * [`layout`] is the pure Qt list layout; [`style`] the theme values.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod event;
pub mod layout;
pub mod panel;
pub mod style;

pub use event::AddActionItemEvent;
pub use panel::{ActionPanel, ActionResponse, ActionViewModel, SHOWN_BY_DEFAULT, TAB_TITLE};
pub use style::Theme;

/// The plain view model: the tiles' labels and the theme.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionList {
    /// The tiles' labels, in order.
    pub labels: Vec<String>,
    /// The theme the tiles are painted in.
    pub theme: Theme,
}

impl ActionList {
    /// An empty list in `theme`.
    pub fn new(theme: Theme) -> Self {
        Self {
            labels: Vec::new(),
            theme,
        }
    }

    /// Adds a tile for an [`AddActionItemEvent`]. The original never handles
    /// the event; this is what `addItem(event.getAction())` would be.
    pub fn handle(&mut self, event: &AddActionItemEvent) {
        self.labels.push(event.action().to_string());
    }
}

impl ActionViewModel for ActionList {
    fn labels(&self) -> &[String] {
        &self.labels
    }

    fn theme(&self) -> Theme {
        self.theme
    }
}
