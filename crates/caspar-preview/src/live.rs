//! `Widgets/LiveWidget` and `Widgets/LiveDialog`: the Live panel.
//!
//! "Connect to" asks a server channel for an mpegts stream to this machine
//! (`ADD n STREAM udp://<client_ip_address>:port ...`) and plays what arrives:
//! small in the panel, or in a window of its own ("Window Mode"). The original
//! handed the port to libVLC; here a [`MediaBackend`] plays it (FFmpeg, see
//! the README).

// difference: preview/ffmpeg-child-process
// "Setting VLC_PLUGIN_PATH to: %s" (macOS, LiveWidget.cpp) is never written:
// there is no libVLC whose plugins need finding.

use crate::media::{AudioTrack, MediaBackend, StreamOptions, StreamPlayer};
use crate::services::{global, is_panel_collapsed, set_panel_collapsed, Services};
use crate::widgets::{self, VideoSurface};
use caspar_common::panel_tabs::{self, TabBar};
use caspar_common::stream_command;
use egui::Ui;
use std::sync::Arc;

/// The panel's name for `PanelHelper`.
pub const PANEL_ID: &str = "Live";

/// One entry of the "Connect to" menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamEntry {
    /// The menu text.
    pub label: String,
    /// The server's name.
    pub device_name: String,
    /// The channel.
    pub channel: i32,
    /// The key (alpha) stream rather than fill.
    pub key: bool,
}

/// `Widgets/LiveDialog`: the window the stream plays in in window mode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveDialog {
    application_fullscreen: bool,
    fullscreen: bool,
    hidden: bool,
}

impl LiveDialog {
    /// A hidden dialog.
    pub fn new() -> Self {
        Self {
            application_fullscreen: false,
            fullscreen: false,
            hidden: true,
        }
    }

    /// `toggleFullscreen`: the application went in or out of full screen.
    pub fn toggle_fullscreen(&mut self) {
        self.application_fullscreen = !self.application_fullscreen;
        self.fullscreen = !(!self.hidden && self.fullscreen);
    }

    /// `visible()`: show it, full screen when the application is.
    pub fn visible(&mut self) {
        self.fullscreen = self.application_fullscreen;
        self.hidden = false;
    }

    /// Hides the dialog.
    pub fn hide(&mut self) {
        self.hidden = true;
    }

    /// Whether the dialog is hidden.
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Whether the dialog is full screen.
    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen
    }
}

/// The Live panel: a server channel's stream, in the panel or a window (`LiveWidget`).
pub struct LivePanel {
    services: Services,
    media: Arc<dyn MediaBackend>,
    collapsed: bool,
    window_mode: bool,
    device_name: String,
    device_channel: Option<i32>,
    use_key: bool,
    stream_port: i32,
    muted: bool,

    dialog: LiveDialog,
    player: Option<Box<dyn StreamPlayer>>,
    /// The original makes its player on the first start and keeps it; stop
    /// does nothing before then.
    player_made: bool,
    audio_tracks: Vec<AudioTrack>,
    current_track: i32,
    surface: VideoSurface,
    /// Key events the Live window got while it had the keyboard, for the
    /// main window's application shortcuts ([`LivePanel::take_window_keys`]).
    window_keys: Vec<egui::Event>,
}

impl LivePanel {
    /// A panel over `services`, playing streams through `media`.
    pub fn new(services: Services, media: Arc<dyn MediaBackend>) -> Self {
        let collapsed = is_panel_collapsed(services.settings.as_ref(), PANEL_ID);
        let port = services.settings.get("StreamPort");
        let stream_port = if port.is_empty() {
            global::STREAM_DEFAULT_PORT
        } else {
            qtcompat::to_int(&port).unwrap_or(0)
        };
        Self {
            services,
            media,
            collapsed,
            window_mode: false,
            device_name: String::new(),
            device_channel: None,
            use_key: false,
            stream_port,
            muted: false,
            dialog: LiveDialog::new(),
            player: None,
            player_made: false,
            audio_tracks: Vec::new(),
            current_track: -1,
            surface: VideoSurface::default(),
            window_keys: Vec::new(),
        }
    }

