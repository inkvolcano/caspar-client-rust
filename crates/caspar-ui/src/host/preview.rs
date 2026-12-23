//! The Preview, Live and Audio Levels panels in the shell (`caspar-preview`),
//! the services they run on, and the two menu commands that reach them.
//!
//! [`MediaPanels`] owns the three panels, the loudness monitors they share and
//! the Presenter View dialog. With a database it runs them on the client
//! ([`client_services`]):
//!
//! | Service | Original | Here |
//! |---|---|---|
//! | `Settings` | `DatabaseManager` configuration | [`DbSettings`] over `caspar_db::Database` |
//! | `Devices` | `DeviceManager`, `CasparDevice` | [`CoreDevices`] over `caspar_core::DeviceManager` |
//! | `Library` | thumbnails and formats tables | [`DbLibrary`] |
//! | `OscHub` | `OscSubscriptionRegistry` | [`RegistryOsc`] over `caspar_osc` |
//! | `NdiRuntime` | `NdiManager` | `caspar_preview::ndi::NdiSystem` |
//! | `ServerConfig` | `ServerConfigFile::load` | [`ConfigFiles`] |
//! | `RunSheetServer` | `LiveRunSheet`, `SheetCacheServer` | [`RunSheet`]; the Sheets host attaches the server |
//! | `OgrafLibrary` | `Ograf::findManifest`, `Ograf::load` | [`Ograf`] over `caspar_common::ograf_manifest` |
//!
//! Without a database (examples, screenshots) the panels run on
//! `caspar_preview`'s in-memory services, with the shell's configuration as
//! their settings.
//!
//! Selections reach the Preview panel as in the original: the Library's
//! `LibraryItemSelectedEvent` and the Inspector's `TargetChangedEvent` from
//! the bus, and the rundown's current item, which is read from the hosted
//! rundown each frame (the rundown does not put `RundownItemSelectedEvent`
//! on the bus). `DisconnectStreamEvent` and `CloseApplicationEvent` reach the
//! Live panel.
//!
//! | Command | Original | Here |
//! |---|---|---|
//! | Rundown > Presenter View On A Channel... | `PresenterOutputDialog::open` | [`MediaPanels::open_presenter_view`] |
//! | Other > Disconnect Stream | `fireDisconnectStreamEvent()` | `Event::DisconnectStream` on the bus; straight to the Live panel without one |

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use caspar_core::events::Event;
use caspar_core::{DeviceManager, DeviceManagerEvent, Subscription};
use caspar_db::{ConfigurationModel, Database};
use caspar_osc::OscSubscriptionRegistry;
use caspar_preview::audio_levels::AudioLevelsPanel;
use caspar_preview::live::LivePanel;
use caspar_preview::loudness_monitor::LoudnessMonitors;
use caspar_preview::media::ffmpeg::FfmpegBackend;
use caspar_preview::media::mock::MockMedia;
use caspar_preview::media::MediaBackend;
use caspar_preview::presenter_output::PresenterOutputDialog;
use caspar_preview::preview::PreviewPanel;
use caspar_preview::services::{
    self as svc, LibraryItem, OgrafManifest, OscValue, SelectedCommand, Services, TemplateData,
    XmlNode,
};
use eframe::egui;

use crate::config::Config;
use crate::hosted::HostedPanels;
use crate::menu::Command;
use crate::panels::PanelKind;
use crate::rundown_vm::CoreRundownVm;
use crate::shell::Shell;

// ---- the services over the running client ----------------------------------

/// The Configuration table.
pub struct DbSettings(pub Arc<Database>);

impl svc::Settings for DbSettings {
    fn get(&self, name: &str) -> String {
        self.0.get_configuration_by_name(name).value
    }

    fn set(&self, name: &str, value: &str) {
        self.0
            .update_configuration(&ConfigurationModel::new(0, name, value));
    }
}

/// The servers, through the device manager.
pub struct CoreDevices {
    devices: DeviceManager,
    /// `deviceAdded` / `deviceRemoved` since the last look.
    added_removed: Mutex<Subscription<DeviceManagerEvent>>,
    generation: AtomicU64,
}

impl CoreDevices {
    /// Devices over the core's device manager.
    pub fn new(devices: DeviceManager) -> Self {
        let added_removed = Mutex::new(devices.subscribe());
        Self {
            devices,
            added_removed,
            generation: AtomicU64::new(0),
        }
    }
}

fn device_model(model: caspar_db::DeviceModel) -> svc::DeviceModel {
    svc::DeviceModel {
        name: model.name,
        channels: model.channels,
        channel_formats: model.channel_formats,
        preview_channel: model.preview_channel,
        template_path: model.template_path,
        media_path: model.media_path,
    }
}

