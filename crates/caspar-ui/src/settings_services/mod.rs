//! The real services behind the Settings dialog, one module per group of
//! `SettingsServices` calls. [`crate::settings_host::CoreServices`] forwards
//! each group here.

pub mod appearance;
pub mod misc;
pub mod relay;
pub mod sheets;
pub mod templates;
pub mod updates;
