//! The client's testable rules, ported from `src/Common` of the C++ client.
//!
//! Each module corresponds to one header there and keeps its name, so a reader
//! can hold the two side by side.

pub mod media_listing;
pub mod stream_command;
pub mod timecode;
pub mod xml;
pub mod audio_level_track;
pub mod clip_window;
pub mod loudness_meter;
pub mod media_check;
pub mod media_info_summary;
pub mod meter_ballistics;
pub mod ndi_input_rules;
pub mod ograf_library;
pub mod ograf_manifest;
pub mod presenter_output_rules;
pub mod reference_capture_rules;
pub mod reference_image;
pub mod template_preview_data;
pub mod template_root;
pub mod template_scan;
pub mod watch_folder_rules;
mod qt_extra;
pub mod qt_json;