impl svc::Devices for CoreDevices {
    fn models(&self) -> Vec<svc::DeviceModel> {
        self.devices
            .device_models()
            .into_iter()
            .map(device_model)
            .collect()
    }

    fn model(&self, name: &str) -> Option<svc::DeviceModel> {
        self.devices.device_model_by_name(name).map(device_model)
    }

    fn has_device(&self, name: &str) -> bool {
        self.devices.device_by_name(name).is_some()
    }

    fn is_connected(&self, name: &str) -> bool {
        self.devices
            .device_by_name(name)
            .is_some_and(|d| d.is_connected())
    }

    fn resolve_ip_address(&self, name: &str) -> String {
        self.devices
            .device_by_name(name)
            .map(|d| d.resolve_ip_address())
            .unwrap_or_default()
    }

    fn local_address(&self, name: &str) -> String {
        self.devices
            .device_by_name(name)
            .map(|d| d.local_address())
            .unwrap_or_default()
    }

    fn send_command(&self, name: &str, command: &str) {
        if let Some(device) = self.devices.device_by_name(name) {
            device.write(command);
        }
    }

    fn generation(&self) -> u64 {
        let events = self
            .added_removed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .drain();
        let changes = events
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    DeviceManagerEvent::DeviceAdded(_) | DeviceManagerEvent::DeviceRemoved
                )
            })
            .count() as u64;
        self.generation.fetch_add(changes, Ordering::Relaxed) + changes
    }
}

/// Thumbnails and formats from the database.
pub struct DbLibrary(pub Arc<Database>);

impl svc::Library for DbLibrary {
    fn thumbnail_data(&self, name: &str, device_name: &str) -> String {
        self.0
            .get_thumbnail_by_name_and_device_name(name, device_name)
            .data
    }

    fn format_size(&self, format_name: &str) -> Option<(i32, i32)> {
        let format = self.0.get_format(format_name);
        // An unknown name reads as an empty FormatModel.
        (!format.name.is_empty()).then_some((format.width, format.height))
    }
}

/// OSC through the subscription registry the listeners dispatch to.
pub struct RegistryOsc(pub Arc<OscSubscriptionRegistry>);

struct RegistrySubscription {
    _subscription: caspar_osc::OscSubscription,
    received: mpsc::Receiver<Vec<OscValue>>,
}

impl svc::OscSubscription for RegistrySubscription {
    fn poll(&mut self) -> Vec<Vec<OscValue>> {
        self.received.try_iter().collect()
    }
}

fn osc_value(value: &caspar_osc::OscValue) -> OscValue {
    match value {
        caspar_osc::OscValue::Bool(v) => OscValue::Bool(*v),
        caspar_osc::OscValue::Int(v) => OscValue::Int(*v),
        caspar_osc::OscValue::LongLong(v) => OscValue::Long(*v),
        caspar_osc::OscValue::Float(v) => OscValue::Float(*v),
        caspar_osc::OscValue::Double(v) => OscValue::Double(*v),
        caspar_osc::OscValue::String(v) => OscValue::String(v.clone()),
    }
}

impl svc::OscHub for RegistryOsc {
    fn subscribe(&self, filter: &str) -> Box<dyn svc::OscSubscription> {
        let (sender, received) = mpsc::channel();
        let sender = Mutex::new(sender);
        let subscription = caspar_osc::OscSubscription::new(&self.0, filter, move |_, args| {
            let values = args.iter().map(osc_value).collect();
            let _ = sender
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .send(values);
        });
        Box::new(RegistrySubscription {
            _subscription: subscription,
            received,
        })
    }
}

/// `ServerConfigFile::load`: the `casparcg.config` beside the server's
/// executable (Settings > Servers > server path).
pub struct ConfigFiles {
    devices: DeviceManager,
}

impl ConfigFiles {
    /// Server config files over the core's device manager.
    pub fn new(devices: DeviceManager) -> Self {
        Self { devices }
    }
}

/// A `casparcg.config` as the panels read it: elements only, comments left out.
pub fn parse_server_config(text: &str) -> Option<XmlNode> {
    let document = caspar_common::server_config_xml::parse(text);
    if !document.ok {
        return None;
    }
    document.root.as_ref().map(xml_node)
}

fn xml_node(node: &caspar_common::server_config_xml::NodePtr) -> XmlNode {
    let node = node.borrow();
    XmlNode {
        name: node.name.clone(),
        text: node.text.clone(),
        children: node
            .children
            .iter()
            .filter(|c| !c.borrow().comment)
            .map(xml_node)
            .collect(),
    }
}