    /// Whether the panel is collapsed.
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }
    /// Whether the stream plays in a window rather than the panel.
    pub fn window_mode(&self) -> bool {
        self.window_mode
    }
    /// Whether the sound is muted.
    pub fn is_muted(&self) -> bool {
        self.muted
    }
    /// The UDP port the stream arrives on.
    pub fn stream_port(&self) -> i32 {
        self.stream_port
    }
    /// The window the stream plays in in window mode.
    pub fn dialog(&self) -> &LiveDialog {
        &self.dialog
    }
    /// The server and channel connected to, if any.
    pub fn connection(&self) -> Option<(&str, i32, bool)> {
        self.device_channel
            .map(|channel| (self.device_name.as_str(), channel, self.use_key))
    }
    /// Whether pictures are arriving.
    pub fn is_playing(&self) -> bool {
        self.player.as_ref().is_some_and(|p| p.is_playing())
    }
    /// Why nothing plays, when the stream could not be opened.
    pub fn error(&self) -> Option<String> {
        self.player.as_ref().and_then(|p| p.error())
    }

    /// The height the panel asks for: 25 collapsed, 188 otherwise.
    pub fn height(&self) -> f32 {
        if self.collapsed {
            global::COMPACT_LIVE_HEIGHT
        } else {
            global::DEFAULT_LIVE_HEIGHT
        }
    }

    /// `setupStreamMenu`: fill and key of every channel of every server.
    pub fn stream_entries(&self) -> Vec<StreamEntry> {
        let mut entries = Vec::new();
        for model in self.services.devices.models() {
            for i in 0..model.channels {
                for key in [false, true] {
                    entries.push(StreamEntry {
                        label: format!(
                            "Device: {}, Channel: {} ({})",
                            model.name,
                            i + 1,
                            if key { "Key" } else { "Fill" }
                        ),
                        device_name: model.name.clone(),
                        channel: i + 1,
                        key,
                    });
                }
            }
        }
        entries
    }

    /// `streamMenuActionTriggered`.
    pub fn connect(&mut self, entry: &StreamEntry) {
        self.stop_stream();
        self.use_key = entry.key;
        self.device_name = entry.device_name.clone();
        self.device_channel = Some(entry.channel);
        self.start_stream();
    }

    /// `disconnectStream`: the menu's Disconnect, and the application's
    /// `disconnectStream` event.
    pub fn disconnect_stream(&mut self) {
        self.stop_stream();
        self.device_name.clear();
        self.device_channel = None;
    }

    fn start_stream(&mut self) {
        let Some(channel) = self.device_channel else {
            return;
        };
        if self.device_name.is_empty() {
            return;
        }
        let settings = &self.services.settings;
        let options = StreamOptions {
            port: self.stream_port,
            log_level: settings.get("LogLevel"),
            network_cache_ms: settings.get("NetworkCache"),
            no_audio: settings.get("DisableAudioInStream") == "true",
            muted: self.muted,
            height_hint: if self.window_mode {
                0
            } else {
                global::STREAM_COMPACT_HEIGHT as u32
            },
        };
        // Listening first, then asking: nothing of the stream's start is lost.
        self.player = Some(self.media.open_stream(&options));
        self.player_made = true;

        if self.services.devices.has_device(&self.device_name)
            && self.services.devices.is_connected(&self.device_name)
        {
            let quality = qtcompat::to_int(&settings.get("StreamQuality")).unwrap_or(0);
            // Empty means the built-in parameters.
            let parameters = settings.get("StreamParameters");
            let (width, height) = if self.window_mode {
                (0, 0)
            } else {
                (global::STREAM_COMPACT_WIDTH, global::STREAM_COMPACT_HEIGHT)
            };
            let command = stream_command::build_add(
                channel,
                self.stream_port,
                &stream_command::parameters_for(&parameters, quality, self.use_key, width, height),
            );
            self.services
                .devices
                .send_command(&self.device_name, &command);
        }
    }

    fn stop_stream(&mut self) {
        if !self.player_made {
            return;
        }
        let Some(channel) = self.device_channel else {
            return;
        };
        if self.device_name.is_empty() {
            return;
        }
        if let Some(mut player) = self.player.take() {
            player.stop();
        }
        self.surface.clear();
        if self.services.devices.has_device(&self.device_name)
            && self.services.devices.is_connected(&self.device_name)
        {
            self.services.devices.send_command(
                &self.device_name,
                &stream_command::build_remove(channel, self.stream_port),
            );
        }
    }

    /// `muteAudio`.
    pub fn mute_audio(&mut self, mute: bool) {
        self.muted = mute;
        if let Some(player) = self.player.as_mut() {
            player.set_mute(mute);
        }
    }

    /// `setupAudioTrackMenu`: the tracks as the menu lists them. Read again
    /// only while the stream plays; otherwise the last list stays.
    pub fn audio_track_entries(&mut self) -> Vec<(AudioTrack, bool)> {
        if let Some(player) = self.player.as_ref().filter(|p| p.is_playing()) {
            self.audio_tracks = player.audio_tracks();
            self.current_track = player.audio_track();
        }
        self.audio_tracks
            .iter()
            .map(|t| (t.clone(), t.id == self.current_track))
            .collect()
    }

    /// `audioMenuActionTriggered`.
    pub fn select_audio_track(&mut self, id: i32) {
        if let Some(player) = self.player.as_mut() {
            player.set_audio_track(id);
        }
    }

    /// `toggleWindowMode`: also what closing the Live window does. The stream
    /// is asked for again, at the channel's own size for the window and
    /// 288x162 for the panel.
    pub fn toggle_window_mode(&mut self) {
        self.stop_stream();
        if self.window_mode {
            self.dialog.hide();
        } else {
            self.dialog.visible();
        }
        self.window_mode = !self.window_mode;
        self.start_stream();
    }

    /// `ToggleFullscreenEvent`, passed on to the Live window.
    pub fn toggle_fullscreen(&mut self) {
        self.dialog.toggle_fullscreen();
    }

    /// `toggleExpandCollapse`.
    pub fn toggle_expand_collapse(&mut self) {
        self.collapsed = !self.collapsed;
        set_panel_collapsed(self.services.settings.as_ref(), PANEL_ID, self.collapsed);
    }

    /// `closeApplication`: tell the server to stop sending and let go of the
    /// player.
    pub fn close_application(&mut self) {
        self.stop_stream();
        self.player = None;
        self.player_made = false;
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut Ui) {
        if let Some(frame) = self.player.as_mut().and_then(|p| p.take_frame()) {
            self.surface.set_frame(ui.ctx(), &frame, "caspar-live");
        }

        self.header(ui);

        if self.window_mode {
            self.dialog_window(ui.ctx());
        }
        if self.collapsed {
            return;
        }

        // `labelLiveSmall` on the tab page: VLC draws the stream into it; until
        // it does, and while the stream goes to the Live window, it shows its
        // style sheet's `StreamNotAvailableSmall.png`, centred.
        let rect = panel_tabs::pane(ui);
        if !self.window_mode && (self.player.is_some() || self.surface.has_picture()) {
            self.surface.paint(ui, rect);
        } else {
            widgets::stream_not_available(ui, rect);
        }
        if let Some(error) = self.error() {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                error,
                egui::FontId::proportional(11.0),
                widgets::rgb(150, 150, 150),
            );
        }
        if self.player.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(10));
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        enum Picked {
            Connect(StreamEntry),
            Disconnect,
            Track(i32),
            Mute(bool),
            WindowMode,
            ExpandCollapse,
        }
        let mut picked = None;
        let entries = self.stream_entries();
        let tracks = self.audio_track_entries();
        let (muted, window_mode, collapsed) = (self.muted, self.window_mode, self.collapsed);

        // `#tabWidgetLive QTabBar::tab` is transparent, selected or not.
        TabBar::new(&["Live".to_string()], 0)
            .plain_selected()
            .live_button()
            .show(ui, |ui| {
                caspar_common::panel_layout_menu::ui::entries(ui, "Live");
                caspar_common::menu::menu_button(ui, "Connect to", |ui| {
                    for entry in &entries {
                        if caspar_common::menu::entry(ui, &entry.label).clicked() {
                            picked = Some(Picked::Connect(entry.clone()));
                            ui.close();
                        }
                    }
                    caspar_common::menu::separator(ui);
                    if caspar_common::menu::entry(ui, "Disconnect").clicked() {
                        picked = Some(Picked::Disconnect);
                        ui.close();
                    }
                });
                caspar_common::menu::separator(ui);
                caspar_common::menu::menu_button(ui, "Audio", |ui| {
                    caspar_common::menu::menu_button(ui, "Audio Track", |ui| {
                        for (track, current) in &tracks {
                            if widgets::check_entry(ui, *current, &track.name) {
                                picked = Some(Picked::Track(track.id));
                            }
                        }
                    });
                    caspar_common::menu::separator(ui);
                    if widgets::check_entry(ui, muted, "Mute") {
                        picked = Some(Picked::Mute(!muted));
                    }
                });
                caspar_common::menu::separator(ui);
                if widgets::check_entry(ui, window_mode, "Window Mode") {
                    picked = Some(Picked::WindowMode);
                }
                caspar_common::menu::separator(ui);
                if widgets::expand_collapse_entry(ui, collapsed) {
                    picked = Some(Picked::ExpandCollapse);
                }
            });

        match picked {
            Some(Picked::Connect(entry)) => self.connect(&entry),
            Some(Picked::Disconnect) => self.disconnect_stream(),
            Some(Picked::Track(id)) => self.select_audio_track(id),
            Some(Picked::Mute(mute)) => self.mute_audio(mute),
            Some(Picked::WindowMode) => self.toggle_window_mode(),
            Some(Picked::ExpandCollapse) => self.toggle_expand_collapse(),
            None => {}
        }
    }

    /// The key presses and releases the Live window had since the last
    /// call. The Live window is a modeless top-level `QDialog`, so Qt fires
    /// the client's `Qt::ApplicationShortcut`s (the double-Esc panic clear,
    /// Toggle Preview and Autostep Mode, next and previous rundown tab) from
    /// it; the window runs them through its shortcut map as from a modeless
    /// dialog.
    pub fn take_window_keys(&mut self) -> Vec<egui::Event> {
        std::mem::take(&mut self.window_keys)
    }

    /// The Live window: 1280 by 720, titled "Live", with minimise, maximise
    /// and close. Closing it leaves window mode.
    fn dialog_window(&mut self, ctx: &egui::Context) {
        let builder = egui::ViewportBuilder::default()
            .with_title("Live")
            .with_app_id(caspar_common::DESKTOP_APP_ID)
            .with_inner_size([1280.0, 720.0])
            .with_fullscreen(self.dialog.is_fullscreen());
        let surface = &self.surface;
        let close = ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("caspar-live-dialog"),
            builder,
            |ui, _| {
                let rect = ui.max_rect();
                surface.paint(ui, rect);
                let keys: Vec<egui::Event> = ui.input(|i| {
                    if !i.focused {
                        return Vec::new();
                    }
                    i.events
                        .iter()
                        .filter(|e| matches!(e, egui::Event::Key { .. }))
                        .cloned()
                        .collect()
                });
                (ui.input(|i| i.viewport().close_requested()), keys)
            },
        );
        let (close, keys) = close;
        if !keys.is_empty() {
            self.window_keys.extend(keys);
            // The main window reads them on its next pass.
            ctx.request_repaint();
        }
        if close {
            self.toggle_window_mode();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::mock::MockMedia;
    use crate::services::mock::Mocks;
    use crate::services::Settings;

    const ADD_COMPACT: &str = "ADD 1 STREAM udp://<client_ip_address>:9250?pkt_size=1316 ";
    const REMOVE: &str = "REMOVE 1 STREAM udp://<client_ip_address>:9250?pkt_size=1316";

    fn rig() -> (Mocks, MockMedia, LivePanel) {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        let media = MockMedia::new();
        let panel = LivePanel::new(mocks.services(), Arc::new(media.clone()));
        (mocks, media, panel)
    }

    #[test]
    fn the_menu_lists_fill_and_key_of_every_channel() {
        let (mocks, _, panel) = rig();
        mocks.devices.add("Backup", 1, false);
        let labels: Vec<String> = panel
            .stream_entries()
            .into_iter()
            .map(|e| e.label)
            .collect();
        assert_eq!(
            labels,
            [
                "Device: Main, Channel: 1 (Fill)",
                "Device: Main, Channel: 1 (Key)",
                "Device: Main, Channel: 2 (Fill)",
                "Device: Main, Channel: 2 (Key)",
                "Device: Backup, Channel: 1 (Fill)",
                "Device: Backup, Channel: 1 (Key)",
            ]
        );
    }

    // difference: preview/server-names-comma-or-colon-work
    #[test]
    fn a_server_name_with_a_comma_or_colon_connects_to_that_server() {
        let (mocks, _, mut panel) = rig();
        mocks.devices.add("Studio A, Channel: 9", 1, true);
        let entry = panel
            .stream_entries()
            .into_iter()
            .find(|e| e.label == "Device: Studio A, Channel: 9, Channel: 1 (Key)")
            .unwrap();
        mocks.devices.take_sent();
        panel.connect(&entry);
        let sent = mocks.devices.take_sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, "Studio A, Channel: 9");
        assert_eq!(panel.connection(), Some(("Studio A, Channel: 9", 1, true)));
    }

    // difference: preview/mute-survives-reconnect
    #[test]
    fn a_ticked_mute_mutes_every_new_player() {
        let (_, media, mut panel) = rig();
        let entries = panel.stream_entries();
        panel.connect(&entries[0]);
        panel.mute_audio(true);
        panel.connect(&entries[2]);
        assert!(
            media.stream.lock().unwrap().options.as_ref().unwrap().muted,
            "the new player starts muted"
        );
        panel.disconnect_stream();
        panel.connect(&entries[0]);
        assert!(media.stream.lock().unwrap().options.as_ref().unwrap().muted);
        assert!(panel.is_muted());
    }

    #[test]
    fn connecting_listens_first_and_asks_for_the_compact_stream() {
        let (mocks, media, mut panel) = rig();
        assert_eq!(panel.stream_port(), 9250);
        let entry = panel.stream_entries()[0].clone();
        panel.connect(&entry);

        let options = media.stream.lock().unwrap().options.clone().unwrap();
        assert_eq!(options.port, 9250);
        assert!(!options.no_audio);
        assert!(!options.muted);
        let sent = mocks.devices.take_sent();
        assert_eq!(sent.len(), 1, "no REMOVE before the first start");
        assert_eq!(sent[0].0, "Main");
        assert!(sent[0].1.starts_with(ADD_COMPACT), "{}", sent[0].1);
        assert_eq!(
            sent[0].1,
            stream_command::build_add(
                1,
                9250,
                &stream_command::parameters_for("", 0, false, 288, 162)
            )
        );
        assert_eq!(panel.connection(), Some(("Main", 1, false)));

        // Another channel: the first is removed, then the next added, with key.
        let key = panel.stream_entries()[3].clone();
        panel.connect(&key);
        let sent = mocks.devices.take_sent();
        assert_eq!(sent[0].1, REMOVE);
        assert_eq!(
            sent[1].1,
            stream_command::build_add(
                2,
                9250,
                &stream_command::parameters_for("", 0, true, 288, 162)
            )
        );
        assert_eq!(
            media.stream.lock().unwrap().open,
            1,
            "the first player let go of the port"
        );

        panel.disconnect_stream();
        assert_eq!(
            mocks.devices.take_sent(),
            vec![(
                "Main".to_string(),
                "REMOVE 2 STREAM udp://<client_ip_address>:9250?pkt_size=1316".to_string()
            )]
        );
        assert_eq!(media.stream.lock().unwrap().open, 0);
        assert_eq!(panel.connection(), None);

        // Nothing to disconnect a second time.
        panel.disconnect_stream();
        assert!(mocks.devices.take_sent().is_empty());
    }

    #[test]
    fn settings_shape_the_request_and_the_player() {
        let (mocks, media, _) = rig();
        mocks.settings.set("StreamPort", "9300");
        mocks.settings.set("StreamQuality", "25");
        mocks.settings.set(
            "StreamParameters",
            "-f mpegts {key} -crf {quality} -s {width}x{height}",
        );
        mocks.settings.set("DisableAudioInStream", "true");
        mocks.settings.set("LogLevel", "2");
        mocks.settings.set("NetworkCache", "300");
        let mut panel = LivePanel::new(mocks.services(), Arc::new(media.clone()));
        assert_eq!(panel.stream_port(), 9300);
        panel.mute_audio(true);
        let entry = panel.stream_entries()[1].clone();
        panel.connect(&entry);

        let options = media.stream.lock().unwrap().options.clone().unwrap();
        assert_eq!(
            options,
            StreamOptions {
                port: 9300,
                log_level: "2".into(),
                network_cache_ms: "300".into(),
                no_audio: true,
                muted: true,
                height_hint: 162,
            }
        );
        let sent = mocks.devices.take_sent();
        assert_eq!(
            sent[0].1,
            stream_command::build_add(
                1,
                9300,
                &stream_command::parameters_for(
                    "-f mpegts {key} -crf {quality} -s {width}x{height}",
                    25,
                    true,
                    288,
                    162
                )
            )
        );

        // A port that is not a number reads as 0, as QString::toInt gives.
        mocks.settings.set("StreamPort", "junk");
        assert_eq!(
            LivePanel::new(mocks.services(), Arc::new(media.clone())).stream_port(),
            0
        );
    }

    #[test]
    fn a_server_that_is_not_connected_is_listened_for_but_not_asked() {
        let (mocks, media, mut panel) = rig();
        mocks.devices.update("Main", |d| d.connected = false);
        let entry = panel.stream_entries()[0].clone();
        panel.connect(&entry);
        assert_eq!(media.stream.lock().unwrap().open, 1);
        assert!(mocks.devices.take_sent().is_empty());
        panel.disconnect_stream();
        assert!(mocks.devices.take_sent().is_empty());
        assert_eq!(media.stream.lock().unwrap().open, 0);
    }

    #[test]
    fn window_mode_asks_again_at_the_channels_own_size() {
        let (mocks, media, mut panel) = rig();
        // With nothing connected it only shows the window.
        panel.toggle_window_mode();
        assert!(panel.window_mode());
        assert!(!panel.dialog().is_hidden());
        assert!(mocks.devices.take_sent().is_empty());
        panel.toggle_window_mode();
        assert!(panel.dialog().is_hidden());

        let entry = panel.stream_entries()[0].clone();
        panel.connect(&entry);
        mocks.devices.take_sent();
        panel.toggle_window_mode();
        let sent = mocks.devices.take_sent();
        assert_eq!(sent[0].1, REMOVE);
        assert_eq!(
            sent[1].1,
            stream_command::build_add(1, 9250, &stream_command::parameters_for("", 0, false, 0, 0))
        );
        assert_eq!(media.stream.lock().unwrap().opened, 2);

        // Closing the window is the same toggle, back to compact.
        panel.toggle_window_mode();
        let sent = mocks.devices.take_sent();
        assert!(sent[1].1.starts_with(ADD_COMPACT));
        assert_eq!(
            sent[1].1,
            stream_command::build_add(
                1,
                9250,
                &stream_command::parameters_for("", 0, false, 288, 162)
            )
        );
        assert!(!panel.window_mode());
    }

    #[test]
    fn the_live_window_follows_the_applications_full_screen() {
        let mut dialog = LiveDialog::new();
        assert!(dialog.is_hidden());
        dialog.visible();
        assert!(!dialog.is_fullscreen());
        dialog.toggle_fullscreen();
        assert!(dialog.is_fullscreen());
        dialog.toggle_fullscreen();
        assert!(!dialog.is_fullscreen());

        // Toggled while hidden: shown full screen next time only if the
        // application still is.
        dialog.hide();
        dialog.toggle_fullscreen();
        dialog.visible();
        assert!(dialog.is_fullscreen());
        dialog.hide();
        dialog.toggle_fullscreen();
        dialog.visible();
        assert!(!dialog.is_fullscreen());
    }

    #[test]
    fn audio_tracks_are_read_while_playing_and_mute_reaches_the_player() {
        let (_, media, mut panel) = rig();
        assert!(panel.audio_track_entries().is_empty());
        let entry = panel.stream_entries()[0].clone();
        panel.connect(&entry);
        {
            let mut stream = media.stream.lock().unwrap();
            stream.tracks = vec![
                AudioTrack {
                    id: 257,
                    name: "Track 1".into(),
                },
                AudioTrack {
                    id: 258,
                    name: "Track 2".into(),
                },
            ];
            stream.track = 257;
        }
        assert!(panel.audio_track_entries().is_empty(), "not playing yet");
        media.stream.lock().unwrap().playing = true;
        let entries = panel.audio_track_entries();
        assert_eq!(entries.len(), 2);
        assert!(entries[0].1 && !entries[1].1);

        panel.select_audio_track(258);
        assert_eq!(media.stream.lock().unwrap().track, 258);
        assert!(panel.audio_track_entries()[1].1);

        panel.mute_audio(true);
        assert!(media.stream.lock().unwrap().muted);
        assert!(panel.is_muted());

        // The list stays as it was once the stream stops.
        panel.disconnect_stream();
        assert_eq!(panel.audio_track_entries().len(), 2);
    }

    #[test]
    fn closing_the_application_stops_the_stream() {
        let (mocks, media, mut panel) = rig();
        let entry = panel.stream_entries()[0].clone();
        panel.connect(&entry);
        mocks.devices.take_sent();
        panel.close_application();
        assert_eq!(
            mocks.devices.take_sent(),
            vec![("Main".to_string(), REMOVE.to_string())]
        );
        assert_eq!(media.stream.lock().unwrap().open, 0);
    }

    #[test]
    fn collapsing_is_remembered_and_leaves_the_stream_running() {
        let (mocks, media, mut panel) = rig();
        let entry = panel.stream_entries()[0].clone();
        panel.connect(&entry);
        panel.toggle_expand_collapse();
        assert_eq!(mocks.settings.get("PanelCollapsed_Live"), "true");
        assert_eq!(panel.height(), 25.0);
        assert_eq!(media.stream.lock().unwrap().open, 1);
    }
}
