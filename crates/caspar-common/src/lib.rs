//! The client's testable rules, ported from `src/Common` of the C++ client.
//!
//! Each module corresponds to one header there and keeps its name, so a reader
//! can hold the two side by side.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// The id every window of the client gives the desktop: the Wayland `app_id`
/// (and the X11 `WM_CLASS` class), which the desktop matches with
/// `casparcg-client.desktop` for the window's icon and name in the task bar.
/// Qt sets the same id on Wayland: it falls back to the executable's name,
/// `casparcg-client`, when no desktop file name is set (`Main.cpp` sets
/// none).
pub const DESKTOP_APP_ID: &str = "casparcg-client";

#[cfg(feature = "egui")]
pub mod accessible;
pub mod as_run_log;
#[cfg(feature = "egui")]
pub mod attention;
pub mod audio_level_track;
pub mod auto_save_naming;
pub mod bug_report_rules;
pub mod button_box;
pub mod channel_badge;
pub mod check_in_target;
pub mod child_process;
pub mod client_release;
pub mod clip_window;
#[cfg(feature = "egui")]
pub mod context_key;
pub mod contrast;
#[cfg(feature = "egui")]
pub mod cursor;
#[cfg(feature = "egui")]
pub mod dialog;
pub mod dialog_behaviour;
pub mod drag_look;
pub mod drop_rules;
pub mod find_replace_rules;
#[cfg(feature = "egui")]
pub mod focus;
pub mod frozen_rules;
#[cfg(feature = "egui")]
pub mod geometry_dump;
pub mod git_blob_sha;
pub mod global;
#[cfg(feature = "egui")]
pub mod group_box;
pub mod hotkey_release;
#[cfg(feature = "egui")]
pub mod images;
pub mod inspector_undo_rules;
pub mod item_view;
pub mod join_later;
pub mod layout_preset;
#[cfg(feature = "egui")]
pub mod line_edit;
pub mod live_run_sheet_rules;
pub mod log_lines;
pub mod log_retention;
pub mod loudness_meter;
pub mod markdown;
pub mod media_check;
pub mod media_info_summary;
pub mod media_listing;
#[cfg(feature = "egui")]
pub mod menu;
pub mod meter_ballistics;
pub mod mnemonic;
pub mod ndi_input_rules;
pub mod ograf_library;
pub mod ograf_manifest;
#[cfg(feature = "egui")]
pub mod os_window;
pub mod page_keys;
pub mod panel_fit;
pub mod panel_layout_menu;
pub mod panel_placement;
pub mod panel_registry;
#[cfg(feature = "egui")]
pub mod panel_tabs;
pub mod playout;
pub mod presenter_output_rules;
#[cfg(feature = "egui")]
pub mod qt_chrome;
#[cfg(feature = "egui")]
pub mod qt_grid;
pub mod qt_json;
pub mod qt_table;
#[cfg(feature = "egui")]
pub mod qt_table_ui;
pub mod qt_timing;
pub mod readiness_rules;
pub mod reference_capture_rules;
pub mod reference_image;
pub mod run_sheet_rules;
pub mod rundown_helper;
pub mod rundown_timing;
pub mod rundown_versions;
pub mod scroll_to;
pub mod server_config_file;
pub mod server_config_schema;
pub mod server_config_xml;
pub mod server_releases;
pub mod shotbox_rules;
pub mod standing_failures;
pub mod startup_guard;
pub mod stream_command;
pub mod template_preview_data;
pub mod template_root;
pub mod template_scan;
#[cfg(feature = "egui")]
pub mod text_field;
#[cfg(feature = "egui")]
pub mod text_fit;
#[cfg(feature = "egui")]
pub mod text_menu;
pub mod time_trigger_rules;
pub mod timecode;
#[cfg(feature = "egui")]
pub mod tool_tip;
pub mod tween_names;
pub mod undo_snapshot;
pub mod watch_folder_rules;
#[cfg(feature = "egui")]
pub mod wayland_frame;
pub mod wheel;
pub mod xml;

mod xml_stream;

/// Entry points for `fuzz/`: internal readers the fuzz targets drive
/// directly. Not an API; nothing in the client uses them.
#[doc(hidden)]
pub mod fuzzing {
    /// Every token `QXmlStreamReader` (the `xml_stream` port) hands out for
    /// `text`, one line each (`<name`, `>`, `"text`, `!comment`), or the
    /// error's message and line.
    pub fn xml_stream_tokens(text: &str) -> Result<Vec<String>, (String, usize)> {
        use crate::xml_stream::{Reader, Token};
        let mut reader = Reader::new(text);
        let mut out = Vec::new();
        loop {
            match reader.next_token() {
                Ok(None) => return Ok(out),
                Ok(Some(Token::StartElement { qualified_name, .. })) => {
                    out.push(format!("<{qualified_name}"))
                }
                Ok(Some(Token::EndElement)) => out.push(">".to_string()),
                Ok(Some(Token::Characters { text, .. })) => out.push(format!("\"{text}")),
                Ok(Some(Token::Comment(text))) => out.push(format!("!{text}")),
                Err(error) => return Err((error.message, error.line)),
            }
        }
    }
}
