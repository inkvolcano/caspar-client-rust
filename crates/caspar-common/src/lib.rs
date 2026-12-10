//! The client's testable rules, ported from `src/Common` of the C++ client.
//!
//! Each module corresponds to one header there and keeps its name, so a reader
//! can hold the two side by side.

pub mod media_listing;
pub mod stream_command;
pub mod timecode;
pub mod xml;

pub mod bug_report_rules;
pub mod channel_badge;
pub mod client_release;
pub mod git_blob_sha;
pub mod global;
pub mod hotkey_release;
pub mod layout_preset;
pub mod log_lines;
pub mod log_retention;
pub mod panel_fit;
pub mod panel_placement;
pub mod panel_registry;
pub mod playout;
mod qchar;
pub mod server_config_schema;
pub mod server_config_xml;
pub mod server_releases;
pub mod startup_guard;
mod xml_stream;
