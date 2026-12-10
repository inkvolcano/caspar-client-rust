//! What the main window does for menu commands, by area. Each module takes
//! the commands of one menu area off [`Shell::queued`](crate::shell::Shell)
//! and runs them on the hosted panels and the running client.

pub mod action;
pub mod commands;
pub mod help;
pub mod workspace_files;
pub mod ops;
pub mod preview;
pub mod repository;
pub mod rundown_file;
pub mod sheets;
