//! The NDI panel: a grid of up to nine NDI viewers, each showing one source
//! found on the network. Port of `src/Widgets/NdiPanelWidget` and
//! `src/Widgets/NdiViewerWidget` over [`caspar_ndi`].
//!
//! - [`config`]: the `Ndi*` configuration rows and the grid rules.
//! - [`backend`]: what the panel needs from NDI, and [`ManagerBackend`], the
//!   real one over [`caspar_ndi::NdiManager::instance`].
//! - [`viewer`]: one tile (`NdiViewerWidget`) without drawing.
//! - [`panel`]: the panel (`NdiPanelWidget`) without drawing: starting NDI,
//!   the runtime-missing and safe-start notices, the menus' actions.
//! - [`ui`]: drawing it with egui ([`NdiPanelView`]).
//!
//! As in the C++ client, NDI is loaded the first time the panel is drawn, not
//! when the window is built, so a layout without the panel never loads the
//! runtime or starts discovery.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod backend;
pub mod config;
pub mod panel;
pub mod ui;
pub mod viewer;

pub use backend::{ManagerBackend, NdiBackend, ReceiverSettings, RunningReceiver};
pub use config::ConfigStore;
pub use panel::{NdiPanel, Notice, PanelRequests, PANEL_ID, RUNTIME_URL};
pub use ui::NdiPanelView;
pub use viewer::NdiViewer;
