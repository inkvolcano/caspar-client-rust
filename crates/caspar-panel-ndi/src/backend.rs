//! What the panel needs from NDI, as a trait so the panel can be tested
//! without the NDI Runtime. [`ManagerBackend`] is the real one, over
//! [`caspar_ndi::NdiManager::instance`].

use std::sync::mpsc;

use caspar_ndi::{
    NdiManager, NdiReceiver, NdiSourceInfo, ReceiverControls, ReceiverEvent, ReceiverHandle,
    RecvBandwidth,
};

/// How a viewer's receiver is set up when it starts (`startReceiver`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiverSettings {
    /// The source to receive.
    pub source: NdiSourceInfo,
    /// Whether the receiver starts muted.
    pub muted: bool,
    /// The bandwidth to ask the sender for.
    pub bandwidth: RecvBandwidth,
    /// The frame-rate cap; 0 means none.
    pub fps_limit: i32,
}

/// A receiver running on its own thread. Dropping it stops the thread and
/// waits for it (`stopReceiver`).
pub trait RunningReceiver {
    /// The receiver's live controls (mute, bandwidth, frame-rate cap).
    fn controls(&self) -> &ReceiverControls;
    /// The events sent since the last call, without waiting.
    fn poll(&mut self) -> Vec<ReceiverEvent>;
}

impl RunningReceiver for ReceiverHandle {
    fn controls(&self) -> &ReceiverControls {
        ReceiverHandle::controls(self)
    }

    fn poll(&mut self) -> Vec<ReceiverEvent> {
        self.events().try_iter().collect()
    }
}

/// NDI as the panel sees it (`NdiManager::getInstance()`).
pub trait NdiBackend {
    /// `NdiManager::initialize`: load the runtime and start discovery.
    fn initialize(&mut self) -> bool;
    /// `getSources`.
    fn sources(&self) -> Vec<NdiSourceInfo>;
    /// Whether `sourcesChanged` fired since the last call.
    fn sources_changed(&mut self) -> bool;
    /// `startReceiver`: `None` when there is no runtime to receive with (the
    /// C++ returns without a receiver when `api()` is null).
    fn start_receiver(&mut self, settings: &ReceiverSettings) -> Option<Box<dyn RunningReceiver>>;
}

/// The client's NDI: the process-wide manager.
pub struct ManagerBackend {
    manager: &'static NdiManager,
    changes: Option<mpsc::Receiver<()>>,
}

impl ManagerBackend {
    /// A backend over the process-wide [`NdiManager::instance`].
    pub fn new() -> Self {
        Self::with_manager(NdiManager::instance())
    }

    /// A backend over `manager` (tests pass their own).
    pub fn with_manager(manager: &'static NdiManager) -> Self {
        Self {
            manager,
            changes: None,
        }
    }
}

impl Default for ManagerBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl NdiBackend for ManagerBackend {
    fn initialize(&mut self) -> bool {
        let ok = self.manager.initialize();
        if ok && self.changes.is_none() {
            self.changes = Some(self.manager.subscribe());
        }
        ok
    }

    fn sources(&self) -> Vec<NdiSourceInfo> {
        self.manager.sources()
    }

    fn sources_changed(&mut self) -> bool {
        self.changes
            .as_ref()
            .is_some_and(|rx| rx.try_iter().count() > 0)
    }

    fn start_receiver(&mut self, settings: &ReceiverSettings) -> Option<Box<dyn RunningReceiver>> {
        let api = self.manager.api()?;
        let mut receiver = NdiReceiver::new(Some(api));
        receiver.set_source(settings.source.clone());
        receiver.set_bandwidth(settings.bandwidth);
        let controls = receiver.controls();
        controls.set_muted(settings.muted);
        controls.set_fps_limit(settings.fps_limit);
        match receiver.spawn() {
            Ok(handle) => Some(Box::new(handle)),
            Err(e) => {
                log::warn!("NDI: could not start a receiver thread: {e}");
                None
            }
        }
    }
}
