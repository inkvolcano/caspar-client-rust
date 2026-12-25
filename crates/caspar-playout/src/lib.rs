//! What rundown items send, pulled out of the item widgets of the C++ client
//! (`src/Widgets/Rundown/Rundown*Widget.cpp`).
//!
//! In the original each item widget decides, when it is played, stopped,
//! loaded and so on, which `CasparDevice` methods to call on its own device
//! and on every shadow device, and which timers to start. Here that decision
//! is a plain function of the item's data, its play state and a [`Context`]
//! describing the devices: it returns the [`Effect`]s in the order the
//! original performs them, AMCP text included, character for character.
//! Nothing here touches a socket or a timer, so all of it is tested without
//! a server.
//!
//! * [`media`] - items that put media on a layer (movie, still, template...),
//!   ported from item 13 of the porting plan.
//! * [`takes`] - what keeps an item's embedded transforms inside the item.
//! * [`control`] - mixer and control items (item 14 of the plan).
//!
//! [`Context`]: media::Context
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]
#![deny(missing_docs)]

pub mod clear_delayed;
pub mod control;
pub mod effect;
pub mod from_commands;
pub mod media;
pub mod playout_type;
pub mod takes;
pub mod target;

pub use effect::{Effect, Scheduler};
pub use playout_type::PlayoutType;
pub use takes::{Take, Takes};
pub use target::{DeviceTarget, Sent, Targets};
