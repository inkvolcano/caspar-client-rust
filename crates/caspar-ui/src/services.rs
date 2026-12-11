//! The running client behind the window: the database, the event bus, the
//! servers and the library ([`caspar_core::ClientCore`]), and the Settings
//! dialog over them.
//!
//! The window holds one of these when it was started with a database (the
//! binary always does; examples and screenshots run without one, and then
//! show no servers, Library entries or recent rundowns). Panels read the servers from here: [`Services::servers`],
//! [`Services::connect`] and [`Services::disconnect`].

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use caspar_common::os_window::OsWindow;
use caspar_core::client::{home_dir, open_database_in, DatabaseSource};
use caspar_core::events::Event;
use caspar_core::{ClientCore, ServerState, Subscription};
use caspar_panel_settings::host::SettingsServices;
use caspar_panel_settings::rules::{CommonLayoutRules, CommonPanels};
use caspar_panel_settings::settings_dialog::{Env, Outcome, SettingsDialog};
use eframe::egui;

use crate::gpi::ShellGpi;
use crate::remote::RemoteTriggers;
use crate::server_status_feed::ServerStatusFeed;
use crate::settings_host::{CoreServices, DbBackend};
use crate::settings_services::appearance::AppearanceChanges;
use crate::settings_services::relay::RelayService;
use crate::settings_services::sheets::SheetsServices;
use crate::settings_services::templates::TemplateServices;
use caspar_core::GpiUpdate;

/// What the window has to act on, from the core's event bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowEvent {
    /// `StatusbarEvent`: text, milliseconds (0 stays), error.
    Status(String, i32, bool),
    /// `RebuildLayoutEvent`.
    RebuildLayout,
    /// A menu entry switched on or off by one of `MainWindow`'s slots
    /// ([`crate::host::main_menu::changes_for`]).
    MenuEnabled(crate::menu::Command, bool),
    /// `undoLimitChanged(int)`: Settings > Undo history limit was changed
    /// ([`crate::host::undo::set_limit`]).
    UndoLimit(i32),
    /// `unitSettingsChanged`: the rundown's delay and duration labels again.
    UnitSettingsChanged,
}

/// The running client and what the window needs of it.
pub struct Services {
    /// The client core.
    pub core: ClientCore,
    window_events: Subscription<Event>,
    backend: DbBackend,
    settings_services: CoreServices,
    rules: CommonLayoutRules,
    panels: CommonPanels,
    settings: Option<SettingsDialog>,
    /// The `/control/...` OSC subscriptions of the open rundowns.
    remote: RemoteTriggers,
    /// The GPI box (`GpiManager`), when the core has a runtime.
    gpi: Option<ShellGpi>,
    /// What the box reported on the last [`Services::pump`]: GPI pulses for
    /// the open rundowns ([`ShellGpi::deliver`]) and connection changes for
    /// the GPI icons. Kept for one frame only.
    gpi_updates: Vec<GpiUpdate>,
    /// What the Server Status panel hears from the servers.
    pub server_status: ServerStatusFeed,
}

impl Services {
    /// `loadDatabase`, `DatabaseManager::initialize` and the managers, then
    /// `LibraryManager::initialize` and `DeviceManager::initialize`: servers
    /// start connecting. [`Services::open`] and [`Services::start_servers`]
    /// in one.
    pub fn start(source: &DatabaseSource) -> Result<Self, String> {
        let mut services = Self::open(source)?;
        services.start_servers();
        Ok(services)
    }