impl svc::ServerConfig for ConfigFiles {
    fn load(&self, device_name: &str) -> Option<XmlNode> {
        let model = self.devices.device_model_by_name(device_name)?;
        let executable = caspar_updater::process_control::server_executable_for(&model.server_path);
        if executable.is_empty() {
            return None;
        }
        let file = std::path::Path::new(&executable)
            .parent()?
            .join("casparcg.config");
        let bytes = std::fs::read(file).ok()?;
        parse_server_config(&String::from_utf8_lossy(&bytes))
    }
}

/// The live run sheet: the setting is here; the server that serves it is
/// the Sheets panel's (`SheetCacheServer`), which attaches it with
/// [`RunSheet::attach`]. Until then it reads as not running and starting it
/// does nothing.
pub struct RunSheet {
    settings: Arc<dyn svc::Settings>,
    server: Mutex<Option<RunSheetLink>>,
}

/// How the shell's `SheetCacheServer` is reached.
pub struct RunSheetLink {
    /// Whether the run sheet server is running.
    pub is_running: Box<dyn Fn() -> bool + Send + Sync>,
    /// Starts the run sheet server.
    pub start: Box<dyn Fn() + Send + Sync>,
}

impl RunSheet {
    /// A run sheet service over these settings.
    pub fn new(settings: Arc<dyn svc::Settings>) -> Self {
        Self {
            settings,
            server: Mutex::new(None),
        }
    }

    /// Connects the live run sheet server.
    pub fn attach(&self, link: RunSheetLink) {
        *self.server.lock().unwrap_or_else(|p| p.into_inner()) = Some(link);
    }
}

impl svc::RunSheetServer for RunSheet {
    /// `LiveRunSheet::isEnabled` (`caspar_sheets::live_run_sheet::is_enabled`).
    fn is_enabled(&self) -> bool {
        self.settings.get("LiveRunSheet") == "true"
    }

    fn set_enabled(&self, enabled: bool) {
        self.settings
            .set("LiveRunSheet", if enabled { "true" } else { "false" });
    }

    fn start(&self) {
        if let Some(link) = &*self.server.lock().unwrap_or_else(|p| p.into_inner()) {
            (link.start)();
        }
    }

    fn is_running(&self) -> bool {
        self.server
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .is_some_and(|link| (link.is_running)())
    }

    /// `SheetCacheServer::configuredPort`
    /// (`caspar_sheets::cache_server::configured_port`).
    fn configured_port(&self) -> i32 {
        match qtcompat::to_int(&self.settings.get("SheetsHostCachePort")) {
            Some(port) if (1..=65535).contains(&port) => port,
            _ => 3000,
        }
    }
}

/// OGraf graphics in the template folders.
pub struct Ograf;

impl svc::OgrafLibrary for Ograf {
    fn find_manifest(&self, template_path: &str, name: &str) -> String {
        caspar_common::ograf_manifest::find_manifest(template_path, name)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn load(&self, manifest_path: &str) -> Option<OgrafManifest> {
        use caspar_common::ograf_manifest as ograf;
        use caspar_common::qt_json::{to_compact, Json};
        let bytes = std::fs::read(manifest_path).ok()?;
        let manifest = ograf::parse(&bytes);
        Some(OgrafManifest {
            valid: manifest.valid,
            error: manifest.error,
            main: manifest.main,
            step_count: manifest.step_count,
            default_data_json: to_compact(&Json::Object(ograf::default_data_for(&manifest.schema))),
        })
    }
}

/// The panels' services over the running client.
pub fn client_services(
    client: &crate::services::Services,
    osc: Arc<OscSubscriptionRegistry>,
    safe_start: bool,
) -> (Services, Arc<RunSheet>) {
    let core = &client.core;
    let settings: Arc<dyn svc::Settings> = Arc::new(DbSettings(core.database.clone()));
    let run_sheet = Arc::new(RunSheet::new(settings.clone()));
    let services = Services {
        settings,
        devices: Arc::new(CoreDevices::new(core.devices.clone())),
        library: Arc::new(DbLibrary(core.database.clone())),
        osc: Arc::new(RegistryOsc(osc)),
        ndi: Arc::new(caspar_preview::ndi::NdiSystem::new()),
        server_config: Arc::new(ConfigFiles::new(core.devices.clone())),
        run_sheet: run_sheet.clone(),
        ograf: Arc::new(Ograf),
        safe_start,
    };
    (services, run_sheet)
}

/// The panels' services without a database: in memory, with the shell's
/// configuration as the settings.
pub fn mock_services(config: &Config, safe_start: bool) -> Services {
    let mocks = svc::mock::Mocks::default();
    for (name, value) in config.iter() {
        svc::Settings::set(mocks.settings.as_ref(), name, value);
    }
    Services {
        safe_start,
        ..mocks.services()
    }
}

/// FFmpeg when it is installed (beside the client, `CASPARCG_FFMPEG`, or on
/// the PATH); otherwise nothing plays, and the panels say so.
pub fn media_backend() -> Arc<dyn MediaBackend> {
    let ffmpeg = FfmpegBackend::locate();
    if ffmpeg.is_available() {
        Arc::new(ffmpeg)
    } else {
        Arc::new(MockMedia::new())
    }
}

// ---- the rundown's selection ---------------------------------------------

/// The selected rundown item's command, as the Preview panel reads it.
///
/// `template` is filled from a `TemplateCommand` row.
struct ItemCommand {
    channel: i32,
    template: Option<TemplateData>,
}

impl SelectedCommand for ItemCommand {
    fn channel(&self) -> i32 {
        self.channel
    }

