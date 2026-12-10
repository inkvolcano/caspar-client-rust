//! The rundown view: the egui panel that draws the rundown tree, its tabs and
//! its timing bar, ported from the view half of `src/Widgets/Rundown`.
//!
//! The rundown's behaviour (autoplay, groups, undo, playout) is
//! `caspar-rundown`'s; this crate reads it through [`RundownViewModel`] and
//! answers with [`RundownAction`]s.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod animation;
pub mod colours;
pub mod format;
pub mod icons;
pub mod keys;
pub mod markers;
pub mod menus;
pub mod model;
pub mod open_from_url;
pub mod palette;
pub mod panel;
pub mod rows;
pub mod scroll_bar;
pub mod search;
pub mod tabs;
pub mod timing;
pub mod unsaved;

pub use model::{RundownAction, RundownViewModel};
pub use panel::RundownPanel;
