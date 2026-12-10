//! What the panels of this crate use from the running client.
//!
//! - **Rules**: the `src/Common` headers the panels are built on, from
//!   `caspar-common`, re-exported here so the panels have one place to look.
//! - **Services** (the traits below): the running parts of the client the
//!   panels talk to. The shell implements them over the real crates
//!   (`caspar-ui/src/host/preview.rs`: the database, `caspar-core`'s device
//!   manager, `caspar-osc`'s subscription registry, [`crate::ndi::NdiSystem`]
//!   over `caspar-ndi`, the server's `casparcg.config`, `caspar-sheets`' live
//!   run sheet and `caspar-common`'s OGraf manifests). [`mock`] has in-memory
//!   versions for the tests and the example.

pub use caspar_common::{
    audio_level_track, loudness_meter, meter_ballistics, ndi_input_rules, presenter_output_rules,
    reference_capture_rules, reference_image, template_preview_data,
};

use crate::media::Frame;
use std::sync::Arc;

// ---- Common/Global.h -------------------------------------------------------

/// The `Stream::`, `Panel::`, `Osc::` and `Rundown::` constants these panels
/// use, from `caspar_common::global`, with the panel heights as the egui
/// sizes they are drawn at.
pub mod global {
    use caspar_common::global as common;

    /// The UDP port the stream arrives on by default.
    pub const STREAM_DEFAULT_PORT: i32 = common::stream::DEFAULT_PORT;
    /// The compact stream's width.
    pub const STREAM_COMPACT_WIDTH: i32 = common::stream::COMPACT_WIDTH;
    /// The compact stream's height.
    pub const STREAM_COMPACT_HEIGHT: i32 = common::stream::COMPACT_HEIGHT;

    /// The Preview panel's default height.
    pub const DEFAULT_PREVIEW_HEIGHT: f32 = common::panel::DEFAULT_PREVIEW_HEIGHT as f32;
    /// The Live panel's default height.
    pub const DEFAULT_LIVE_HEIGHT: f32 = common::panel::DEFAULT_LIVE_HEIGHT as f32;
    /// The Audio Levels panel's default height.
    pub const DEFAULT_AUDIOLEVELS_HEIGHT: f32 = common::panel::DEFAULT_AUDIOLEVELS_HEIGHT as f32;
    /// The Preview panel's collapsed height.
    pub const COMPACT_PREVIEW_HEIGHT: f32 = common::panel::COMPACT_PREVIEW_HEIGHT as f32;
    /// The Live panel's collapsed height.
    pub const COMPACT_LIVE_HEIGHT: f32 = common::panel::COMPACT_LIVE_HEIGHT as f32;
    /// The Audio Levels panel's collapsed height.
    pub const COMPACT_AUDIOLEVELS_HEIGHT: f32 = common::panel::COMPACT_AUDIOLEVELS_HEIGHT as f32;

    /// The OSC address of a channel's audio levels.
    pub const AUDIOCHANNEL_FILTER: &str = common::osc::AUDIOCHANNEL_FILTER;

    /// A still image.
    pub const RUNDOWN_STILL: &str = common::rundown::STILL;
    /// A template.
    pub const RUNDOWN_TEMPLATE: &str = common::rundown::TEMPLATE;
    /// A movie.
    pub const RUNDOWN_MOVIE: &str = common::rundown::MOVIE;

    /// `Osc::AUDIOCHANNEL_FILTER` with its address and channel filled in.
    pub fn audio_channel_filter(ip_address: &str, channel: i32) -> String {
        AUDIOCHANNEL_FILTER
            .replace("#IPADDRESS#", ip_address)
            .replace("#CHANNEL#", &channel.to_string())
    }
}

// ---- caspar-db: settings, devices, thumbnails, formats ---------------------

/// The Configuration table: `DatabaseManager::getConfigurationByName(name)
/// .getValue()` and `updateConfiguration`. A name never written reads empty.
pub trait Settings: Send + Sync {
    /// The value of `name`; empty when unset.
    fn get(&self, name: &str) -> String;
    /// Sets `name` to `value`.
    fn set(&self, name: &str, value: &str);
}

/// `Core/Models/DeviceModel`, the fields these panels read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceModel {
    /// The server's name.
    pub name: String,
    /// How many channels it has.
    pub channels: i32,
    /// Comma-separated format names, one per channel.
    pub channel_formats: String,
    /// Its preview channel; 0 for none.
    pub preview_channel: i32,
    /// Its template folder.
    pub template_path: String,
    /// Its media folder.
    pub media_path: String,
}

