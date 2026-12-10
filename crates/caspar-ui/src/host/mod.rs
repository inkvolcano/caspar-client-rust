//! What the main window does for menu commands, by area. Each module takes
//! the commands of one menu area off [`Shell::queued`](crate::shell::Shell)
//! and runs them on the hosted panels and the running client.

pub mod action;
pub mod as_run_export;
pub mod commands;
pub mod drag_drop;
pub mod help;
pub mod inspector;
pub mod library_style;
pub mod live_run_sheet;
pub mod main_menu;
pub mod missing_media;
pub mod ops;
pub mod presets;
pub mod preview;
pub mod repository;
pub mod rescan;
pub mod rundown_file;
pub mod server_config;
pub mod sheets;
pub mod triggers;
pub mod undo;
pub mod workspace_files;

#[cfg(test)]
mod context_menu_tests;