    fn template(&self) -> Option<TemplateData> {
        self.template.clone()
    }
}

/// The current rundown item, what the Preview is told about it, and a key
/// that changes when any of that does.
fn rundown_selection(
    rundown: &CoreRundownVm,
) -> Option<(u64, LibraryItem, Arc<dyn SelectedCommand>)> {
    let (id, item, channel) = rundown.current_item()?;
    let template = rundown.current_command().and_then(template_data);
    let mut key = std::collections::hash_map::DefaultHasher::new();
    (id, &item.0, &item.1, &item.2, channel).hash(&mut key);
    if let Some(t) = &template {
        (
            &t.template_name,
            &t.fields,
            t.use_stored_data,
            t.send_as_json,
        )
            .hash(&mut key);
        (t.use_uppercase_data, t.newline_behavior).hash(&mut key);
    }
    let model = LibraryItem {
        kind: item.0,
        name: item.1,
        device_name: item.2,
    };
    let command: Arc<dyn SelectedCommand> = Arc::new(ItemCommand { channel, template });
    Some((key.finish(), model, command))
}

/// What the Preview panel reads from a template row
/// (`TemplateCommand::getTemplateDataModels()` and its flags).
fn template_data(command: &caspar_commands::Command) -> Option<TemplateData> {
    let caspar_commands::Command::Template(t) = command else {
        return None;
    };
    Some(TemplateData {
        template_name: t.template_name().to_owned(),
        fields: t
            .template_data_models()
            .iter()
            .map(|m| (m.key().to_owned(), m.value().to_owned()))
            .collect(),
        use_stored_data: t.use_stored_data(),
        send_as_json: t.send_as_json(),
        use_uppercase_data: t.use_uppercase_data(),
        newline_behavior: t.newline_behavior(),
    })
}

// ---- the panels -----------------------------------------------------------

/// The Preview, Live and Audio Levels panels and what they run on.
pub struct MediaPanels {
    /// What the panels run on; also what the Inspector's reference capture
    /// (`caspar_preview::reference_capture`) is started with.
    pub services: Services,
    /// Loudness monitors.
    pub monitors: Arc<LoudnessMonitors>,
    /// Preview panel.
    pub preview: PreviewPanel,
    /// Live panel.
    pub live: LivePanel,
    /// Audio Levels panel.
    pub levels: AudioLevelsPanel,
    /// Rundown > Presenter View On A Channel..., while open.
    pub presenter: Option<PresenterOutputDialog>,
    /// The live run sheet, for the Sheets host to attach its server to.
    pub run_sheet: Option<Arc<RunSheet>>,
    bus: Option<Subscription<Event>>,
    /// The rundown selection last given to the Preview panel.
    rundown_key: Option<u64>,
    /// The selected command is held weakly by the Preview, as a `QPointer`.
    rundown_command: Option<Arc<dyn SelectedCommand>>,
    #[cfg(feature = "webview")]
    template_view_tried: bool,
}

impl MediaPanels {
    /// The panels over these services.
    pub fn new(
        config: &Config,
        client: Option<&crate::services::Services>,
        safe_start: bool,
    ) -> Self {
        let (services, run_sheet, bus) = match client {
            Some(client) => {
                let (services, run_sheet) = client_services(
                    client,
                    OscSubscriptionRegistry::instance().clone(),
                    safe_start,
                );
                let bus = client.core.events.subscribe_where(|e| {
                    matches!(
                        e,
                        Event::LibraryItemSelected(_)
                            | Event::TargetChanged(_)
                            | Event::DisconnectStream
                            | Event::CloseApplication(_)
                    )
                });
                (services, Some(run_sheet), Some(bus))
            }
            None => (mock_services(config, safe_start), None, None),
        };
        Self::with(services, media_backend(), run_sheet, bus)
    }

