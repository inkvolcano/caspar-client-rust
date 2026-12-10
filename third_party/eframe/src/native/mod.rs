mod app_icon;
mod epi_integration;
mod event_loop_context;
pub mod run;

/// Owner windows for viewports (caspar-client-rust patch).
#[cfg(any(feature = "glow", feature = "wgpu_no_default_features"))]
pub mod viewport_owner;

#[cfg(target_os = "macos")]
pub(crate) mod macos;

/// File storage which can be used by native backends.
#[cfg(feature = "persistence")]
pub mod file_storage;

pub(crate) mod winit_integration;

#[cfg(feature = "glow")]
mod glow_integration;

#[cfg(feature = "wgpu_no_default_features")]
mod wgpu_integration;
