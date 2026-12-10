//! The client's testable rules, ported from `src/Common` of the C++ client.
//!
//! Each module corresponds to one header there and keeps its name, so a reader
//! can hold the two side by side.

pub mod as_run_log;
pub mod auto_save_naming;
pub mod bug_report_rules;
pub mod channel_badge;
pub mod check_in_target;
pub mod client_release;
pub mod drop_rules;
pub mod find_replace_rules;
pub mod frozen_rules;
pub mod git_blob_sha;
pub mod global;
pub mod hotkey_release;
pub mod inspector_undo_rules;
pub mod layout_preset;
pub mod live_run_sheet_rules;
pub mod log_lines;
pub mod log_retention;
pub mod media_listing;
pub mod panel_fit;
pub mod panel_placement;
pub mod panel_registry;
pub mod playout;
pub mod readiness_rules;
pub mod run_sheet_rules;
pub mod rundown_timing;
pub mod rundown_versions;
pub mod server_config_schema;
pub mod server_config_xml;
pub mod server_releases;
pub mod shotbox_rules;
pub mod standing_failures;
pub mod startup_guard;
pub mod stream_command;
pub mod time_trigger_rules;
pub mod timecode;
pub mod undo_snapshot;
pub mod xml;

mod qchar;
mod qt;
mod xml_stream;
