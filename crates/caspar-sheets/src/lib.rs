//! The Google Sheets data subsystem of the client, ported from `src/Widgets` of
//! the C++ client: SheetsProjectRegistry, SheetDataResolver, SheetCacheServer,
//! RelayClient, RunSheet, LiveRunSheet, and the Sheets panel with its actions
//! dialog.
//!
//! Everything below the panel is UI-free and testable without a window. What it
//! writes to a wire or a disk is checked against the compiled original by
//! `oracle/sheets` (golden files in `tests/golden`).
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod actions_dialog;
pub mod cache_server;
pub mod connection;
pub mod live_run_sheet;
pub mod net_error;
pub mod panel;
pub mod panel_ui;
pub mod pdf;
mod pdf_font;
mod pdf_metrics;
pub mod project;
pub mod qjson;
pub mod relay;
pub mod resolver;
pub mod rows;
pub mod run_sheet;
pub mod settings;
pub mod template_packs;

pub use settings::{Device, MemorySettings, Settings};
pub use template_packs::{InstallerPacks, TemplatePacks};
