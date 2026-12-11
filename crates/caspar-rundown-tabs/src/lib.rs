//! Every open rundown at once: `src/Widgets/Rundown/RundownWidget` of the C++
//! client without its widgets.
//!
//! `caspar-rundown` is one rundown. The original's `RundownWidget` is what
//! holds all of them: one or two panes of tabs, which pane has the focus,
//! which tab is the active one that keys and menu commands reach, the
//! dropdown menu's state, and the three things that only something holding
//! every tab can do: route a gateway to its exit in another tab, find text in
//! all rundowns, and tell the Inspector which gateways exist.
//!
//! * [`Workspace`] is that holder. Everything the original did to the outside
//!   (events on the `EventManager`, a file to open, a dialog to show) comes
//!   out as an [`Out`] in the order the original did it.
//! * [`tabbar`] is `QTabWidget`'s bookkeeping, because which tab becomes
//!   current after a close or a move, and whether that is announced, decides
//!   which rundown is active.
//! * [`clipboard`] is copy, cut, paste, duplicate, Paste Item Properties and
//!   Paste as Linked Clones through the system clipboard's text, as the
//!   original does it, so rows travel between the two clients.
//! * [`presets`] is Save as Preset and adding a preset to the rundown.
//! * [`gateways`] answers `caspar-rundown`'s cross-tab effects.
//! * [`search`] is "Find in all rundowns".
//! * [`open_from_url`] downloads a repository rundown into its tab.
//!
//! The command type is a parameter, as in `caspar-rundown`; rundown XML comes
//! in and goes out through [`XmlCodec`]. See `DIFFERENCES.md` beside this
//! crate's `Cargo.toml` for what is deliberately not as the original, and
//! for what is left to the file layer and the shell.
#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod clipboard;
pub mod codec;
pub mod command_codec;
mod file_tab;
pub mod gateways;
#[cfg(feature = "open-from-url")]
pub mod open_from_url;
pub mod presets;
pub mod search;
pub mod tab;
pub mod tabbar;
pub mod workspace;

pub use clipboard::SystemClipboard;
pub use codec::{Document, XmlCodec};
pub use command_codec::CommandCodec;
pub use presets::PresetStore;
pub use search::{SearchResult, SelectionCommand};
pub use tab::{Tab, TabId};
pub use workspace::{ArrowKey, MenuState, Orientation, Out, PaneId, Workspace, LOCK_PREFIX};

#[cfg(test)]
pub(crate) mod testkit;
#[cfg(test)]
mod tests;
