//! The rundown without its widgets.
//!
//! `src/Widgets/Rundown` of the C++ client is where the rundown's rules live,
//! woven into `QTreeWidget` code: which rows may be grouped and how deep, what
//! a paste may land in, what undo restores, which item autoplay starts next
//! and when, where a gateway leads. This crate is those rules on a plain
//! tree, with every call the original made on a device or an event bus turned
//! into an [`Effect`] the caller receives.
//!
//! * [`Rundown`] is one open rundown: [`tree`], selection, lock, [`undo`]
//!   history and playout state.
//! * [`edit`], [`clipboard`], [`gateway`], [`repository`] and
//!   [`playout_engine`] hold its operations; [`preview_event`] is the mixer
//!   rows' answer to the Inspector's `PreviewEvent`.
//! * [`scheduler`], [`autoloop`] and [`item_state`] are the timing pieces an
//!   item runs on: delay and duration, the Auto-Loop countdown, and when a
//!   playing movie or still lets the next item start.
//! * [`transforms`] is Absorb Transforms and Extract Transforms.
//! * [`clone_sync`] keeps linked clones in step across every open rundown.
//! * [`timing`] and [`group_info`] are what the timing bar and a group's row
//!   show.
//!
//! The logic is written against [`RundownCommand`]; the client's rundowns are
//! `Rundown<caspar_commands::Command>` ([`CommandRundown`]), opened from and
//! saved to rundown XML by [`file`](mod@file). `ANALYSIS.md` beside
//! this crate's `Cargo.toml` maps the C++ sources to these modules and lists
//! what is left for the layers above.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod auto_loop_menu;
pub mod autoloop;
pub mod banks;
pub mod basic;
pub mod clipboard;
pub mod clone_sync;
pub mod command_impl;
pub mod edit;
pub mod effect;
pub mod file;
pub mod gateway;
pub mod group_info;
pub mod item;
pub mod item_state;
pub mod mouse;
pub mod playout;
pub mod playout_engine;
pub mod preview_event;
pub mod remote;
pub mod repository;
pub mod rundown;
pub mod scheduler;
pub mod selection;
pub mod timing;
pub mod transforms;
pub mod tree;
pub mod undo;

pub use banks::{RundownId, TriggerBanks};
pub use basic::BasicCommand;
pub use clipboard::{Clipboard, PasteOptions};
pub use clone_sync::{CloneCommand, CloneSync};
pub use edit::Place;
pub use effect::{Effect, ScrollHint};
pub use file::CommandRundown;
pub use item::{GatewayProps, Item, ItemData, ItemKind, RundownCommand, Share, Shared};
pub use playout::{ActionSource, PlayoutType, PlayoutTypeExt};
pub use playout_engine::{AutoPlayQueue, Host};
pub use remote::RundownControl;
pub use repository::{RepositoryChange, RepositoryChangeKind};
pub use rundown::{Rundown, Snapshot};
pub use selection::Held;
pub use transforms::{Transform, TransformCommand};
pub use tree::{ItemId, Tree};

#[cfg(test)]
mod rundown_tests;
#[cfg(test)]
pub(crate) mod testkit;
