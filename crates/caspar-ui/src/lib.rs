//! The client's window, ported from `src/Shell`, `src/Widgets/MainWindow`, the
//! stylesheets and `AppearanceSettings`, on egui, with the panels laid out as
//! the C++ lays them out ([`dock`]).
//!
//! Everything that decides something (layout, header colours, themes, menus,
//! the panic double-Esc) is a plain module with tests; [`app`] only draws
//! what they decide. The panels show the running client's own data
//! ([`hosted`]), from the database and the servers.
// `deny`, not `forbid`: the Windows high-contrast query (theme::high_contrast,
// two user32 calls) and the Windows region-format query (number_locale, two
// kernel32 calls) are the modules allowed unsafe code. See docs/unsafe.md.
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]
#![deny(missing_docs)]

pub mod a11y;
pub mod app;
pub mod appearance;
pub mod attention;
pub mod color;
pub mod config;
pub mod dock;
pub mod emoji_font;
pub mod file_dialog;
pub mod focus_return;
pub mod frame_stats;
#[cfg(test)]
mod gateway_parity;
pub mod geometry_dump;
pub mod gpi;
pub mod host;
pub mod hosted;
pub mod key_order;
pub mod layout;
pub mod menu;
pub mod menu_keys;
pub mod native_cursor;
pub mod native_dialogs;
pub mod native_menu;
pub mod ndi;
pub mod number_locale;
pub mod onair_host;
pub mod open_url;
pub mod os_clipboard;
pub mod os_dnd;
pub mod panel_guard;
pub mod panel_menu;
pub mod panels;
pub mod panic;
pub mod perf;
pub mod picker;
pub mod pointer;
pub mod qt_file_dialog;
pub mod qt_timing;
pub mod remote;
pub mod repaint;
#[cfg(test)]
mod row_text_oracle;
pub mod rundown_host;
pub mod rundown_vm;
pub mod server_status_feed;
pub mod services;
pub mod settings_host;
pub mod settings_services;
pub mod shell;
pub mod shortcuts;
pub mod shutdown;
pub mod smoke;
pub mod splash;
pub mod startup;
pub mod tab_item;
pub mod theme;
pub mod visual_areas;
pub mod window;
pub mod window_chrome;

pub use app::{run, CasparApp, KeyRecording, Options, Starting};
/// The Qt-style controls and the panel menu in the tab bar, styled by
/// [`theme::apply`].
pub use caspar_widgets as widgets;

/// Installs the image loaders the shell uses (PNG icons in the panels), for
/// tools that draw panels outside the window, such as `tests/visual`.
pub fn install_image_loaders(ctx: &eframe::egui::Context) {
    egui_extras::install_image_loaders(ctx);
}
