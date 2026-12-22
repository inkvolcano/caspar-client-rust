//! Rundown items on air: the layer between the rundown's decisions and the
//! servers.
//!
//! In the C++ client this is not a layer at all. Each item widget
//! (`src/Widgets/Rundown/Rundown*Widget.cpp`) calls its `CasparDevice` and
//! every shadow device directly, owns an `ItemScheduler` for its Delay and
//! Duration and an `AutoLoopController` for its Auto-Loop, and fires an
//! event when the next item may start. The port took that apart:
//! `caspar-rundown` decides which rows an action reaches (data),
//! `caspar-playout` computes what each item type sends and which timers it
//! asks for (data), `caspar-core` holds the server connections. This crate
//! puts them back together.
//!
//! * [`timers`] - all the timers as one queue that fires in Qt's order.
//! * [`item`] - any item type behind the calls every widget has.
//! * [`engine`] - items, timers and auto-loops, with no clock and no socket.
//! * [`player`] - an [`Engine`] and a `caspar_rundown::Rundown` joined, so
//!   autoplay chains and group loops run.
//! * [`gateway`] - one [`Playout`] per tab of a window, with gateways
//!   followed from tab to tab.
//! * [`osc`] - what a movie hears from its server, which is how a movie
//!   with AutoPlay starts the next item.
//! * [`from_commands`] - the client's real rows (`caspar_commands::Command`)
//!   as items this layer can play.
//! * [`core`] - the servers, shadows and settings read from `caspar-core`
//!   and the database.
//! * [`onair`] - a [`Player`] on tokio's clock, writing to the real servers.
//!
//! See `DIFFERENCES.md` beside this crate's `Cargo.toml`.
#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod core;
pub mod engine;
pub mod env;
pub mod from_commands;
pub mod gateway;
pub mod group;
pub mod item;
pub mod onair;
pub mod osc;
pub mod player;
pub mod takes;
pub mod timers;

pub use crate::core::{CoreEnv, CoreHost};
pub use engine::{AfterAutoPlay, Engine, Output};
pub use env::{Env, Settings};
pub use gateway::{TabsPlayout, WindowEvent};
pub use group::GroupItem;
pub use item::PlayItem;
pub use onair::{OnAir, OnAirEvents};
pub use osc::{MovieOscMessage, MovieOscUpdate, RecorderOscMessage, RecorderOscUpdate};
pub use player::{Event, Player, Playout, PlayoutSource};
pub use takes::{ReportLink, SharedTakes};