    /// The panels on these services and this decoder.
    pub fn with(
        services: Services,
        media: Arc<dyn MediaBackend>,
        run_sheet: Option<Arc<RunSheet>>,
        bus: Option<Subscription<Event>>,
    ) -> Self {
        let monitors = Arc::new(LoudnessMonitors::new(services.clone()));
        Self {
            preview: PreviewPanel::new(services.clone(), media.clone()),
            live: LivePanel::new(services.clone(), media),
            levels: AudioLevelsPanel::new(services.clone(), monitors.clone()),
            monitors,
            presenter: None,
            run_sheet,
            services,
            bus,
            rundown_key: None,
            rundown_command: None,
            #[cfg(feature = "webview")]
            template_view_tried: false,
        }
    }

    /// One frame: the bus's events, the rundown's selection, and the meters
    /// and loudness, which go on measuring while no panel shows them.
    pub fn pump(&mut self, rundown: &CoreRundownVm) {
        let events = self
            .bus
            .as_mut()
            .map(Subscription::drain)
            .unwrap_or_default();
        for event in events {
            self.on_event(event);
        }
        self.follow_rundown(rundown);
        self.levels.pump();
        self.monitors.poll(svc::now_ms());
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::LibraryItemSelected(e) => {
                let model = e.model.map(|m| {
                    let m = m.0.lock().unwrap_or_else(|p| p.into_inner());
                    LibraryItem {
                        name: m.name.clone(),
                        kind: m.r#type.clone(),
                        device_name: m.device_name.clone(),
                    }
                });
                self.preview.library_item_selected(model);
            }
            Event::TargetChanged(e) => self.preview.target_changed(&e.target),
            Event::DisconnectStream => self.live.disconnect_stream(),
            Event::CloseApplication(_) => self.live.close_application(),
            // Ignored: the Preview, Live and Levels panels hear only the above.
            Event::CurrentItemChanged(_)
            | Event::DurationChanged(_)
            | Event::RemoveItemFromAutoPlayQueue(_)
            | Event::ClearCurrentPlayingItem(_)
            | Event::ExecutePlayoutCommand(_)
            | Event::DeleteRundown(_)
            | Event::ReloadRundown(_)
            | Event::OpenRundown(_)
            | Event::OpenRundownMenu(_)
            | Event::OpenRundownFromUrl(_)
            | Event::AddTemplateData(_)
            | Event::SaveRundown(_)
            | Event::OscOutputChanged(_)
            | Event::CloseRundown(_)
            | Event::ActiveRundownChanged(_)
            | Event::RundownItemSelected(_)
            | Event::Statusbar(_)
            | Event::NewRundown(_)
            | Event::NewRundownMenu(_)
            | Event::OpenRundownFromUrlMenu(_)
            | Event::DataChanged(_)
            | Event::MediaChanged(_)
            | Event::TemplateChanged(_)
            | Event::AllowRemoteTriggeringMenu(_)
            | Event::ImportPreset(_)
            | Event::ExportPreset(_)
            | Event::EmptyRundown(_)
            | Event::PresetChanged(_)
            | Event::RefreshLibrary(_)
            | Event::AutoRefreshLibrary(_)
            | Event::Preview(_)
            | Event::ChannelChanged(_)
            | Event::VideolayerChanged(_)
            | Event::LabelChanged(_)
            | Event::DeviceChanged(_)
            | Event::SaveAsPreset(_)
            | Event::AddPresetItem(_)
            | Event::AddRundownItem(_)
            | Event::CompactView(_)
            | Event::ExecuteRundownItem(_)
            | Event::AllowRemoteTriggering(_)
            | Event::LockRundown(_)
            | Event::AutoPlayRundownItem(_)
            | Event::AutoPlayChanged(_)
            | Event::AutoPlayNextRundownItem(_)
            | Event::ShowAddTemplateDataDialog(_)
            | Event::MarkItemAsUsed(_)
            | Event::MarkItemAsUnused(_)
            | Event::MarkAllItemsAsUsed(_)
            | Event::MarkAllItemsAsUnused(_)
            | Event::CopyItemProperties(_)
            | Event::PasteItemProperties(_)
            | Event::LibraryFilterChanged(_)
            | Event::ExportPresetMenu(_)
            | Event::SaveAsPresetMenu(_)
            | Event::ToggleFullscreen(_)
            | Event::SaveMenu(_)
            | Event::SaveAsMenu(_)
            | Event::RepositoryRundown(_)
            | Event::InsertRepositoryChanges(_)
            | Event::ReloadRundownMenu(_)
            | Event::ShowAddHttpGetDataDialog(_)
            | Event::ShowAddHttpPostDataDialog(_)
            | Event::BankAssignmentChanged(_)
            | Event::AssignBank(_)
            | Event::PlaybackProgress(_)
            | Event::ChannelActivity(_)
            | Event::AutoLoopCountdown(_)
            | Event::ClearDelayedCommands
            | Event::RundownGoTo { .. }
            | Event::MuteAudio { .. }
            | Event::PlayoutAction { .. }
            | Event::ChannelCleared { .. }
            | Event::StopAllAutoLoops
            | Event::RundownStructureChanged
            | Event::RundownItemFired { .. }
            | Event::RundownItemStopped { .. }
            | Event::PreviewModeChanged { .. }
            | Event::PreviewModifierHeld { .. }
            | Event::AutostepModeChanged { .. }
            | Event::BigBoldModeChanged { .. }
            | Event::GatewayExitsChanged { .. }
            | Event::UndoLimitChanged { .. }
            | Event::UnitSettingsChanged
            | Event::RebuildLayout => {}
        }
    }

