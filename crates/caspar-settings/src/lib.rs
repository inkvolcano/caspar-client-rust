//! Settings compatibility with the C++ CasparCG client and its Push tool.
//!
//! What the original keeps, and where:
//!
//! - **The client**: every setting, the panel layout and the named layout
//!   presets are rows in `~/.CasparCG/Client/Database.s3db` on every platform
//!   ([`paths::DataFolder`]; the database itself is `caspar-db`). The layout
//!   rows and the preset JSON are in [`layout`].
//! - **The Push tool**: `QSettings("CasparCG", "TemplatePush")`, which Qt puts
//!   in the registry on Windows, a preferences plist on macOS and an INI file
//!   on Linux ([`push`], [`Settings::native`]).
//!
//! The QSettings formats are reimplemented here, not wrapped: the INI reader
//! and writer ([`ini`]) are checked byte for byte against Qt 6.4 by the oracle
//! in `oracle/settings/`, and the registry ([`registry`]) and plist ([`mac`])
//! mappings follow `qsettings_win.cpp` and `qsettings_mac.cpp` line by line.

pub mod datastream;
pub mod ini;
pub mod layout;
pub mod mac;
pub mod paths;
mod pending_common;
pub mod push;
pub mod qjson;
mod qt;
pub mod registry;
pub mod store;
pub mod value;

pub use pending_common::PANEL_IDS;
pub use qt::number_shortest;
pub use store::{Backend, IniSettings, Settings, Status};
pub use value::Value;
