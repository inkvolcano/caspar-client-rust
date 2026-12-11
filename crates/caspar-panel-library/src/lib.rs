//! The Library panel, ported from `src/Widgets/Library` of the C++ client
//! (`LibraryWidget`, the seven `*TreeBaseWidget` trees and `DeviceFilterWidget`)
//! and `src/Widgets/PresetDialog`.
//!
//! * [`LibraryPanel`] holds the state and every behaviour of the original's
//!   slots; [`LibraryPanel::ui`] draws it with egui.
//! * [`LibraryViewModel`] is everything it reads from and tells the rest of
//!   the client: `DatabaseManager`, `DeviceManager`, `PanelHelper` and
//!   `EventManager` in the original. [`DbViewModel`] implements it over
//!   caspar-db; [`mock::MockViewModel`] is for tests and the example.
//! * [`bridge`] turns the panel's events into caspar-core bus events and back.
//! * [`drag`] builds the text the rundown, shotbox and template data editor
//!   receive when a row is dragged out, and reads it back.
//!
//! Sorting uses `caspar_common::media_listing`. The shell wires the panel in:
//! it forwards bus and device events through [`bridge::deliver`] and
//! [`bridge::deliver_device`], puts [`DbViewModel::take_events`] on the bus
//! with [`bridge::to_core`], and owns the import and export file dialogs.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

#[cfg(feature = "core")]
pub mod bridge;
pub mod db;
pub mod device_filter;
pub mod drag;
pub mod events;
pub mod icons;
pub mod mock;
pub mod ograf;
pub mod panel;
pub mod presets;
#[cfg(test)]
mod refresh_tests;
pub mod rows;
pub mod style;
pub mod tools;
mod view;
pub mod view_model;

pub use db::DbViewModel;
pub use drag::{LibraryDrag, LIBRARY_DATA_ITEM_MIME, LIBRARY_ITEM_MIME};
pub use events::LibraryEvent;
pub use panel::{LibraryPanel, MenuAction, MenuEntry, Modifiers, ScrollHint};
pub use presets::{PresetDialog, PresetDialogResult};
pub use rows::Page;
pub use style::LibraryStyle;
pub use view_model::{DeviceModel, LibraryModel, LibraryViewModel, OgrafManifest, PresetModel};
