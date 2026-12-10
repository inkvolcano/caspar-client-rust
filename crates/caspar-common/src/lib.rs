//! The client's testable rules, ported from `src/Common` of the C++ client.
//!
//! Each module corresponds to one header there and keeps its name, so a reader
//! can hold the two side by side.

pub mod as_run_log;
pub mod auto_save_naming;
pub mod check_in_target;
pub mod drop_rules;
pub mod find_replace_rules;
pub mod frozen_rules;
pub mod inspector_undo_rules;
pub mod live_run_sheet_rules;
pub mod media_listing;
pub mod readiness_rules;
pub mod run_sheet_rules;
pub mod rundown_timing;
pub mod rundown_versions;
pub mod shotbox_rules;
pub mod standing_failures;
pub mod stream_command;
pub mod time_trigger_rules;
pub mod timecode;
pub mod undo_snapshot;
pub mod xml;

mod qt;