    /// `CloseApplicationEvent`, as the window closes: the Live panel stops
    /// its stream (the server is told to remove the stream consumer) and lets
    /// its decoder go. Called straight from the quit, as Qt's direct
    /// connection runs it inside `closeEvent`.
    pub fn close_application(&mut self) {
        self.live.close_application();
    }

    /// `rundownItemSelected`: the rundown's current item, when it changed.
    pub fn follow_rundown(&mut self, rundown: &CoreRundownVm) {
        let selection = rundown_selection(rundown);
        let key = selection.as_ref().map(|(key, ..)| *key);
        if key == self.rundown_key {
            return;
        }
        self.rundown_key = key;
        match selection {
            Some((_, model, command)) => {
                self.preview
                    .rundown_item_selected(Some(model), Some(&command));
                self.rundown_command = Some(command);
            }
            // The original keeps showing the last selection when the rundown
            // empties; only a new selection replaces it.
            None => self.rundown_command = None,
        }
    }

    /// Other > Disconnect Stream: `fireDisconnectStreamEvent()`.
    pub fn disconnect_stream(&mut self, client: Option<&crate::services::Services>) {
        match client {
            Some(client) => client.core.events.fire(Event::DisconnectStream),
            None => self.live.disconnect_stream(),
        }
    }

    /// Rundown > Presenter View On A Channel...: the dialog is opened once
    /// and raised when asked again.
    pub fn open_presenter_view(&mut self) {
        if self.presenter.is_none() {
            self.presenter = Some(PresenterOutputDialog::new(self.services.clone()));
        }
    }

    /// The Presenter View dialog and the Live panel's own window.
    pub fn windows(&mut self, ctx: &egui::Context) {
        if let Some(dialog) = &mut self.presenter {
            if !dialog.show(ctx) {
                self.presenter = None;
            }
        }
    }

    /// Gives the Preview panel the system web view for HTML templates and
    /// OGraf graphics, the first time the window can make one.
    #[cfg(feature = "webview")]
    pub fn attach_template_view(&mut self, window: &impl raw_window_handle::HasWindowHandle) {
        if self.template_view_tried {
            return;
        }
        self.template_view_tried = true;
        use caspar_preview::preview::template_view as web;
        // WebView2's profile goes with the client's other files in
        // ~/.CasparCG/Client, not beside the exe (often not writable).
        let data_folder = cfg!(windows).then(|| {
            caspar_core::client::client_directory(&caspar_core::client::home_dir()).join("WebView2")
        });
        match web::WryTemplateView::new(window, data_folder) {
            Ok(view) => {
                match web::web_view_version() {
                    Ok(version) => log::info!("Web view for template previews: {version}"),
                    Err(error) => {
                        log::info!("Web view for template previews, version unknown: {error}")
                    }
                }
                self.preview.set_template_view(Box::new(view));
            }
            // As the original without WebEngine: template and OGraf previews
            // say why, everything else works (work item 148).
            Err(error) => {
                log::warn!("No web view for template previews: {error}");
                self.preview
                    .set_template_view_unavailable(web::unavailable_reason());
            }
        }
    }

    /// Whether a panel is collapsed.
    pub fn is_collapsed(&self, kind: PanelKind) -> bool {
        match kind {
            PanelKind::Preview => self.preview.is_collapsed(),
            PanelKind::Live => self.live.is_collapsed(),
            PanelKind::AudioLevels => self.levels.is_collapsed(),
            PanelKind::Library
            | PanelKind::Duration
            | PanelKind::ServerStatus
            | PanelKind::Activity
            | PanelKind::TriggerBanks
            | PanelKind::Ndi
            | PanelKind::Performance
            | PanelKind::HttpLog
            | PanelKind::Sheets
            | PanelKind::Shotbox
            | PanelKind::SimpleInspector
            | PanelKind::Inspector
            | PanelKind::StatusBar
            | PanelKind::Clock => false,
        }
    }

