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
        let api = load_library().inspect_err(log_load_error)?;
        self.initialize_with(Arc::new(api))
    }

    /// Initialise NDI with a runtime already loaded, then start discovery.
    pub fn initialize_with(&self, api: Arc<NdiApi>) -> Result<(), LoadError> {
        let mut state = self.state.lock().unwrap();
        if state.available {
            return Ok(());
        }

        let initialize = api.table().initialize.expect("checked when loaded");
        // SAFETY: `initialize` is `bool (void)` in the table and has no
        // preconditions; `available` makes this the only call until
        // `uninitialize`.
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
                // SAFETY: `destroy` is `void (void)`, called once for the one
                // successful `initialize` (`available` guards both). The
                // discovery thread was joined above, so no finder is alive.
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

/// `NdiManager::loadLibrary`'s warnings, worded as the original's.
pub fn log_load_error(error: &LoadError) {
    match error {
        LoadError::Load { path, message } => {
            log::warn!(
                "NDI: Failed to load {} (error {})",
                path.display(),
                os_error_code(message)
            );
        }
        LoadError::MissingEntryPoint => log::warn!("NDI: Failed to resolve NDIlib_v5_load"),
        LoadError::NullTable => log::warn!("NDI: NDIlib_v5_load() returned NULL"),
        // difference: ndi/loads-on-every-platform
        // "NDI: Only supported on Windows" is never written: the runtime is
        // loaded on macOS and Linux too, and fails as above when it is not
        // there.
        other => log::warn!("NDI: {other}"),
    }
}

/// `GetLastError()` as the original logged it: the number at the end of the
/// loader's message ("... (os error 126)"), or the whole message where the
/// system gives none (dlopen's text on macOS and Linux).
pub fn os_error_code(message: &str) -> String {
    message
        .trim_end()
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once("(os error "))
        .map(|(_, code)| code.to_string())
        .filter(|code| !code.is_empty() && code.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or_else(|| message.to_string())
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
    // SAFETY: `find_create_v2` takes a pointer to a `FindCreate` that only
    // has to outlive the call. The finder it returns is used on this thread
    // only and destroyed once, at the end.
    let finder = unsafe { create(&settings) };
    if finder.is_null() {
        log::warn!("NDI: Failed to create source finder");
        return;
    }

    while !stop.load(Ordering::SeqCst) {
        // Block up to 1 second waiting for source changes.
        // SAFETY: `finder` is live (non-null and not yet destroyed).
        if unsafe { wait(finder, 1000) } {
            let mut count: u32 = 0;
            // SAFETY: `finder` is live; `count` is ours to write.
            let sources = unsafe { current(finder, &mut count) };
            if sources.is_null() {
                count = 0;
            }
            let mut list = Vec::with_capacity(count as usize);
            for i in 0..count as usize {
                // SAFETY: the SDK returns `count` sources at `sources`
                // (non-null here), valid until the next call on `finder`,
                // which is after this loop.
                let source = unsafe { &*sources.add(i) };
                let name = if source.p_ndi_name.is_null() {
                    String::new()
                } else {
                    // SAFETY: non-null, and a NUL-terminated string owned
                    // by the finder for as long as `source` is.
                    unsafe { CStr::from_ptr(source.p_ndi_name) }
                        .to_string_lossy()
                        .into_owned()
                };
                list.push(NdiSourceInfo::new(name));
            }
            shared.sources_discovered(list);
        }
    }

    // SAFETY: `finder` is live and nothing borrowed from it is left.
    unsafe { destroy(finder) };
}

#[cfg(test)]
mod tests {
    use super::os_error_code;

    // difference: ndi/failed-to-load-error-text
    #[test]
    fn the_error_number_is_the_one_windows_gave() {
        assert_eq!(
            os_error_code(
                "LoadLibraryExW failed: The specified module could not be found. (os error 126)"
            ),
            "126"
        );
        let dlopen = "libndi.so.6: cannot open shared object file: No such file or directory";
        assert_eq!(os_error_code(dlopen), dlopen);
    }
}