/// Thumbnails and formats from the database.
pub trait Library: Send + Sync {
    /// `getThumbnailByNameAndDeviceName(name, device).getData()`: a PNG in
    /// base64, empty when the server made none.
    fn thumbnail_data(&self, name: &str, device_name: &str) -> String;
    /// `getFormat(name)`: the format's width and height.
    fn format_size(&self, format_name: &str) -> Option<(i32, i32)>;
}

// ---- caspar-core DeviceManager over caspar-amcp ---------------------------

/// The servers (`DeviceManager`).
pub trait Devices: Send + Sync {
    /// Every configured server, in the database's order.
    fn models(&self) -> Vec<DeviceModel>;

    /// The server called `name`.
    fn model(&self, name: &str) -> Option<DeviceModel> {
        self.models().into_iter().find(|m| m.name == name)
    }

    /// `DeviceManager::getDeviceByName(name) != nullptr`.
    fn has_device(&self, name: &str) -> bool;
    /// Whether server `name` is connected.
    fn is_connected(&self, name: &str) -> bool;
    /// `AmcpDevice::resolveIpAddress()`: the address OSC from it arrives from.
    fn resolve_ip_address(&self, name: &str) -> String;
    /// `AmcpDevice::localAddress()`: this machine's end of the AMCP connection,
    /// empty when not connected.
    fn local_address(&self, name: &str) -> String;
    /// `CasparDevice::sendCommand` / `writeMessage`.
    fn send_command(&self, name: &str, command: &str);

    /// A number that changes when a server is added or removed
    /// (`deviceAdded` / `deviceRemoved`).
    fn generation(&self) -> u64 {
        0
    }
}

// ---- caspar-osc ------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
/// An OSC argument.
pub enum OscValue {
    /// `i`.
    Int(i32),
    /// `h`.
    Long(i64),
    /// `f`.
    Float(f32),
    /// `d`.
    Double(f64),
    /// `T` or `F`.
    Bool(bool),
    /// `s`.
    String(String),
}

impl OscValue {
    /// `QVariant::toInt()`.
    pub fn to_int(&self) -> i32 {
        match self {
            OscValue::Int(v) => *v,
            OscValue::Long(v) => *v as i32,
            OscValue::Float(v) => v.round() as i32,
            OscValue::Double(v) => v.round() as i32,
            OscValue::Bool(v) => i32::from(*v),
            OscValue::String(v) => qtcompat::to_int(v).unwrap_or(0),
        }
    }

    /// `QVariant::toDouble()`.
    pub fn to_double(&self) -> f64 {
        match self {
            OscValue::Int(v) => *v as f64,
            OscValue::Long(v) => *v as f64,
            OscValue::Float(v) => *v as f64,
            OscValue::Double(v) => *v,
            OscValue::Bool(v) => f64::from(u8::from(*v)),
            OscValue::String(v) => qtcompat::to_double(v).unwrap_or(0.0),
        }
    }
}

/// An `OscSubscription`: the messages that matched its filter since the last
/// poll, oldest first, each as its argument list. Dropping it unsubscribes.
pub trait OscSubscription: Send {
    /// The argument lists that arrived since the last poll.
    fn poll(&mut self) -> Vec<Vec<OscValue>>;
}

/// Where OSC subscriptions come from.
pub trait OscHub: Send + Sync {
    /// Subscribes to messages whose address matches `filter`.
    fn subscribe(&self, filter: &str) -> Box<dyn OscSubscription>;
}

// ---- caspar-ndi: implemented by crate::ndi::NdiSystem ----------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
/// The bandwidth an NDI receiver asks for.
pub enum NdiBandwidth {
    #[default]
    /// Full quality.
    Highest,
    /// A low-bandwidth preview.
    Lowest,
    /// Sound only.
    AudioOnly,
}

/// `Qt::TransformationMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scaling {
    /// Nearest neighbour.
    Fast,
    #[default]
    /// Smooth.
    Smooth,
}

#[derive(Debug, Clone, Default)]
/// How to open an NDI receiver.
pub struct NdiReceiverOptions {
    /// The source's name.
    pub source: String,
    /// Start muted.
    pub muted: bool,
    /// The bandwidth to ask for.
    pub bandwidth: NdiBandwidth,
    /// 0 = no limit.
    pub fps_limit: i32,
    /// Measure loudness as the audio comes and report it ten times a second.
    pub loudness: bool,
}