    /// `Main.cpp` up to the main window: `loadDatabase`,
    /// `DatabaseManager::initialize`, `EventManager` and `GpiManager`. No
    /// server connects and no OSC listener opens until
    /// [`Services::start_servers`], which `Main.cpp` does only after the
    /// window is built, the command line's rundown is open and the startup
    /// line is written. A rundown opened before then finds no servers
    /// (`No DeviceModel found for name: ...` in the log, as in the original).
    pub fn open(source: &DatabaseSource) -> Result<Self, String> {
        let database = open_database_in(&home_dir(), source)?;
        // The client's own logs kept this many days (Settings, 30 unless
        // set), and today's pruning done now that the number is known.
        let log_days = database.get_configuration_by_name("LogDays").value;
        caspar_log::set_keep_days(log_days.trim().parse().unwrap_or(0));
        let core = ClientCore::open(database).map_err(|e| e.to_string())?;
        let window_events = core.events.subscribe_where(|e| {
            matches!(
                e,
                Event::Statusbar(_)
                    | Event::RebuildLayout
                    | Event::UnitSettingsChanged
                    | Event::UndoLimitChanged { .. }
            ) || crate::host::main_menu::is_menu_event(e)
        });
        let backend = DbBackend::new(core.database.clone());
        let mut settings_services = CoreServices::with_templates(
            core.events.clone(),
            core.handle(),
            TemplateServices::new(core.database.clone(), core.handle()),
        );
        settings_services.relay = RelayService::new(core.database.clone(), core.handle());
        // One sheet cache, project registry and live run sheet for Settings
        // and the Sheets panel, as the original's singletons are.
        settings_services.sheets = SheetsServices::new(core.database.clone(), core.handle());
        settings_services.updates =
            crate::settings_services::updates::UpdateServices::on_database(core.database.clone());
        settings_services.misc =
            crate::settings_services::misc::MiscServices::for_database(core.database.clone());
        settings_services.misc.projects = settings_services.sheets.registry.clone();
        // The panel is built before any server connects, so it hears every
        // server's first signals.
        let server_status = ServerStatusFeed::new(&core.devices);
        // Main.cpp: GpiManager::getInstance().initialize(), after the
        // database and before the main window.
        let gpi = core
            .handle()
            .map(|runtime| ShellGpi::start(&runtime, core.database.clone()));
        settings_services.gpi = gpi.as_ref().map(ShellGpi::handle);
        Ok(Self {
            core,
            window_events,
            backend,
            settings_services,
            rules: CommonLayoutRules,
            panels: CommonPanels,
            settings: None,
            remote: RemoteTriggers::new(ClientCore::osc_registry().clone()),
            gpi,
            gpi_updates: Vec::new(),
            server_status,
        })
    }

    /// `Main.cpp` after `window.show()` and the startup line:
    /// `LibraryManager`, `DeviceManager`, `OscDeviceManager` and
    /// `OscWebSocketManager::initialize`. Servers start connecting. Later
    /// calls do nothing.
    pub fn start_servers(&mut self) {
        self.core.start();
    }

    /// The relay client the Settings dialog drives; the Sheets host polls
    /// with the same one.
    pub fn relay(&self) -> &RelayService {
        &self.settings_services.relay
    }

    /// The servers that have a connection, in the order Settings lists them.
    pub fn servers(&self) -> Vec<ServerState> {
        self.core.servers()
    }

    /// Connects to server `name`.
    pub fn connect(&self, name: &str) {
        self.core.connect(name);
    }

    /// Disconnects from server `name`.
    pub fn disconnect(&self, name: &str) {
        self.core.disconnect(name);
    }

    /// The core's part of the quit ([`crate::shutdown`]): the managers
    /// uninitialized in `Main.cpp`'s order. Stages that are not the core's
    /// do nothing here.
    pub fn shutdown_stage(&mut self, stage: crate::shutdown::Stage) {
        use crate::shutdown::Stage;
        match stage {
            Stage::Events => self.core.events.uninitialize(),
            // The database closes when the last handle goes, after the
            // managers that still hold it.
            Stage::Database => {}
            Stage::SheetCache => self.settings_services.sheets.resolver.stop(),
            Stage::Gpi => {
                // The worker ends, and the port closes, once no handle to
                // it is left.
                self.settings_services.gpi = None;
                self.gpi = None;
            }
            // Both OSC managers go together: the WebSocket one first.
            Stage::OscWebSocket => self.core.shutdown_osc(),
            Stage::Devices => self.core.shutdown_devices(),
            Stage::Library => self.core.shutdown_library(),
            // Ignored: the window's own stages (see shutdown.rs).
            Stage::CloseApplication
            | Stage::Markers
            | Stage::Relay
            | Stage::OscDevices
            | Stage::Children => {}
        }
    }

    /// Once a frame, before anything reads from here. Work that has to happen
    /// on the window's thread goes here.
    pub fn pump(&mut self) {
        self.gpi_updates.clear();
        if let Some(gpi) = self.gpi.as_mut() {
            // SettingsDialog::gpiBindingChanged -> RundownWidget::gpiBindingChanged.
            for (port, action) in self.settings_services.gpi_bindings.drain(..) {
                gpi.binding_changed(port, action);
            }
            self.gpi_updates = gpi.pump();
        }
    }

    /// The GPI box, when the client runs one: `is_connected` for the GPI
    /// icons, `execute_output` / `poll_outputs` for GPI Output items.
    pub fn gpi(&mut self) -> Option<&mut ShellGpi> {
        self.gpi.as_mut()
    }

    /// Puts `gpi` in place of the GPI box, for tests that pulse a fake GPI
    /// box through the window.
    #[doc(hidden)]
    pub fn replace_gpi(&mut self, gpi: ShellGpi) {
        self.settings_services.gpi = Some(gpi.handle());
        self.gpi = Some(gpi);
    }

    /// The GPI box's handle, to pulse a GPO from a GPI Output item.
    pub fn gpi_handle(&self) -> Option<caspar_core::GpiHandle> {
        self.gpi.as_ref().map(ShellGpi::handle)
    }

