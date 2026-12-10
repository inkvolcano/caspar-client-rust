//! The real services behind the Settings dialog, one module per group of
//! `SettingsServices` calls. [`crate::settings_host::CoreServices`] forwards
//! each group here; what is left in `CoreServices` itself is the event bus,
//! the GPI box and Test Connection.

pub mod appearance;
pub mod misc;
pub mod relay;
pub mod sheets;
pub mod templates;
pub mod updates;
