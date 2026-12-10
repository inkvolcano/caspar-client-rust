//! `NdiManager`: loads the NDI Runtime, initialises NDI, and keeps the list of
//! NDI sources on the network current from a background thread.

use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;

use crate::loader::{self, LoadError, NdiApi};
use crate::sdk::FindCreate;

/// A source the manager has seen. Only the name is kept: the SDK's own source
/// structs point into memory the next discovery pass frees. The name is the
/// display name, for example `MACHINE (Channel 1)`, and is all a receiver needs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct NdiSourceInfo {
    /// The source's display name, `MACHINE (Channel 1)`.
    pub name: String,
}

impl NdiSourceInfo {
    /// A source by its display name.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

struct Discovery {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

#[derive(Default)]
struct State {
    api: Option<Arc<NdiApi>>,
    available: bool,
    discovery: Option<Discovery>,
}

#[derive(Default)]
struct Shared {
    sources: Mutex<Vec<NdiSourceInfo>>,
    listeners: Mutex<Vec<Sender<()>>>,
}

impl Shared {
    /// `onSourcesDiscovered`: store the list, then emit `sourcesChanged`.
    fn sources_discovered(&self, sources: Vec<NdiSourceInfo>) {
        *self.sources.lock().unwrap() = sources;
        self.listeners
            .lock()
            .unwrap()
            .retain(|listener| listener.send(()).is_ok());
    }
}

/// Loads NDI once and runs source discovery. The client uses one, through
/// [`NdiManager::instance`]; separate managers are for tests.
#[derive(Default)]
pub struct NdiManager {
    state: Mutex<State>,
    shared: Arc<Shared>,
}

impl NdiManager {
    /// A manager of its own, with NDI not loaded yet. The client uses
    /// [`NdiManager::instance`]; this is for tests.
    pub fn new() -> Self {
        Self::default()
    }

    /// The client's manager (`NdiManager::getInstance`).
    pub fn instance() -> &'static NdiManager {
        static INSTANCE: OnceLock<NdiManager> = OnceLock::new();
        INSTANCE.get_or_init(NdiManager::new)
    }

    /// Load the runtime and initialise NDI. Returns true on success, false if
    /// the runtime is not installed or will not start; why is logged. Safe to
    /// call again: once NDI is up it returns true straight away.
    pub fn initialize(&self) -> bool {
        self.try_initialize().is_ok()
    }

    /// [`initialize`](Self::initialize), saying why it failed.
    pub fn try_initialize(&self) -> Result<(), LoadError> {
        if self.is_available() {
            return Ok(());
        }
        let api = load_library().inspect_err(|e| log::warn!("NDI: {e}"))?;
        self.initialize_with(Arc::new(api))
    }

    /// Initialise NDI with a runtime already loaded, then start discovery.
    pub fn initialize_with(&self, api: Arc<NdiApi>) -> Result<(), LoadError> {
        let mut state = self.state.lock().unwrap();
        if state.available {
            return Ok(());
        }

        let initialize = api.table().initialize.expect("checked when loaded");
        // SAFETY: a function of the SDK's table with this signature.
        if !unsafe { initialize() } {
            log::warn!("NDI: NDIlib_initialize() failed");
            state.api = None;
            return Err(LoadError::InitializeFailed);
        }

        log::debug!("NDI: Initialized, runtime version: {}", api.version());

        state.api = Some(api.clone());
        state.available = true;
        self.start_discovery(&mut state, api);
        Ok(())
    }

    /// Stop discovery and shut NDI down. The library itself is unloaded once
    /// the last receiver using it has stopped.
    pub fn uninitialize(&self) {
        let mut state = self.state.lock().unwrap();
        Self::stop_discovery(&mut state);

        if state.available {
            if let Some(api) = &state.api {
                let destroy = api.table().destroy.expect("checked when loaded");
                // SAFETY: a function of the SDK's table with this signature.
                unsafe { destroy() };
            }
            state.available = false;
        }

        state.api = None;
    }

    /// Whether NDI was loaded and initialised.
    pub fn is_available(&self) -> bool {
        self.state.lock().unwrap().available
    }

    /// The sources found so far.
    pub fn sources(&self) -> Vec<NdiSourceInfo> {
        self.shared.sources.lock().unwrap().clone()
    }

    /// The runtime, for receivers; `None` until [`initialize`](Self::initialize)
    /// has succeeded.
    pub fn api(&self) -> Option<Arc<NdiApi>> {
        let state = self.state.lock().unwrap();
        if state.available {
            state.api.clone()
        } else {
            None
        }
    }

    /// `sourcesChanged`: a message arrives each time discovery reports a new
    /// list. Read the list with [`sources`](Self::sources).
    pub fn subscribe(&self) -> Receiver<()> {
        let (tx, rx) = mpsc::channel();
        self.shared.listeners.lock().unwrap().push(tx);
        rx
    }

    fn start_discovery(&self, state: &mut State, api: Arc<NdiApi>) {
        if state.discovery.is_some() {
            return;
        }

        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let shared = self.shared.clone();
        let thread = std::thread::Builder::new()
            .name("NdiDiscovery".to_string())
            .spawn(move || discover(&api, &worker_stop, &shared))
            .expect("spawn the NDI discovery thread");

        state.discovery = Some(Discovery { stop, thread });
    }

    fn stop_discovery(state: &mut State) {
        if let Some(discovery) = state.discovery.take() {
            discovery.stop.store(true, Ordering::SeqCst);
            // The worker checks the flag at least once a second (the C++ client
            // waits up to 3 s for it).
            let _ = discovery.thread.join();
        }
    }
}

impl Drop for NdiManager {
    fn drop(&mut self) {
        self.uninitialize();
    }
}

fn load_library() -> Result<NdiApi, LoadError> {
    let path = loader::default_library_path()?;
    NdiApi::load(&path)
}

/// The discovery worker's loop (`DiscoveryWorker::run`).
fn discover(api: &NdiApi, stop: &AtomicBool, shared: &Shared) {
    let t = api.table();
    let (create, wait, current, destroy) = (
        t.find_create_v2.expect("checked when loaded"),
        t.find_wait_for_sources.expect("checked when loaded"),
        t.find_get_current_sources.expect("checked when loaded"),
        t.find_destroy.expect("checked when loaded"),
    );

    let settings = FindCreate::default();
    // SAFETY: SDK functions with these signatures; the finder is used on this
    // thread only and destroyed before it returns.
    let finder = unsafe { create(&settings) };
    if finder.is_null() {
        log::warn!("NDI: Failed to create source finder");
        return;
    }

    while !stop.load(Ordering::SeqCst) {
        // Block up to 1 second waiting for source changes.
        if unsafe { wait(finder, 1000) } {
            let mut count: u32 = 0;
            let sources = unsafe { current(finder, &mut count) };
            if sources.is_null() {
                count = 0;
            }
            let mut list = Vec::with_capacity(count as usize);
            for i in 0..count as usize {
                let source = unsafe { &*sources.add(i) };
                let name = if source.p_ndi_name.is_null() {
                    String::new()
                } else {
                    unsafe { CStr::from_ptr(source.p_ndi_name) }
                        .to_string_lossy()
                        .into_owned()
                };
                list.push(NdiSourceInfo::new(name));
            }
            shared.sources_discovered(list);
        }
    }

    unsafe { destroy(finder) };
}