    /// Draws one of the three panels. True when its expand/collapse changed,
    /// which the shell's layout follows.
    pub fn ui(&mut self, kind: PanelKind, ui: &mut egui::Ui) -> bool {
        let before = self.is_collapsed(kind);
        match kind {
            PanelKind::Preview => self.preview.ui(ui),
            PanelKind::Live => self.live.ui(ui),
            PanelKind::AudioLevels => self.levels.ui(ui),
            PanelKind::Library
            | PanelKind::Duration
            | PanelKind::ServerStatus
            | PanelKind::Activity
            | PanelKind::TriggerBanks
            | PanelKind::Ndi
            | PanelKind::Performance
            | PanelKind::HttpLog
            | PanelKind::Sheets
            | PanelKind::Shotbox
            | PanelKind::SimpleInspector
            | PanelKind::Inspector
            | PanelKind::StatusBar
            | PanelKind::Clock => return false,
        }
        self.is_collapsed(kind) != before
    }
}

// ---- menu commands ---------------------------------------------------------

/// The commands this module runs.
pub const COMMANDS: [Command; 2] = [Command::PresenterViewOnChannel, Command::DisconnectStream];

/// Runs `command` if it is one of [`COMMANDS`] and takes it off
/// `shell.queued`. Returns whether it ran.
#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "menu commands: each part of the window handles its own; the menu sweep test (menu_hotkey_sweep) checks every command has a handler"
)]
pub fn run(
    command: Command,
    shell: &mut Shell,
    hosted: &mut HostedPanels,
    client: Option<&crate::services::Services>,
) -> bool {
    if !COMMANDS.contains(&command) {
        return false;
    }
    if shell.queued.last() == Some(&command) {
        shell.queued.pop();
    }
    match command {
        Command::PresenterViewOnChannel => hosted.media.open_presenter_view(),
        Command::DisconnectStream => hosted.media.disconnect_stream(client),
        _ => unreachable!("COMMANDS lists every command handled above"),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_preview::services::{OgrafLibrary, OscHub, RunSheetServer, Settings};

    fn mock_panels() -> MediaPanels {
        let config = Config::schema_defaults();
        MediaPanels::with(
            mock_services(&config, false),
            Arc::new(MockMedia::new()),
            None,
            None,
        )
    }

    #[test]
    fn a_template_row_gives_the_preview_its_data() {
        let mut command = caspar_rundown::file::new_item("TEMPLATE").unwrap().command;
        let caspar_commands::Command::Template(t) = &mut command else {
            panic!("not a template");
        };
        t.set_template_name("lower-third");
        t.set_send_as_json(true);
        t.set_template_data_models(vec![
            caspar_commands::KeyValueModel::new("f0", "Name"),
            caspar_commands::KeyValueModel::new("f1", "Title"),
        ]);
        let data = template_data(&command).unwrap();
        assert_eq!(data.template_name, "lower-third");
        assert!(data.send_as_json);
        assert_eq!(
            data.fields,
            vec![("f0".into(), "Name".into()), ("f1".into(), "Title".into())]
        );
        let still = caspar_rundown::file::new_item("STILL").unwrap().command;
        assert_eq!(template_data(&still), None);
    }

    #[test]
    fn without_a_database_the_settings_are_the_configuration() {
        let mut config = Config::schema_defaults();
        config.set("PreviewLegacyMode", "false");
        let services = mock_services(&config, true);
        assert_eq!(services.settings.get("PreviewLegacyMode"), "false");
        assert_eq!(services.settings.get("Theme"), config.get("Theme"));
        assert!(services.safe_start);
    }

    #[test]
    fn the_menu_commands_run_here() {
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut hosted = HostedPanels::new(&Config::schema_defaults(), None, false);
        shell.queued.push(Command::PresenterViewOnChannel);
        assert!(run(
            Command::PresenterViewOnChannel,
            &mut shell,
            &mut hosted,
            None
        ));
        assert!(hosted.media.presenter.is_some());
        assert!(shell.queued.is_empty());
        assert!(run(
            Command::DisconnectStream,
            &mut shell,
            &mut hosted,
            None
        ));
        assert!(hosted.media.live.connection().is_none());
        assert!(!run(Command::RefreshLibrary, &mut shell, &mut hosted, None));
    }

    #[test]
    fn the_rundowns_current_item_is_previewed_once() {
        let mut panels = mock_panels();
        let rundown = CoreRundownVm::demo();
        panels.follow_rundown(&rundown);
        let first = panels.rundown_key;
        assert!(first.is_some(), "the demo rundown has a current item");
        assert!(panels.preview.selection_pending());
        // Unchanged: not selected again (which would restart a playing clip).
        panels.follow_rundown(&rundown);
        assert_eq!(panels.rundown_key, first);
        assert!(panels.rundown_command.is_some());
    }

    #[test]
    fn a_casparcg_config_is_read_without_its_comments() {
        let root = parse_server_config(
            "<?xml version=\"1.0\"?>\n<!-- top -->\n<configuration>\n  <!-- note -->\n  \
             <channels><channel><video-mode>1080i5000</video-mode></channel></channels>\n  \
             <amcp><media-server><port>8000</port></media-server></amcp>\n</configuration>\n",
        )
        .expect("parses");
        assert_eq!(root.name, "configuration");
        assert_eq!(root.children.len(), 2);
        assert_eq!(root.value("channels/channel/video-mode"), "1080i5000");
        assert_eq!(root.value("amcp/media-server/port"), "8000");
        assert!(parse_server_config("<configuration>").is_none());
    }

    #[test]
    fn osc_from_the_registry_reaches_the_subscription() {
        let registry = Arc::new(OscSubscriptionRegistry::new());
        let hub = RegistryOsc(registry.clone());
        let mut subscription = hub.subscribe("10.0.0.1/channel/1/mixer/audio/volume");
        registry.dispatch(
            "10.0.0.1/channel/1/mixer/audio/volume",
            &[
                caspar_osc::OscValue::Int(5),
                caspar_osc::OscValue::LongLong(7),
            ],
        );
        assert_eq!(
            subscription.poll(),
            vec![vec![OscValue::Int(5), OscValue::Long(7)]]
        );
        drop(subscription);
        assert_eq!(
            registry.subscriber_count("10.0.0.1/channel/1/mixer/audio/volume"),
            0
        );
    }

    #[test]
    fn the_run_sheet_reads_its_settings_and_reaches_an_attached_server() {
        let settings: Arc<dyn Settings> = Arc::new(svc::mock::MockSettings::default());
        let sheet = RunSheet::new(settings.clone());
        assert!(!sheet.is_enabled());
        assert_eq!(sheet.configured_port(), 3000);
        settings.set("SheetsHostCachePort", "70000");
        assert_eq!(sheet.configured_port(), 3000);
        settings.set("SheetsHostCachePort", "3100");
        assert_eq!(sheet.configured_port(), 3100);
        sheet.set_enabled(true);
        assert_eq!(settings.get("LiveRunSheet"), "true");
        sheet.start();
        assert!(!sheet.is_running());
        let running = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (r1, r2) = (running.clone(), running.clone());
        sheet.attach(RunSheetLink {
            is_running: Box::new(move || r1.load(Ordering::SeqCst)),
            start: Box::new(move || r2.store(true, Ordering::SeqCst)),
        });
        sheet.start();
        assert!(sheet.is_running());
    }

    #[test]
    fn an_ograf_manifest_is_found_and_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("lower")).unwrap();
        std::fs::write(
            dir.path().join("lower/lower.ograf.json"),
            r#"{"$schema":"https://ograf.ebu.io/v1/specification/json-schemas/graphics/schema.json",
               "id":"lower","name":"Lower","main":"lower.mjs","stepCount":2,
               "schema":{"type":"object","properties":{"title":{"type":"string","default":"Hi"}}}}"#,
        )
        .unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let path = Ograf.find_manifest(&root, "lower");
        assert!(path.ends_with("lower.ograf.json"), "{path}");
        let manifest = Ograf.load(&path).expect("readable");
        assert!(manifest.valid, "{}", manifest.error);
        assert_eq!(manifest.main, "lower.mjs");
        assert_eq!(manifest.step_count, 2);
        assert_eq!(manifest.default_data_json, r#"{"title":"Hi"}"#);
        assert!(Ograf.load(&format!("{root}/missing.ograf.json")).is_none());
        assert_eq!(Ograf.find_manifest(&root, "nothing"), "");
    }

    /// With a database the panels run on the client: its settings, servers
    /// and bus.
    #[test]
    fn with_a_database_the_panels_run_on_the_client() {
        let client = crate::services::Services::start(&caspar_core::client::DatabaseSource::Memory)
            .expect("database");
        // A new database on Windows starts with the server "Localhost".
        for seeded in client.core.database.get_devices() {
            client.core.database.delete_device(seeded.id);
        }
        client.core.devices.refresh();
        let mut panels = MediaPanels::new(&Config::schema_defaults(), Some(&client), false);
        panels.services.settings.set("StreamQuality", "3");
        assert_eq!(
            client
                .core
                .database
                .get_configuration_by_name("StreamQuality")
                .value,
            "3"
        );
        assert!(panels.services.devices.models().is_empty());
        assert!(!panels.services.devices.has_device("Nowhere"));
        assert_eq!(panels.services.devices.local_address("Nowhere"), "");
        // Disconnect Stream goes over the bus and back to the Live panel.
        panels.disconnect_stream(Some(&client));
        panels.pump(&CoreRundownVm::default());
        assert!(panels.live.connection().is_none());
    }
}
