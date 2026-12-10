//! Server status, activity and monitoring panels, ported from the C++
//! client's `src/Widgets`.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod activity;
pub mod clock;
pub mod duration;
pub mod hover_note;
mod html_entities;
pub mod http_log;
pub mod icons;
pub mod lcd;
pub mod log_viewer;
pub mod osc_time;
pub mod performance;
pub mod server_status;
pub mod status_bar;
pub mod style;