#[derive(Debug, Clone)]
/// What an NDI receiver reports.
pub enum NdiEvent {
    /// A picture.
    VideoFrame(Arc<Frame>),
    /// Loudness readings, LUFS.
    Loudness {
        /// Momentary loudness.
        momentary: f64,
        /// Short-term loudness.
        short_term: f64,
        /// Integrated loudness.
        integrated: f64,
    },
    /// Connected (true) or lost.
    ConnectionState(bool),
    /// The receiver stopped.
    Finished,
}

/// `Ndi/NdiReceiver`: one receiver on its own thread. Dropping it stops it.
pub trait NdiReceiver: Send {
    /// What arrived since the last poll.
    fn poll(&mut self) -> Vec<NdiEvent>;
    /// Mutes or unmutes the sound.
    fn set_muted(&self, muted: bool);
    /// Caps the frame rate; 0 for no cap.
    fn set_fps_limit(&self, fps: i32);
    /// The size the viewer shows frames at; frames are scaled to it on the
    /// receiver's thread. Zero means not known yet.
    fn set_target_size(&self, width: i32, height: i32);
    /// How frames are scaled.
    fn set_scaling(&self, scaling: Scaling);
    /// The last frame sent has been drawn; until then new ones are dropped.
    fn frame_shown(&self);
    /// Starts the integrated loudness again.
    fn reset_loudness(&self);
    /// Asks the receiver's thread to stop.
    fn request_stop(&self);
}

/// `Ndi/NdiManager`: the runtime-loaded NDI library and its discovery.
pub trait NdiRuntime: Send + Sync {
    /// Load the runtime and start discovery. Safe to call again.
    fn initialize(&self) -> bool;
    /// Whether the runtime loaded.
    fn is_available(&self) -> bool;
    /// The names of the sources discovered so far.
    fn sources(&self) -> Vec<String>;
    /// A number that changes whenever `sources()` does (`sourcesChanged`).
    fn sources_generation(&self) -> u64;
    /// Opens a receiver; `None` when it could not.
    fn open(&self, options: NdiReceiverOptions) -> Option<Box<dyn NdiReceiver>>;
}

// ---- Common/ServerConfigXml + Widgets/ServerConfigFile ---------------------

/// An element of a server's casparcg.config, as `ServerConfigXml::Node` holds
/// it (comments left out).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XmlNode {
    /// The element's name.
    pub name: String,
    /// Its text.
    pub text: String,
    /// Its child elements.
    pub children: Vec<XmlNode>,
}

impl XmlNode {
    /// An empty element called `name`.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            ..Self::default()
        }
    }

    /// An element called `name` holding `text`.
    pub fn with_text(name: &str, text: &str) -> Self {
        Self {
            name: name.to_string(),
            text: text.to_string(),
            children: Vec::new(),
        }
    }

    /// An element called `name` holding `children`.
    pub fn with_children(name: &str, children: Vec<XmlNode>) -> Self {
        Self {
            name: name.to_string(),
            text: String::new(),
            children,
        }
    }

    /// `ServerConfigXml::child`.
    pub fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.name == name)
    }

    /// `ServerConfigXml::elements(node, name)`.
    pub fn elements(&self, name: &str) -> Vec<&XmlNode> {
        self.children.iter().filter(|c| c.name == name).collect()
    }

    /// `ServerConfigXml::find`: a path of element names.
    pub fn find(&self, path: &str) -> Option<&XmlNode> {
        let mut current = self;
        for step in path.split('/').filter(|s| !s.is_empty()) {
            current = current.child(step)?;
        }
        Some(current)
    }

    /// `ServerConfigXml::value(node, name)`: a child element's text, trimmed.
    pub fn value(&self, path: &str) -> String {
        self.find(path)
            .map(|n| n.text.trim().to_string())
            .unwrap_or_default()
    }
}

/// Reads servers' casparcg.config files.
pub trait ServerConfig: Send + Sync {
    /// `ServerConfigFile::load(device)`: the root of that server's
    /// casparcg.config, or `None` when it cannot be read from here.
    fn load(&self, device_name: &str) -> Option<XmlNode>;
}

// ---- caspar-sheets: LiveRunSheet + SheetCacheServer ------------------------

