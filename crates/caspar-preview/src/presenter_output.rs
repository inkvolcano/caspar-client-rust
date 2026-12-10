//! `Widgets/PresenterOutputDialog`: Rundown > Presenter View On A Channel.
//!
//! The live run sheet's presenter view, played by a server's HTML producer on
//! a channel of the operator's choosing, for a confidence monitor. The server
//! fetches the page from this client, so the live run sheet has to be served;
//! the dialog says so and offers to turn it on. Take Off clears the place the
//! page was last put on (remembered across restarts), never whatever the form
//! happens to show, so it cannot clear something else on air.

use crate::services::presenter_output_rules as rules;
use crate::services::{Services, Settings};
use caspar_common::os_window::OsWindow;
use caspar_common::tool_tip::QtToolTip;
use egui::Ui;

/// The dialog's title.
pub const TITLE: &str = "Presenter View On A Channel";
/// The dialog's width.
pub const WIDTH: f32 = 560.0;
/// The height Qt's `resize(560, 0)` settles at (the layout's size hint).
pub const HEIGHT: f32 = 330.0;
/// Qt's dialog margins and the spacing between its rows.
const MARGIN: f32 = 11.0;
const SPACING: f32 = 6.0;
/// The form: label to field, and row to row (the fields are 20 apart).
const FORM_SPACING: f32 = 6.0;
const FORM_ROW_SPACING: f32 = -2.0;
const FIELD_HEIGHT: f32 = 22.0;
/// `QDialogButtonBox` buttons: at least 80 wide, 23 high.
const BUTTON_WIDTH: f32 = 80.0;
const BUTTON_HEIGHT: f32 = 23.0;

/// The text at the top of the dialog.
pub const ABOUT: &str = "The presenter view - what is on air with its countdown, and what comes next with its note - \
                         played by a server on one of its channels, for a confidence monitor. It fills the whole \
                         picture: choose a channel that goes to a monitor, not to air.";

/// The Serve check box's tooltip.
pub const SERVE_TOOLTIP: &str = "Turns on Settings > General > Serve a live run sheet on the network.\n\
                                 Anyone on the network can then open the run sheet; it changes nothing.";

/// Where the page was last put on.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    server: String,
    channel: i32,
    layer: i32,
}

fn to_int(text: &str) -> i32 {
    qtcompat::to_int(text).unwrap_or(0)
}

fn last_place(settings: &dyn Settings) -> Option<Place> {
    if settings.get("PresenterOutputOn") != "true" {
        return None;
    }
    let server = settings.get("PresenterOutputServer");
    // An empty server reads as "not on anywhere", as in the original.
    (!server.is_empty()).then(|| Place {
        server,
        channel: to_int(&settings.get("PresenterOutputChannel")),
        layer: to_int(&settings.get("PresenterOutputLayer")),
    })
}

/// The Presenter View On A Channel dialog: plays the live run sheet's presenter page on a server channel.
pub struct PresenterOutputDialog {
    services: Services,
    servers: Vec<String>,
    server_index: usize,
    channel: i32,
    channel_max: i32,
    layer: i32,

    serving_label: String,
    serve_visible: bool,
    status: String,
    on_enabled: bool,
    off_enabled: bool,
    off_text: String,
    open: bool,
}

impl PresenterOutputDialog {
    /// `PresenterOutputDialog::open`.
    pub fn new(services: Services) -> Self {
        let servers: Vec<String> = services
            .devices
            .models()
            .into_iter()
            .map(|m| m.name)
            .collect();
        let mut dialog = Self {
            services,
            servers,
            server_index: 0,
            channel: 1,
            channel_max: 99,
            layer: 999,
            serving_label: String::new(),
            serve_visible: false,
            status: String::new(),
            on_enabled: false,
            off_enabled: false,
            off_text: String::new(),
            open: true,
        };

        // The form starts where it was last used.
        let settings = dialog.services.settings.clone();
        let server = settings.get("PresenterOutputServer");
        if let Some(index) = dialog
            .servers
            .iter()
            .position(|s| !server.is_empty() && *s == server)
        {
            dialog.server_index = index;
        }
        dialog.server_chosen();
        let channel = to_int(&settings.get("PresenterOutputChannel"));
        if channel > 0 {
            dialog.channel = channel.clamp(1, dialog.channel_max);
        }
        let layer = settings.get("PresenterOutputLayer");
        if !layer.is_empty() {
            dialog.layer = to_int(&layer).clamp(0, 9999);
        }
        dialog.refresh();
        dialog
    }

