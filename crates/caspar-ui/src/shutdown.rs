//! Quitting: what the client does after the window agreed to close
//! (`MainWindow::closeEvent` accepted the close, so every unsaved rundown
//! has been offered for saving) and before `main` returns.
//!
//! The original, in order:
//!
//! 1. `closeEvent` fires `CloseApplicationEvent`: the Live panel stops its
//!    stream (it tells the server to remove the stream consumer) and lets
//!    libVLC go.
//! 2. `application.exec()` returns; the startup markers are removed
//!    ("closed normally").
//! 3. `EventManager`, `DatabaseManager` and `GpiManager` are uninitialized,
//!    then `RelayClient::stop`, `SheetCacheServer::stop`,
//!    `OscWebSocketManager`, `OscDeviceManager`, `DeviceManager` and
//!    `LibraryManager`.
//! 4. `main` returns and the window is destroyed with every `QProcess` it
//!    owns: a program still running is killed and waited for, with Qt's
//!    "Destroyed while process" warning.
//!
//! Nothing is stopped or cleared on the servers: what is on air stays on
//! air. The auto-save copies are not touched here; the quit check
//! (`checkForSaveBeforeQuit`) already removed them when the operator agreed
//! to quit, and a quit that never got that far (a cancelled prompt, a
//! killed process) leaves them for the next start to offer back.
//!
//! [`run`] carries the stages out in that order through [`Stages`], times
//! each one and logs the total. The window implements [`Stages`] over its
//! own parts ([`crate::app`]); tests use their own.

use std::time::{Duration, Instant};

/// One step of the quit, in the order of [`ORDER`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    /// `CloseApplicationEvent`: the Live stream stopped, preview decoders let
    /// go.
    CloseApplication,
    /// The startup markers removed: this session closed normally.
    Markers,
    /// `EventManager::uninitialize`.
    Events,
    /// `DatabaseManager::uninitialize`.
    Database,
    /// `GpiManager::uninitialize`: the serial port closed.
    Gpi,
    /// `RelayClient::stop`: no more polling.
    Relay,
    /// `SheetCacheServer::stop`: the port is no longer listened on.
    SheetCache,
    /// `OscWebSocketManager::uninitialize`.
    OscWebSocket,
    /// `OscDeviceManager::uninitialize`.
    OscDevices,
    /// `DeviceManager::uninitialize`: every server connection closed.
    Devices,
    /// `LibraryManager::uninitialize`, and the runtime the managers ran on.
    Library,
    /// The window's `QProcess` children: what still runs is killed.
    Children,
}

/// `closeEvent`, then `main` after `application.exec()`.
pub const ORDER: [Stage; 12] = [
    Stage::CloseApplication,
    Stage::Markers,
    Stage::Events,
    Stage::Database,
    Stage::Gpi,
    Stage::Relay,
    Stage::SheetCache,
    Stage::OscWebSocket,
    Stage::OscDevices,
    Stage::Devices,
    Stage::Library,
    Stage::Children,
];

/// How long a killed child is waited for at the end (`~QProcess` waits with
/// `waitForFinished()`'s default).
pub const CHILD_WAIT: Duration = caspar_common::child_process::WAIT_AFTER_KILL;

/// What the client does for each [`Stage`].
pub trait Stages {
    /// Carry out one stage. Called once per stage, in [`ORDER`].
    fn run(&mut self, stage: Stage);
}

/// What [`run`] did.
#[derive(Debug, Default, Clone)]
pub struct Report {
    /// Each stage and how long it took.
    pub stages: Vec<(Stage, Duration)>,
    /// From the first stage to the last.
    pub total: Duration,
}

/// Quit: every stage in [`ORDER`]. A panic in one stage is logged and the
/// rest still run, so a fault in, say, the Live panel cannot leave the
/// servers connected or a child running.
pub fn run(stages: &mut dyn Stages) -> Report {
    let start = Instant::now();
    let mut report = Report::default();
    for stage in ORDER {
        let begun = Instant::now();
        let context = format!("shutting down ({stage:?})");
        let _ = caspar_log::crash::catch(&context, || stages.run(stage));
        report.stages.push((stage, begun.elapsed()));
    }
    report.total = start.elapsed();
    log::debug!("Closing the client took {} ms", report.total.as_millis());
    report
}

/// [`Stage::Children`] for the window: every tracked program still running
/// is killed and waited for.
pub fn kill_children() {
    let report = caspar_common::child_process::kill_all(CHILD_WAIT);
    for program in report.left {
        log::warn!("{program} did not end when the client closed");
    }
}

/// The client's parts, quit in [`ORDER`]: what the window holds
/// ([`crate::app::CasparApp::shut_down`]), or what a test put together.
pub struct ClientParts<'a> {
    /// Preview, Live and Audio Levels.
    pub media: Option<&'a mut crate::host::preview::MediaPanels>,
    /// The Sheets panel, its cache server and the relay client.
    pub sheets: Option<&'a crate::host::sheets::HostedSheets>,
    /// The database, the servers, the library, OSC and GPI.
    pub services: Option<&'a mut crate::services::Services>,
    /// The startup markers.
    pub markers: Option<crate::startup::StartupGuard>,
}

impl Stages for ClientParts<'_> {
    fn run(&mut self, stage: Stage) {
        match stage {
            Stage::CloseApplication => {
                if let Some(media) = self.media.as_deref_mut() {
                    media.close_application();
                }
            }
            Stage::Markers => {
                if let Some(markers) = self.markers.take() {
                    markers.closed();
                }
            }
            Stage::Relay => {
                if let Some(sheets) = self.sheets {
                    sheets.stop_relay();
                }
            }
            Stage::SheetCache => {
                if let Some(sheets) = self.sheets {
                    sheets.stop_cache_server();
                }
                // The sheet resolver's timers go with the cache.
                if let Some(services) = self.services.as_deref_mut() {
                    services.shutdown_stage(stage);
                }
            }
            Stage::Children => kill_children(),
            _ => {
                if let Some(services) = self.services.as_deref_mut() {
                    services.shutdown_stage(stage);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Record(Vec<Stage>);

    impl Stages for Record {
        fn run(&mut self, stage: Stage) {
            self.0.push(stage);
            if stage == Stage::Gpi {
                panic!("the serial port went away");
            }
        }
    }

    // difference: ui/time-took-logged
    #[test]
    fn every_stage_runs_once_in_main_cpp_order_even_after_a_panic() {
        let mut record = Record(Vec::new());
        let report = run(&mut record);
        assert_eq!(record.0, ORDER);
        assert_eq!(report.stages.len(), ORDER.len());
        // The total logged as "Closing the client took N ms" spans them all.
        let sum: Duration = report.stages.iter().map(|(_, took)| *took).sum();
        assert!(report.total >= sum);
    }
}
