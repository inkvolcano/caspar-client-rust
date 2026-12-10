//! The real services behind the Settings dialog, one module per group of
//! `SettingsServices` calls. [`crate::settings_host::CoreServices`] forwards
//! each group here once its crate is wired in; the calls not moved yet still
//! go to `caspar_panel_settings::mock::RecordingServices`.

pub mod appearance;
pub mod relay;
pub mod sheets;
pub mod templates;
pub mod updates;
