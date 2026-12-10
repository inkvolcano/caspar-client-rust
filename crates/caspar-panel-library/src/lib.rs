//! The Library panel, ported from `src/Widgets/Library` of the C++ client
//! (`LibraryWidget`, the seven `*TreeBaseWidget` trees and `DeviceFilterWidget`)
//! and `src/Widgets/PresetDialog`.
//!
//! * [`LibraryPanel`] holds the state and every behaviour of the original's
//!   slots; [`LibraryPanel::ui`] draws it with egui.
//! * [`LibraryViewModel`] is everything it reads from and tells the rest of
//!   the client. Its methods stand in for `DatabaseManager`, `DeviceManager`,
//!   `PanelHelper` and `EventManager`, which are other crates' work.
//! * [`drag`] builds the text the rundown, shotbox and template data editor
//!   receive when a row is dragged out, and reads it back.
//!
//! Sorting uses `caspar_common::media_listing`. The shell wires the panel in:
//! it forwards bus events to [`LibraryPanel::handle`] and the device and
//! repository events to their `on_*` methods, and owns the import and export
//! file dialogs.

pub mod deps;
pub mod device_filter;
pub mod drag;
pub mod events;
pub mod mock;
pub mod ograf;
pub mod panel;
pub mod presets;
pub mod qt;
pub mod rows;
pub mod tools;
mod view;

pub use deps::{DeviceModel, LibraryModel, LibraryViewModel, OgrafManifest, PresetModel};
pub use drag::{LibraryDrag, LIBRARY_DATA_ITEM_MIME, LIBRARY_ITEM_MIME};
pub use events::LibraryEvent;
pub use panel::{LibraryPanel, MenuAction, MenuEntry, Modifiers};
pub use presets::{PresetDialog, PresetDialogResult};
pub use rows::Page;