    /// The servers in the combo box.
    pub fn servers(&self) -> &[String] {
        &self.servers
    }
    /// The server chosen.
    pub fn current_server(&self) -> &str {
        self.servers
            .get(self.server_index)
            .map(String::as_str)
            .unwrap_or("")
    }
    /// The channel chosen.
    pub fn channel(&self) -> i32 {
        self.channel
    }
    /// The highest channel the chosen server has.
    pub fn channel_max(&self) -> i32 {
        self.channel_max
    }
    /// The layer chosen.
    pub fn layer(&self) -> i32 {
        self.layer
    }
    /// What the serving line says.
    pub fn serving_label(&self) -> &str {
        &self.serving_label
    }
    /// Whether the Serve check box is shown.
    pub fn serve_visible(&self) -> bool {
        self.serve_visible
    }
    /// The status line.
    pub fn status(&self) -> &str {
        &self.status
    }
    /// Whether On can be pressed.
    pub fn on_enabled(&self) -> bool {
        self.on_enabled
    }
    /// Whether Off can be pressed.
    pub fn off_enabled(&self) -> bool {
        self.off_enabled
    }
    /// Off's text.
    pub fn off_text(&self) -> &str {
        &self.off_text
    }
    /// Whether the dialog is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Pick a server in the combo box.
    pub fn choose_server(&mut self, index: usize) {
        if index < self.servers.len() && index != self.server_index {
            self.server_index = index;
            self.server_chosen();
            self.refresh();
        }
    }

    /// Chooses the channel, clamped to the server's channels.
    pub fn set_channel(&mut self, channel: i32) {
        let channel = channel.clamp(1, self.channel_max);
        if channel != self.channel {
            self.channel = channel;
            self.refresh();
        }
    }

    /// Chooses the layer, clamped to 0..=9999.
    pub fn set_layer(&mut self, layer: i32) {
        self.layer = layer.clamp(0, 9999);
    }

    fn server_chosen(&mut self) {
        let channels = self
            .services
            .devices
            .model(self.current_server())
            .map(|m| m.channels)
            .unwrap_or(0);
        self.channel_max = if channels > 0 { channels } else { 99 };
        self.channel = self.channel.clamp(1, self.channel_max);
    }

    /// The run sheet's token, when one is set: the server's link must carry it.
    fn run_sheet_token(&self) -> String {
        self.services
            .settings
            .get("LiveRunSheetToken")
            .trim()
            .to_string()
    }

    fn connected(&self, server: &str) -> bool {
        self.services.devices.has_device(server) && self.services.devices.is_connected(server)
    }

    fn page_url(&self, server: &str) -> String {
        rules::page_url(
            &self.services.devices.local_address(server),
            self.services.run_sheet.configured_port(),
            &self.run_sheet_token(),
        )
    }

    /// "Serve The Live Run Sheet".
    pub fn serve(&mut self) {
        self.services.run_sheet.set_enabled(true);
        self.services.run_sheet.start();
        self.refresh();
    }

