//! In-memory services for the tests and the example. Nothing here ships in
//! the client.

use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};

#[derive(Default)]
/// [`Settings`] in memory.
pub struct MockSettings {
    values: Mutex<HashMap<String, String>>,
}

impl MockSettings {
    /// Settings holding `values`.
    pub fn with(values: &[(&str, &str)]) -> Self {
        let settings = Self::default();
        for (name, value) in values {
            settings.set(name, value);
        }
        settings
    }
}

impl Settings for MockSettings {
    fn get(&self, name: &str) -> String {
        self.values
            .lock()
            .unwrap()
            .get(name)
            .cloned()
            .unwrap_or_default()
    }

    fn set(&self, name: &str, value: &str) {
        self.values
            .lock()
            .unwrap()
            .insert(name.to_string(), value.to_string());
    }
}

#[derive(Default)]
/// [`Library`] in memory.
pub struct MockLibrary {
    /// Thumbnail data by (name, server).
    pub thumbnails: Mutex<HashMap<(String, String), String>>,
    /// Format sizes by name.
    pub formats: Mutex<HashMap<String, (i32, i32)>>,
}

impl Library for MockLibrary {
    fn thumbnail_data(&self, name: &str, device_name: &str) -> String {
        self.thumbnails
            .lock()
            .unwrap()
            .get(&(name.to_string(), device_name.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    fn format_size(&self, format_name: &str) -> Option<(i32, i32)> {
        self.formats.lock().unwrap().get(format_name).copied()
    }
}

#[derive(Debug, Clone, Default)]
/// One mock server.
pub struct MockDevice {
    /// Its model.
    pub model: DeviceModel,
    /// Whether it is connected.
    pub connected: bool,
    /// The address OSC from it comes from.
    pub ip_address: String,
    /// This machine's end of the connection.
    pub local_address: String,
}

/// Servers that record what they are sent.
#[derive(Default)]
pub struct MockDevices {
    /// The servers.
    pub devices: Mutex<Vec<MockDevice>>,
    /// Commands sent, as (server, command).
    pub sent: Mutex<Vec<(String, String)>>,
    /// Bumped when a server is added or removed.
    pub generation: AtomicU64,
}

impl MockDevices {
    /// Adds a server called `name` with `channels` channels.
    pub fn add(&self, name: &str, channels: i32, connected: bool) {
        self.devices.lock().unwrap().push(MockDevice {
            model: DeviceModel {
                name: name.to_string(),
                channels,
                ..DeviceModel::default()
            },
            connected,
            ip_address: "127.0.0.1".to_string(),
            local_address: "192.168.1.20".to_string(),
        });
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    /// Changes the server called `name`.
    pub fn update(&self, name: &str, change: impl FnOnce(&mut MockDevice)) {
        if let Some(device) = self
            .devices
            .lock()
            .unwrap()
            .iter_mut()
            .find(|d| d.model.name == name)
        {
            change(device);
        }
    }

    /// The commands sent so far, and forget them.
    pub fn take_sent(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *self.sent.lock().unwrap())
    }

    fn with<T>(&self, name: &str, read: impl FnOnce(&MockDevice) -> T) -> Option<T> {
        self.devices
            .lock()
            .unwrap()
            .iter()
            .find(|d| d.model.name == name)
            .map(read)
    }
}

impl Devices for MockDevices {
    fn models(&self) -> Vec<DeviceModel> {
        self.devices
            .lock()
            .unwrap()
            .iter()
            .map(|d| d.model.clone())
            .collect()
    }

    fn has_device(&self, name: &str) -> bool {
        self.with(name, |_| ()).is_some()
    }

    fn is_connected(&self, name: &str) -> bool {
        self.with(name, |d| d.connected).unwrap_or(false)
    }

    fn resolve_ip_address(&self, name: &str) -> String {
        self.with(name, |d| d.ip_address.clone())
            .unwrap_or_default()
    }

    fn local_address(&self, name: &str) -> String {
        self.with(name, |d| {
            if d.connected {
                d.local_address.clone()
            } else {
                String::new()
            }
        })
        .unwrap_or_default()
    }

    fn send_command(&self, name: &str, command: &str) {
        self.sent
            .lock()
            .unwrap()
            .push((name.to_string(), command.to_string()));
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }
}

type OscSender = mpsc::Sender<Vec<OscValue>>;

/// Delivers what `send` is given to every subscription with that exact filter.
#[derive(Default)]
pub struct MockOsc {
    subscriptions: Mutex<Vec<(String, OscSender)>>,
}

impl MockOsc {
    /// Delivers `arguments` to the subscriptions of `filter`.
    pub fn send(&self, filter: &str, arguments: Vec<OscValue>) {
        let mut subscriptions = self.subscriptions.lock().unwrap();
        subscriptions.retain(|(f, sender)| f != filter || sender.send(arguments.clone()).is_ok());
    }

    /// The filters subscribed to.
    pub fn filters(&self) -> Vec<String> {
        self.subscriptions
            .lock()
            .unwrap()
            .iter()
            .map(|(f, _)| f.clone())
            .collect()
    }
}

struct MockOscSubscription(mpsc::Receiver<Vec<OscValue>>);

impl OscSubscription for MockOscSubscription {
    fn poll(&mut self) -> Vec<Vec<OscValue>> {
        self.0.try_iter().collect()
    }
}

impl OscHub for MockOsc {
    fn subscribe(&self, filter: &str) -> Box<dyn OscSubscription> {
        let (sender, receiver) = mpsc::channel();
        self.subscriptions
            .lock()
            .unwrap()
            .push((filter.to_string(), sender));
        Box::new(MockOscSubscription(receiver))
    }
}

/// What a mock receiver was last told, for tests to read.
#[derive(Debug, Default)]
pub struct MockReceiverState {
    /// The options it was opened with.
    pub options: Mutex<NdiReceiverOptions>,
    /// Whether it is muted.
    pub muted: AtomicBool,
    /// Its frame-rate cap.
    pub fps_limit: AtomicI32,
    /// Whether it was stopped.
    pub stopped: AtomicBool,
    /// Frames marked shown.
    pub frames_shown: AtomicU64,
    /// Loudness resets.
    pub loudness_resets: AtomicU64,
    /// The target size.
    pub target: Mutex<(i32, i32)>,
}

/// A test's handle on a mock receiver.
pub struct MockReceiverHandle {
    /// What the receiver was told.
    pub state: Arc<MockReceiverState>,
    /// Sends events to it.
    pub events: mpsc::Sender<NdiEvent>,
}

struct MockReceiver {
    state: Arc<MockReceiverState>,
    events: mpsc::Receiver<NdiEvent>,
}

impl NdiReceiver for MockReceiver {
    fn poll(&mut self) -> Vec<NdiEvent> {
        self.events.try_iter().collect()
    }
    fn set_muted(&self, muted: bool) {
        self.state.muted.store(muted, Ordering::Relaxed);
    }
    fn set_fps_limit(&self, fps: i32) {
        self.state.fps_limit.store(fps, Ordering::Relaxed);
    }
    fn set_target_size(&self, width: i32, height: i32) {
        *self.state.target.lock().unwrap() = (width, height);
    }
    fn set_scaling(&self, _scaling: Scaling) {}
    fn frame_shown(&self) {
        self.state.frames_shown.fetch_add(1, Ordering::Relaxed);
    }
    fn reset_loudness(&self) {
        self.state.loudness_resets.fetch_add(1, Ordering::Relaxed);
    }
    fn request_stop(&self) {
        self.state.stopped.store(true, Ordering::Relaxed);
    }
}

impl Drop for MockReceiver {
    fn drop(&mut self) {
        self.state.stopped.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
/// [`NdiRuntime`] in memory.
pub struct MockNdi {
    /// Whether the runtime is installed.
    pub installed: AtomicBool,
    /// Whether it was initialized.
    pub initialized: AtomicBool,
    /// The sources discovered.
    pub sources: Mutex<Vec<String>>,
    /// Bumped when the sources change.
    pub generation: AtomicU64,
    /// Every receiver opened, oldest first.
    pub receivers: Mutex<Vec<MockReceiverHandle>>,
}

impl MockNdi {
    /// An installed runtime with no sources.
    pub fn installed() -> Self {
        let ndi = Self::default();
        ndi.installed.store(true, Ordering::Relaxed);
        ndi
    }

    /// Replaces the sources discovered.
    pub fn set_sources(&self, sources: &[&str]) {
        *self.sources.lock().unwrap() = sources.iter().map(|s| s.to_string()).collect();
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    /// Send an event to the newest receiver of this source.
    pub fn send(&self, source: &str, event: NdiEvent) {
        let receivers = self.receivers.lock().unwrap();
        if let Some(handle) = receivers
            .iter()
            .rev()
            .find(|h| h.state.options.lock().unwrap().source == source)
        {
            let _ = handle.events.send(event);
        }
    }

    /// The options of every receiver opened.
    pub fn opened(&self) -> Vec<NdiReceiverOptions> {
        self.receivers
            .lock()
            .unwrap()
            .iter()
            .map(|h| h.state.options.lock().unwrap().clone())
            .collect()
    }
}

impl NdiRuntime for MockNdi {
    fn initialize(&self) -> bool {
        let installed = self.installed.load(Ordering::Relaxed);
        self.initialized.store(installed, Ordering::Relaxed);
        installed
    }

    fn is_available(&self) -> bool {
        self.initialized.load(Ordering::Relaxed)
    }

    fn sources(&self) -> Vec<String> {
        self.sources.lock().unwrap().clone()
    }

    fn sources_generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    fn open(&self, options: NdiReceiverOptions) -> Option<Box<dyn NdiReceiver>> {
        if !self.is_available() {
            return None;
        }
        let (sender, receiver) = mpsc::channel();
        let state = Arc::new(MockReceiverState::default());
        state.muted.store(options.muted, Ordering::Relaxed);
        state.fps_limit.store(options.fps_limit, Ordering::Relaxed);
        *state.options.lock().unwrap() = options;
        self.receivers.lock().unwrap().push(MockReceiverHandle {
            state: state.clone(),
            events: sender,
        });
        Some(Box::new(MockReceiver {
            state,
            events: receiver,
        }))
    }
}

#[derive(Default)]
/// [`ServerConfig`] in memory.
pub struct MockServerConfig {
    /// Configs by server name.
    pub configs: Mutex<HashMap<String, XmlNode>>,
}

impl MockServerConfig {
    /// A config whose channels have these NDI outputs: `None` for a channel
    /// with no `<ndi>` consumer, `Some(name)` for one with that `<name>`.
    pub fn set_ndi_outputs(&self, device_name: &str, outputs: &[Option<&str>]) {
        let channels = outputs
            .iter()
            .map(|output| {
                let consumers = match output {
                    Some(name) => vec![XmlNode::with_children(
                        "ndi",
                        vec![XmlNode::with_text("name", name)],
                    )],
                    None => vec![XmlNode::new("screen")],
                };
                XmlNode::with_children(
                    "channel",
                    vec![XmlNode::with_children("consumers", consumers)],
                )
            })
            .collect();
        let root = XmlNode::with_children(
            "configuration",
            vec![XmlNode::with_children("channels", channels)],
        );
        self.configs
            .lock()
            .unwrap()
            .insert(device_name.to_string(), root);
    }
}

impl ServerConfig for MockServerConfig {
    fn load(&self, device_name: &str) -> Option<XmlNode> {
        self.configs.lock().unwrap().get(device_name).cloned()
    }
}

/// [`RunSheetServer`] in memory.
pub struct MockRunSheet {
    /// Whether it is enabled.
    pub enabled: AtomicBool,
    /// Whether it is listening.
    pub running: AtomicBool,
    /// Whether `start()` manages to bind its port.
    pub can_start: AtomicBool,
    /// The port it reports.
    pub port: AtomicI32,
}

impl Default for MockRunSheet {
    fn default() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            running: AtomicBool::new(false),
            can_start: AtomicBool::new(true),
            port: AtomicI32::new(3000),
        }
    }
}

impl RunSheetServer for MockRunSheet {
    fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }
    fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }
    fn start(&self) {
        self.running
            .store(self.can_start.load(Ordering::Relaxed), Ordering::Relaxed);
    }
    fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }
    fn configured_port(&self) -> i32 {
        self.port.load(Ordering::Relaxed)
    }
}

#[derive(Default)]
/// [`OgrafLibrary`] in memory.
pub struct MockOgraf {
    /// (template path, name) -> manifest path.
    pub manifests: Mutex<HashMap<(String, String), String>>,
    /// manifest path -> what parsing it gives.
    pub parsed: Mutex<HashMap<String, OgrafManifest>>,
}

impl OgrafLibrary for MockOgraf {
    fn find_manifest(&self, template_path: &str, name: &str) -> String {
        self.manifests
            .lock()
            .unwrap()
            .get(&(template_path.to_string(), name.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    fn load(&self, manifest_path: &str) -> Option<OgrafManifest> {
        self.parsed.lock().unwrap().get(manifest_path).cloned()
    }
}

/// Every mock, kept by its concrete type so a test can reach in.
pub struct Mocks {
    /// Settings.
    pub settings: Arc<MockSettings>,
    /// Servers.
    pub devices: Arc<MockDevices>,
    /// Thumbnails and formats.
    pub library: Arc<MockLibrary>,
    /// OSC.
    pub osc: Arc<MockOsc>,
    /// NDI.
    pub ndi: Arc<MockNdi>,
    /// Server configs.
    pub server_config: Arc<MockServerConfig>,
    /// The live run sheet.
    pub run_sheet: Arc<MockRunSheet>,
    /// OGraf.
    pub ograf: Arc<MockOgraf>,
}

impl Default for Mocks {
    fn default() -> Self {
        Self {
            settings: Arc::new(MockSettings::default()),
            devices: Arc::new(MockDevices::default()),
            library: Arc::new(MockLibrary::default()),
            osc: Arc::new(MockOsc::default()),
            ndi: Arc::new(MockNdi::installed()),
            server_config: Arc::new(MockServerConfig::default()),
            run_sheet: Arc::new(MockRunSheet::default()),
            ograf: Arc::new(MockOgraf::default()),
        }
    }
}

impl Mocks {
    /// The mocks as [`Services`].
    pub fn services(&self) -> Services {
        Services {
            settings: self.settings.clone(),
            devices: self.devices.clone(),
            library: self.library.clone(),
            osc: self.osc.clone(),
            ndi: self.ndi.clone(),
            server_config: self.server_config.clone(),
            run_sheet: self.run_sheet.clone(),
            ograf: self.ograf.clone(),
            safe_start: false,
        }
    }
}