    /// What the GPI box reported on this frame's [`pump`](Self::pump).
    pub fn gpi_updates(&self) -> &[GpiUpdate] {
        &self.gpi_updates
    }

    /// Remote triggering over OSC for the open rundowns: once a frame,
    /// `sync` them, then `deliver` each message `take` returns
    /// (`crate::remote`).
    pub fn remote_triggers(&mut self) -> &mut RemoteTriggers {
        &mut self.remote
    }

    /// What arrived for the window since the last frame.
    pub fn window_events(&mut self) -> Vec<WindowEvent> {
        self.window_events
            .drain()
            .into_iter()
            .flat_map(|event| match event {
                Event::Statusbar(s) => vec![WindowEvent::Status(s.message, s.timeout, s.is_error)],
                Event::RebuildLayout => vec![WindowEvent::RebuildLayout],
                Event::UndoLimitChanged { limit } => vec![WindowEvent::UndoLimit(limit)],
                Event::UnitSettingsChanged => vec![WindowEvent::UnitSettingsChanged],
                // Passed on: the menu enabling events come out as menu changes;
                // the rest change no menu (`changes_for` names them).
                other @ Event::CurrentItemChanged(_)
                | other @ Event::DurationChanged(_)
                | other @ Event::RemoveItemFromAutoPlayQueue(_)
                | other @ Event::ClearCurrentPlayingItem(_)
                | other @ Event::ExecutePlayoutCommand(_)
                | other @ Event::DeleteRundown(_)
                | other @ Event::ReloadRundown(_)
                | other @ Event::OpenRundown(_)
                | other @ Event::OpenRundownMenu(_)
                | other @ Event::OpenRundownFromUrl(_)
                | other @ Event::AddTemplateData(_)
                | other @ Event::SaveRundown(_)
                | other @ Event::OscOutputChanged(_)
                | other @ Event::CloseRundown(_)
                | other @ Event::ActiveRundownChanged(_)
                | other @ Event::RundownItemSelected(_)
                | other @ Event::LibraryItemSelected(_)
                | other @ Event::NewRundown(_)
                | other @ Event::NewRundownMenu(_)
                | other @ Event::OpenRundownFromUrlMenu(_)
                | other @ Event::DataChanged(_)
                | other @ Event::MediaChanged(_)
                | other @ Event::TemplateChanged(_)
                | other @ Event::AllowRemoteTriggeringMenu(_)
                | other @ Event::ImportPreset(_)
                | other @ Event::ExportPreset(_)
                | other @ Event::EmptyRundown(_)
                | other @ Event::PresetChanged(_)
                | other @ Event::RefreshLibrary(_)
                | other @ Event::AutoRefreshLibrary(_)
                | other @ Event::Preview(_)
                | other @ Event::ChannelChanged(_)
                | other @ Event::VideolayerChanged(_)
                | other @ Event::LabelChanged(_)
                | other @ Event::TargetChanged(_)
                | other @ Event::DeviceChanged(_)
                | other @ Event::SaveAsPreset(_)
                | other @ Event::AddPresetItem(_)
                | other @ Event::AddRundownItem(_)
                | other @ Event::CompactView(_)
                | other @ Event::ExecuteRundownItem(_)
                | other @ Event::AllowRemoteTriggering(_)
                | other @ Event::LockRundown(_)
                | other @ Event::AutoPlayRundownItem(_)
                | other @ Event::AutoPlayChanged(_)
                | other @ Event::AutoPlayNextRundownItem(_)
                | other @ Event::ShowAddTemplateDataDialog(_)
                | other @ Event::MarkItemAsUsed(_)
                | other @ Event::MarkItemAsUnused(_)
                | other @ Event::MarkAllItemsAsUsed(_)
                | other @ Event::MarkAllItemsAsUnused(_)
                | other @ Event::CloseApplication(_)
                | other @ Event::CopyItemProperties(_)
                | other @ Event::PasteItemProperties(_)
                | other @ Event::LibraryFilterChanged(_)
                | other @ Event::ExportPresetMenu(_)
                | other @ Event::SaveAsPresetMenu(_)
                | other @ Event::ToggleFullscreen(_)
                | other @ Event::SaveMenu(_)
                | other @ Event::SaveAsMenu(_)
                | other @ Event::RepositoryRundown(_)
                | other @ Event::InsertRepositoryChanges(_)
                | other @ Event::ReloadRundownMenu(_)
                | other @ Event::ShowAddHttpGetDataDialog(_)
                | other @ Event::ShowAddHttpPostDataDialog(_)
                | other @ Event::BankAssignmentChanged(_)
                | other @ Event::AssignBank(_)
                | other @ Event::PlaybackProgress(_)
                | other @ Event::ChannelActivity(_)
                | other @ Event::AutoLoopCountdown(_)
                | other @ Event::ClearDelayedCommands
                | other @ Event::RundownGoTo { .. }
                | other @ Event::MuteAudio { .. }
                | other @ Event::DisconnectStream
                | other @ Event::PlayoutAction { .. }
                | other @ Event::ChannelCleared { .. }
                | other @ Event::StopAllAutoLoops
                | other @ Event::RundownStructureChanged
                | other @ Event::RundownItemFired { .. }
                | other @ Event::RundownItemStopped { .. }
                | other @ Event::PreviewModeChanged { .. }
                | other @ Event::PreviewModifierHeld { .. }
                | other @ Event::AutostepModeChanged { .. }
                | other @ Event::BigBoldModeChanged { .. }
                | other @ Event::GatewayExitsChanged { .. } => {
                    crate::host::main_menu::changes_for(&other)
                        .into_iter()
                        .map(|(command, on)| WindowEvent::MenuEnabled(command, on))
                        .collect()
                }
            })
            .collect()
    }

