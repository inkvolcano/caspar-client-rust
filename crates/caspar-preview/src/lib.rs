//! Live video, preview and audio: the panels and helpers of wave-2 item 20.
//!
//! See the crate's README for the decoder and web view decisions, and
//! DIFFERENCES.md for what deliberately differs from the C++ client.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod audio_levels;
pub mod audio_meter;
pub mod frozen_outputs;
pub mod live;
pub mod loudness_monitor;
pub mod loudness_readout;
pub mod media;
pub mod ndi;
pub mod ndi_source_query;
pub mod presenter_output;
pub mod preview;
pub mod reference_capture;
pub mod services;
pub mod widgets;
