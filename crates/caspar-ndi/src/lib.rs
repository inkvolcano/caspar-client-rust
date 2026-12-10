//! NDI for the CasparCG client: finding NDI sources on the network and
//! receiving one for a preview viewer or a loudness meter.
//!
//! Port of `src/Ndi` (NdiManager, NdiReceiver) and the NDI SDK declarations in
//! `src/lib/ndi`. As in the C++ client, nothing is linked against NDI: the NDI
//! Runtime is found and loaded when the client asks for it ([`NdiManager::initialize`]),
//! and a machine without it simply has no NDI.
//!
//! - [`sdk`]: the SDK structs and the `NDIlib_v5` function table, checked against
//!   the SDK headers by `oracle/ndi_layout_oracle.cpp`.
//! - [`loader`]: where the runtime is looked for and how it is loaded.
//! - [`NdiManager`]: loads and initialises NDI once and keeps a list of the
//!   sources on the network up to date from a background thread.
//! - [`NdiReceiver`]: one viewer's connection to one source: video frames scaled
//!   to the viewer, audio to the speakers or a loudness meter.

#![deny(missing_docs)]
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]

pub mod audio;
#[allow(unsafe_code)] // NDI SDK calls: see docs/unsafe.md
pub mod loader;
pub mod loudness;
#[allow(unsafe_code)] // NDI SDK calls: see docs/unsafe.md
pub mod manager;
#[allow(unsafe_code)] // NDI SDK calls: see docs/unsafe.md
pub mod receiver;
pub mod scale;
pub mod sdk;

pub use audio::{AudioOutput, AudioOutputFactory};
pub use loader::{LoadError, NdiApi};
pub use loudness::LoudnessMeter;
pub use manager::{NdiManager, NdiSourceInfo};
pub use receiver::{NdiReceiver, ReceiverControls, ReceiverEvent, ReceiverHandle, VideoFrame};
pub use scale::TransformationMode;
pub use sdk::RecvBandwidth;