    /// The sheet cache, projects and live run sheet the Settings dialog
    /// acts on; the Sheets panel is built over the same ones.
    pub fn sheets(&self) -> &SheetsServices {
        &self.settings_services.sheets
    }

    /// Settings > `section` ("" for the first).
    pub fn open_settings(&mut self, section: &str) {
        let mut env = Env {
            backend: &mut self.backend,
            services: &mut self.settings_services,
            rules: &self.rules,
            panels: &self.panels,
        };
        self.settings = Some(SettingsDialog::open(&mut env, section));
    }

    /// Whether the Preview panel can render templates, which Settings shows
    /// (`PreviewWidget::templateRenderingAvailable`).
    pub fn set_template_rendering(&mut self, available: bool) {
        self.settings_services.misc.template_rendering = available;
    }

    /// Settings changed a hotkey since the last call (`hotkeyChanged()`).
    pub fn take_hotkeys_changed(&mut self) -> bool {
        self.settings_services.take_hotkeys_changed()
    }

    /// Settings > Check for Updates... was pressed since the last call.
    pub fn take_update_requested(&mut self) -> bool {
        self.settings_services.take_update_requested()
    }

    /// What Settings changed in the window's appearance since the last call
    /// ([`crate::settings_services::appearance::apply`] puts it in place).
    pub fn take_appearance_changes(&mut self) -> AppearanceChanges {
        self.settings_services.appearance.take()
    }

    /// The open Settings dialog and what it draws with, for tools that drive
    /// it or draw its child dialogs on their own (`tests/visual/settings`
    /// picks sections and parts, and draws the server and OSC output
    /// dialogs, over the real database and services).
    pub fn with_settings<R>(
        &mut self,
        f: impl FnOnce(&mut Env, Option<&mut SettingsDialog>) -> R,
    ) -> R {
        let mut env = Env {
            backend: &mut self.backend,
            services: &mut self.settings_services,
            rules: &self.rules,
            panels: &self.panels,
        };
        f(&mut env, self.settings.as_mut())
    }

    /// Whether the Settings dialog is open.
    pub fn settings_open(&self) -> bool {
        self.settings.is_some()
    }

    /// Draws Settings while it is open. `Some` with the outcome on the frame
    /// it closes.
    pub fn settings_ui(&mut self, ctx: &egui::Context) -> Option<Outcome> {
        let dialog = self.settings.as_mut()?;
        let mut env = Env {
            backend: &mut self.backend,
            services: &mut self.settings_services,
            rules: &self.rules,
            panels: &self.panels,
        };
        let mut open = true;
        let mut outcome = Outcome::Open;
        let r = OsWindow::new("Settings")
            // The original's `resize(1000, 740)` and `setMinimumSize(500, 400)`;
            // `exec()`ed.
            .behaviour(&caspar_common::dialog_behaviour::SETTINGS)
            .show(ctx, |ui| {
                outcome = dialog.ui(ui, &mut env);
            });
        open &= !r.close_requested;
        if !open && outcome == Outcome::Open {
            // The title bar's close: Qt's closeEvent is reject(), so the
            // edits are thrown away as Cancel does.
            outcome = dialog.cancel(&mut env);
        }
        if let Some(window) = &r.window {
            // Drawn inside the main window (no system windows): read as a
            // QDialog and keep the focus in it.
            crate::a11y::modal_dialog(ctx, window, "Settings", Some("Search settings"));
        }
        if self.settings_services.testing() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if outcome == Outcome::Open {
            return None;
        }
        self.settings = None;
        // No dialog is left to show a late answer in.
        self.settings_services.cancel_test();
        Some(outcome)
    }
}
