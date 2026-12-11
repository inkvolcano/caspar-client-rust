//! The settings and configuration dialogs of the CasparCG client, as egui
//! views: Settings (every section), the server, OSC output and import dialogs,
//! the server's casparcg.config editor, the layout editor and saved layouts,
//! About, Help, What's New and the Simple Mode icon picker.
//!
//! Everything a dialog does that is not drawing is in plain structs with
//! tests; the egui parts draw those structs. What the dialogs need from the
//! host is in [`host`]; the panel and layout preset rules are [`rules`].
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod appearance;
pub mod catalog;
pub mod change_list;
pub mod device_dialog;
pub mod dialog_rules;
pub mod host;
pub mod info_dialogs;
pub mod layout_editor;
pub mod mock;
pub mod modal;
pub mod rules;
pub mod server_config;
pub mod session;
pub mod settings_dialog;