    /// Reads the run sheet server's state and updates the dialog.
    pub fn refresh(&mut self) {
        let run_sheet = &self.services.run_sheet;
        let port = run_sheet.configured_port();
        let serving = run_sheet.is_enabled() && run_sheet.is_running();
        self.serving_label = if serving {
            format!("The live run sheet is served on port {port}.")
        } else if run_sheet.is_enabled() {
            format!(
                "The live run sheet is on, but the client's web server is not running - port {port} may be in use \
                 by another program."
            )
        } else {
            "The server fetches the page from this client, so the live run sheet has to be served first.".to_string()
        };
        self.serve_visible = !run_sheet.is_enabled();

        let server = self.current_server().to_string();
        let connected = self.connected(&server);

        let place = last_place(self.services.settings.as_ref());
        self.off_enabled = place.is_some();
        self.off_text = match &place {
            Some(place) => format!("Take Off {}-{}", place.channel, place.layer),
            None => "Take Off".to_string(),
        };
        self.on_enabled = serving && connected && !self.servers.is_empty();

        let mut status = String::new();
        if self.servers.is_empty() {
            status = "No server is set up. Add one in Settings > Devices.".to_string();
        } else if !connected {
            status = format!("{server} is not connected.");
        } else if serving {
            let url = self.page_url(&server);
            status = format!(
                "The server will play {}",
                if url.is_empty() {
                    "- no address to give it".to_string()
                } else {
                    url
                }
            );
        }
        if let Some(place) = &place {
            status += &format!(
                "{}On {}, channel {}, layer {}.",
                if status.is_empty() { "" } else { "\n\n" },
                place.server,
                place.channel,
                place.layer
            );
        }
        self.status = status;
    }

    /// "Put On".
    pub fn put_on(&mut self) {
        let server = self.current_server().to_string();
        if !self.connected(&server) {
            return;
        }
        let (channel, layer) = (self.channel, self.layer);
        let channels = self
            .services
            .devices
            .model(&server)
            .map(|m| m.channels)
            .unwrap_or(0);
        if !rules::valid_place(channel, layer, channels) {
            return;
        }
        let url = self.page_url(&server);
        if url.is_empty() {
            self.status = "There is no address of this machine the server could reach.".to_string();
            return;
        }

        // Moved, not doubled: the page comes off the place it was on first.
        if let Some(before) = last_place(self.services.settings.as_ref()) {
            if (before.server != server || before.channel != channel || before.layer != layer)
                && self.connected(&before.server)
            {
                self.services.devices.send_command(
                    &before.server,
                    &rules::clear_command(before.channel, before.layer),
                );
            }
        }

        self.services
            .devices
            .send_command(&server, &rules::play_command(channel, layer, &url));

        let settings = &self.services.settings;
        settings.set("PresenterOutputServer", &server);
        settings.set("PresenterOutputChannel", &channel.to_string());
        settings.set("PresenterOutputLayer", &layer.to_string());
        settings.set("PresenterOutputOn", "true");
        log::info!("Presenter view put on {server} channel {channel} layer {layer}: {url}");

        self.refresh();
        self.status += &format!(
            "\n\nIf the monitor stays black or dimmed, the server cannot reach this machine on port {} - allow the \
             client through Windows Firewall.",
            self.services.run_sheet.configured_port()
        );
    }

    /// "Take Off".
    pub fn take_off(&mut self) {
        let Some(place) = last_place(self.services.settings.as_ref()) else {
            return;
        };
        if !self.connected(&place.server) {
            self.status = format!(
                "{} is not connected; the page is still on channel {}, layer {}.",
                place.server, place.channel, place.layer
            );
            return;
        }
        self.services.devices.send_command(
            &place.server,
            &rules::clear_command(place.channel, place.layer),
        );
        self.services.settings.set("PresenterOutputOn", "false");
        log::info!(
            "Presenter view taken off {} channel {} layer {}",
            place.server,
            place.channel,
            place.layer
        );
        self.refresh();
    }

    /// The dialog's frame: the theme's dialog background and the 11 px
    /// margins Qt's `QVBoxLayout` gives a dialog.
    pub fn frame(style: &egui::Style) -> egui::Frame {
        egui::Frame::window(style).inner_margin(MARGIN)
    }