/// The live run sheet server.
pub trait RunSheetServer: Send + Sync {
    /// `LiveRunSheet::isEnabled()`.
    fn is_enabled(&self) -> bool;
    /// Turns the live run sheet on or off.
    fn set_enabled(&self, enabled: bool);
    /// `SheetCacheServer::start()`.
    fn start(&self);
    /// Whether the server is listening.
    fn is_running(&self) -> bool;
    /// The port it listens on when started.
    fn configured_port(&self) -> i32;
}

// ---- Common/OgrafManifest --------------------------------------------------

/// An OGraf manifest, as far as the preview reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OgrafManifest {
    /// Whether the manifest parsed.
    pub valid: bool,
    /// Why not, when it did not.
    pub error: String,
    /// The graphic's HTML file.
    pub main: String,
    /// How many steps it has.
    pub step_count: i32,
    /// `Ograf::defaultDataFor(manifest.schema)` as compact JSON.
    pub default_data_json: String,
}

/// OGraf graphics on disk.
pub trait OgrafLibrary: Send + Sync {
    /// `Ograf::findManifest`: the manifest path, or empty when the name is an
    /// ordinary CasparCG template.
    fn find_manifest(&self, template_path: &str, name: &str) -> String;
    /// Read and `Ograf::parse` a manifest. `None` when the file cannot be opened.
    fn load(&self, manifest_path: &str) -> Option<OgrafManifest>;
}

// ---- caspar-commands and Core/Models/LibraryModel --------------------------

/// `LibraryModel`, the fields a selection carries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryItem {
    /// The item's name.
    pub name: String,
    /// `Rundown::MOVIE`, `Rundown::STILL`, `Rundown::TEMPLATE`, ...
    pub kind: String,
    /// The server's name.
    pub device_name: String,
}

/// What `TemplateCommand` says about the selected item, read when asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TemplateData {
    /// The template's name.
    pub template_name: String,
    /// `getTemplateDataModels()`: key and value, in order.
    pub fields: Vec<(String, String)>,
    /// Send stored data instead of fields.
    pub use_stored_data: bool,
    /// Send the data as JSON.
    pub send_as_json: bool,
    /// Upper-case the data keys.
    pub use_uppercase_data: bool,
    /// What newlines in the data become.
    pub newline_behavior: i32,
}

/// The selected rundown item's command. Held weakly, as the original holds a
/// `QPointer`: the item can be deleted while it is still the one previewed.
pub trait SelectedCommand: Send + Sync {
    /// `AbstractCommand::getChannel()`.
    fn channel(&self) -> i32;
    /// `Some` when the command is a `TemplateCommand`.
    fn template(&self) -> Option<TemplateData>;
}

// ---- The bundle a panel is given -------------------------------------------

#[derive(Clone)]
/// Everything a panel reaches outside itself.
pub struct Services {
    /// Settings.
    pub settings: Arc<dyn Settings>,
    /// Servers.
    pub devices: Arc<dyn Devices>,
    /// Thumbnails and formats.
    pub library: Arc<dyn Library>,
    /// OSC.
    pub osc: Arc<dyn OscHub>,
    /// NDI.
    pub ndi: Arc<dyn NdiRuntime>,
    /// Server config files.
    pub server_config: Arc<dyn ServerConfig>,
    /// The live run sheet server.
    pub run_sheet: Arc<dyn RunSheetServer>,
    /// OGraf graphics.
    pub ograf: Arc<dyn OgrafLibrary>,
    /// `SafeStart::active()`, fixed for the life of the process.
    pub safe_start: bool,
}

/// `PanelHelper::isPanelCollapsed`.
pub fn is_panel_collapsed(settings: &dyn Settings, panel_id: &str) -> bool {
    settings.get(&format!("PanelCollapsed_{panel_id}")) == "true"
}

/// `PanelHelper::setPanelCollapsed`. The layout rebuild a spanned panel needs
/// is the shell's to do; it reads the same setting.
pub fn set_panel_collapsed(settings: &dyn Settings, panel_id: &str, collapsed: bool) {
    settings.set(
        &format!("PanelCollapsed_{panel_id}"),
        if collapsed { "true" } else { "" },
    );
}

/// Milliseconds since the epoch, as `QDateTime::currentMSecsSinceEpoch()`.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(any(test, feature = "mock"))]
pub mod mock;
