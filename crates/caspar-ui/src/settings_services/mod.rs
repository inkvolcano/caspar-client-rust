//! The real services behind the Settings dialog, one module per group of
//! `SettingsServices` calls. [`crate::settings_host::CoreServices`] forwards
//! each group here once its crate is wired; the rest still go to the
//! recording stand-in.

pub mod sheets;