    /// Show the dialog as a window. False once it has been closed.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let mut open = self.open;
        let window = OsWindow::new(TITLE)
            .behaviour(&caspar_common::dialog_behaviour::PRESENTER_OUTPUT)
            .grow_to_content(true)
            .esc_rejects(true)
            .margin(0)
            .show(ctx, |ui| {
                Self::frame(&ctx.global_style()).show(ui, |ui| {
                    ui.set_width(WIDTH - 2.0 * MARGIN);
                    self.ui(ui);
                });
            });
        open &= !window.close_requested;
        self.open &= open;
        self.open
    }

    /// Draws the dialog for one frame.
    pub fn ui(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = SPACING;
        ui.add(egui::Label::new(ABOUT).wrap());

        if self.serve_visible {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // The first button of the focus chain: Qt gives it the
                    // focus and makes it the default, so Enter serves.
                    let enter = !ui.ctx().any_popup_open()
                        && ui.ctx().memory(|m| m.focused()).is_none()
                        && caspar_common::dialog::window_is_active(ui, egui::Id::unique(TITLE))
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let serve = caspar_common::os_window::focus_on_open(
                        ui.button("Serve The Live Run Sheet")
                            .qt_tooltip(SERVE_TOOLTIP),
                    );
                    if serve.clicked() || enter {
                        self.serve();
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(&self.serving_label).wrap());
                    });
                });
            });
        } else {
            ui.add(egui::Label::new(&self.serving_label).wrap());
        }

        // QFormLayout: the labels in a column, the fields stretched across
        // the rest.
        let label_width = ["Server", "Channel", "Layer"]
            .iter()
            .map(|t| {
                ui.painter()
                    .layout_no_wrap(
                        t.to_string(),
                        egui::TextStyle::Body.resolve(ui.style()),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
            })
            .fold(0.0, f32::max);
        let field_width = (ui.available_width() - label_width - FORM_SPACING).max(40.0);
        egui::Grid::new("presenter-output-form")
            .num_columns(2)
            .spacing([FORM_SPACING, FORM_ROW_SPACING])
            .min_col_width(label_width)
            .show(ui, |ui| {
                ui.label("Server");
                let mut index = self.server_index;
                egui::ComboBox::from_id_salt("presenter-output-server")
                    .selected_text(self.current_server().to_string())
                    .width(field_width)
                    .show_ui(ui, |ui| {
                        for (i, name) in self.servers.iter().enumerate() {
                            ui.selectable_value(&mut index, i, name);
                        }
                    });
                self.choose_server(index);
                ui.end_row();

                ui.label("Channel");
                let mut channel = self.channel;
                let response = ui.add_sized(
                    [field_width, FIELD_HEIGHT],
                    egui::DragValue::new(&mut channel).range(1..=self.channel_max),
                );
                caspar_common::text_menu::stepped(
                    response,
                    &mut channel,
                    1..=self.channel_max,
                    1.0,
                );
                self.set_channel(channel);
                ui.end_row();

                ui.label("Layer");
                let mut layer = self.layer;
                let response = ui.add_sized(
                    [field_width, FIELD_HEIGHT],
                    egui::DragValue::new(&mut layer).range(0..=9999),
                );
                caspar_common::text_menu::stepped(response, &mut layer, 0..=9999, 1.0);
                self.set_layer(layer);
                ui.end_row();
            });

        ui.add(egui::Label::new(&self.status).wrap().selectable(true));

        // QDialogButtonBox at the bottom of the dialog.
        let below = (ui.available_height() - BUTTON_HEIGHT).max(0.0);
        ui.add_space(below);
        // Put On and Take Off (action role) and Close, in the platform's
        // order (macOS: actions left, Close right). Esc closes.
        use caspar_common::button_box::{ButtonBoxSpec, ButtonRole, StandardButton};
        let mut spec = ButtonBoxSpec::new(&[StandardButton::Close]);
        let on = spec.add_button("Put On", ButtonRole::Action);
        let off = spec.add_button(self.off_text.clone(), ButtonRole::Action);
        // While Serve is shown it is the default, not this box's first
        // button: the box leaves Enter to it (and Esc to the window).
        let r = caspar_common::dialog::ButtonBox::new(&spec)
            .keys(!self.serve_visible)
            .enabled(on, self.on_enabled)
            .enabled(off, self.off_enabled)
            .min_size(egui::vec2(BUTTON_WIDTH, BUTTON_HEIGHT))
            .show(ui);
        if r.rejected {
            self.open = false;
        } else if r.clicked == Some(off) {
            self.take_off();
        } else if r.clicked == Some(on) {
            self.put_on();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::mock::Mocks;
    use crate::services::RunSheetServer;
    use std::sync::atomic::Ordering;

    fn serving(mocks: &Mocks) {
        mocks.run_sheet.set_enabled(true);
        mocks.run_sheet.start();
    }

    #[test]
    fn with_no_server_set_up_it_says_so() {
        let mocks = Mocks::default();
        let dialog = PresenterOutputDialog::new(mocks.services());
        assert_eq!(
            dialog.status(),
            "No server is set up. Add one in Settings > Devices."
        );
        assert!(!dialog.on_enabled());
        assert!(!dialog.off_enabled());
        assert_eq!(dialog.off_text(), "Take Off");
        assert_eq!(dialog.channel(), 1);
        assert_eq!(dialog.channel_max(), 99);
        assert_eq!(dialog.layer(), 999);
    }

    #[test]
    fn the_run_sheet_has_to_be_served_first_and_the_dialog_offers_to() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        let mut dialog = PresenterOutputDialog::new(mocks.services());
        assert_eq!(
            dialog.serving_label(),
            "The server fetches the page from this client, so the live run sheet has to be served first."
        );
        assert!(dialog.serve_visible());
        assert!(!dialog.on_enabled());
        assert_eq!(dialog.status(), "");
        assert_eq!(dialog.channel_max(), 2);

        dialog.serve();
        assert_eq!(
            dialog.serving_label(),
            "The live run sheet is served on port 3000."
        );
        assert!(!dialog.serve_visible());
        assert!(dialog.on_enabled());
        assert_eq!(
            dialog.status(),
            format!(
                "The server will play {}",
                rules::page_url("192.168.1.20", 3000, "")
            )
        );
    }

    #[test]
    fn a_web_server_that_did_not_start_is_named() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        mocks.run_sheet.can_start.store(false, Ordering::Relaxed);
        let mut dialog = PresenterOutputDialog::new(mocks.services());
        dialog.serve();
        assert_eq!(
            dialog.serving_label(),
            "The live run sheet is on, but the client's web server is not running - port 3000 may be in use by \
             another program."
        );
        assert!(!dialog.on_enabled());
    }

    #[test]
    fn put_on_plays_the_page_and_remembers_the_place() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        mocks.settings.set("LiveRunSheetToken", "  s3cret ");
        serving(&mocks);
        let mut dialog = PresenterOutputDialog::new(mocks.services());
        dialog.set_channel(2);
        dialog.set_layer(50);
        dialog.put_on();

        let url = rules::page_url("192.168.1.20", 3000, "s3cret");
        assert_eq!(
            mocks.devices.take_sent(),
            vec![("Main".to_string(), rules::play_command(2, 50, &url))]
        );
        assert_eq!(mocks.settings.get("PresenterOutputServer"), "Main");
        assert_eq!(mocks.settings.get("PresenterOutputChannel"), "2");
        assert_eq!(mocks.settings.get("PresenterOutputLayer"), "50");
        assert_eq!(mocks.settings.get("PresenterOutputOn"), "true");
        assert_eq!(
            dialog.status(),
            format!(
                "The server will play {url}\n\nOn Main, channel 2, layer 50.\n\nIf the monitor stays black or \
                 dimmed, the server cannot reach this machine on port 3000 - allow the client through Windows \
                 Firewall."
            )
        );
        assert!(dialog.off_enabled());
        assert_eq!(dialog.off_text(), "Take Off 2-50");

        // Put on somewhere else: moved, not doubled.
        dialog.set_channel(1);
        dialog.put_on();
        let sent = mocks.devices.take_sent();
        assert_eq!(sent[0].1, rules::clear_command(2, 50));
        assert_eq!(sent[1].1, rules::play_command(1, 50, &url));

        // Put on the same place again: only the play.
        dialog.put_on();
        assert_eq!(mocks.devices.take_sent().len(), 1);

        // A new dialog starts where the form was last used.
        let again = PresenterOutputDialog::new(mocks.services());
        assert_eq!(
            (again.current_server(), again.channel(), again.layer()),
            ("Main", 1, 50)
        );
    }

    #[test]
    fn take_off_clears_the_remembered_place_not_the_form() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        mocks.devices.add("Backup", 4, true);
        serving(&mocks);
        mocks.settings.set("PresenterOutputOn", "true");
        mocks.settings.set("PresenterOutputServer", "Backup");
        mocks.settings.set("PresenterOutputChannel", "3");
        mocks.settings.set("PresenterOutputLayer", "999");
        let mut dialog = PresenterOutputDialog::new(mocks.services());
        assert_eq!(dialog.current_server(), "Backup");
        assert_eq!(dialog.channel(), 3);
        dialog.choose_server(0);
        assert_eq!(
            dialog.channel(),
            2,
            "clamped to the chosen server's channels"
        );
        assert!(dialog
            .status()
            .ends_with("\n\nOn Backup, channel 3, layer 999."));

        // Not connected: said, and nothing forgotten.
        mocks.devices.update("Backup", |d| d.connected = false);
        dialog.take_off();
        assert_eq!(
            dialog.status(),
            "Backup is not connected; the page is still on channel 3, layer 999."
        );
        assert_eq!(mocks.settings.get("PresenterOutputOn"), "true");
        assert!(mocks.devices.take_sent().is_empty());

        mocks.devices.update("Backup", |d| d.connected = true);
        dialog.take_off();
        assert_eq!(
            mocks.devices.take_sent(),
            vec![("Backup".to_string(), rules::clear_command(3, 999))]
        );
        assert_eq!(mocks.settings.get("PresenterOutputOn"), "false");
        assert!(!dialog.off_enabled());
        dialog.take_off();
        assert!(mocks.devices.take_sent().is_empty());
    }

    #[test]
    fn put_on_refuses_what_cannot_work() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, false);
        serving(&mocks);
        let mut dialog = PresenterOutputDialog::new(mocks.services());
        assert_eq!(dialog.status(), "Main is not connected.");
        dialog.put_on();
        assert!(mocks.devices.take_sent().is_empty());

        // Connected, but with no local address to give the server.
        mocks.devices.update("Main", |d| {
            d.connected = true;
            d.local_address = String::new();
        });
        dialog.refresh();
        assert_eq!(
            dialog.status(),
            "The server will play - no address to give it"
        );
        dialog.put_on();
        assert_eq!(
            dialog.status(),
            "There is no address of this machine the server could reach."
        );
        assert!(mocks.devices.take_sent().is_empty());
        assert_eq!(mocks.settings.get("PresenterOutputOn"), "");
    }
}

#[cfg(test)]
mod tab_order_tests {
    use super::*;
    use crate::services::mock::Mocks;

    #[test]
    fn presenter_output_tab_order_is_qts() {
        // Serve, server, channel, layer, Close (dialog_behaviour.golden).
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        let mut dialog = PresenterOutputDialog::new(mocks.services());
        let ctx = egui::Context::default();
        let chain = caspar_common::focus::tab_chain(
            &ctx,
            |ui| {
                dialog.show(ui.ctx());
            },
            20,
        );
        assert_eq!(chain.len(), 5, "{chain:?}");
        assert_eq!(chain[4], "Close");
    }
}
