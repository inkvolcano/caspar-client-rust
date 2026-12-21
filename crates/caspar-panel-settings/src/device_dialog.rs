//! Add and edit a CasparCG server (DeviceDialog), add and edit an OSC output
//! (OscOutputDialog), and pick servers from a CasparCG.xml (ImportDeviceDialog).
//!
//! Source: src/Widgets/DeviceDialog.{cpp,ui}, OscOutputDialog.{cpp,ui},
//! ImportDeviceDialog.{cpp,ui}.

use caspar_commands::ptree::{self, Ptree, PtreeError};
use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
use egui::{Color32, Ui};

use crate::host::{DeviceModel, OscOutputModel, SettingsBackend, SettingsServices};
use crate::modal::Prompt;

/// The name fields take neither ',' nor ':' - names end up in comma- and
/// colon-separated lists. The original drops the key press; this drops the
/// character however it arrived, pasted included.
pub fn filter_name(text: &str) -> String {
    text.chars().filter(|c| *c != ',' && *c != ':').collect()
}

/// Why OK did not close the dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The name or address is empty or taken: the red border says so.
    Silent,
    /// The message the original shows.
    Message(String, String),
}

/// What the Device dialog holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceForm {
    /// Whether an existing device is being edited.
    pub edit_mode: bool,
    /// Name.
    pub name: String,
    /// Address.
    pub address: String,
    /// Port text ("" for the default).
    pub port: String,
    /// User name.
    pub username: String,
    /// Password.
    pub password: String,
    /// Description.
    pub description: String,
    /// Whether the device is a shadow.
    pub shadow: bool,
    /// Whether a preview channel is set.
    pub preview: bool,
    /// Preview channel.
    pub preview_channel: i32,
    /// Whether a channel is locked.
    pub locked: bool,
    /// Locked channel.
    pub locked_channel: i32,
    /// Template folder.
    pub template_path: String,
    /// Media folder.
    pub media_path: String,
    /// Server folder.
    pub server_path: String,
}

impl Default for DeviceForm {
    fn default() -> Self {
        DeviceForm {
            edit_mode: false,
            name: String::new(),
            address: String::new(),
            port: String::new(),
            username: String::new(),
            password: String::new(),
            description: String::new(),
            shadow: false,
            preview: false,
            preview_channel: 2,
            locked: false,
            locked_channel: 1,
            template_path: String::new(),
            media_path: String::new(),
            server_path: String::new(),
        }
    }
}

impl DeviceForm {
    /// Port shown when the field is empty.
    pub const PORT_PLACEHOLDER: &'static str = "5250";

    /// The window title.
    pub fn title(&self) -> &'static str {
        if self.edit_mode {
            "Edit CasparCG Server"
        } else {
            "New CasparCG Server"
        }
    }

    /// `setDeviceModel`.
    pub fn edit(model: &DeviceModel) -> Self {
        DeviceForm {
            edit_mode: true,
            name: model.name.clone(),
            address: model.address.clone(),
            port: model.port.to_string(),
            username: model.username.clone(),
            password: model.password.clone(),
            description: model.description.clone(),
            shadow: model.shadow == "Yes",
            preview: model.preview_channel > 0,
            locked: model.locked_channel > 0,
            preview_channel: if model.preview_channel > 0 {
                model.preview_channel
            } else {
                2
            },
            locked_channel: if model.locked_channel > 0 {
                model.locked_channel
            } else {
                1
            },
            template_path: model.template_path.clone(),
            media_path: model.media_path.clone(),
            server_path: model.server_path.clone(),
        }
    }

    /// The port as typed, or the placeholder when nothing is.
    pub fn port_text(&self) -> String {
        if self.port.is_empty() {
            Self::PORT_PLACEHOLDER.to_string()
        } else {
            self.port.clone()
        }
    }

    /// The shadow check box text.
    pub fn shadow_text(&self) -> &'static str {
        if self.shadow {
            "Yes"
        } else {
            "No"
        }
    }

    /// The preview channel to store (0 for none).
    pub fn preview_channel_value(&self) -> i32 {
        if self.preview {
            self.preview_channel
        } else {
            0
        }
    }

    /// The locked channel to store (0 for none).
    pub fn locked_channel_value(&self) -> i32 {
        if self.locked {
            self.locked_channel
        } else {
            0
        }
    }

    /// Unticking puts the channel back to where a new server starts.
    pub fn set_preview(&mut self, on: bool) {
        self.preview = on;
        if !on {
            self.preview_channel = 2;
        }
    }

    /// Turns the locked channel on or off.
    pub fn set_locked(&mut self, on: bool) {
        self.locked = on;
        if !on {
            self.locked_channel = 1;
        }
    }

    /// `lookupName`: free to use (always, when editing).
    pub fn name_free(&self, backend: &dyn SettingsBackend) -> bool {
        if self.edit_mode {
            return true;
        }
        if self.name.is_empty() {
            return false;
        }
        !matches!(backend.device_by_name(&self.name), Some(m) if m.name == self.name)
    }

    /// `lookupAddress`.
    pub fn address_free(&self, backend: &dyn SettingsBackend) -> bool {
        if self.edit_mode {
            return true;
        }
        if self.address.is_empty() {
            return false;
        }
        !matches!(backend.device_by_address(&self.address), Some(m) if m.address == self.address)
    }

    /// OK.
    pub fn accept(&self, backend: &dyn SettingsBackend) -> Result<(), Refused> {
        if !self.name_free(backend) || !self.address_free(backend) {
            return Err(Refused::Silent);
        }
        if !self.edit_mode {
            if let Some(model) = backend.device_by_name(&self.name) {
                if !model.name.is_empty() {
                    return Err(Refused::Message(
                        "Add Device".into(),
                        "The name already exists in the database. Please choose a unique name."
                            .into(),
                    ));
                }
            }
        }
        Ok(())
    }

    /// The server to insert (`showAddDeviceDialog`): no version, channels or
    /// formats yet - the server reports those when it connects.
    pub fn new_model(&self) -> DeviceModel {
        DeviceModel {
            id: 0,
            name: self.name.clone(),
            address: self.address.clone(),
            port: qtcompat::to_int(&self.port_text()).unwrap_or(0),
            username: self.username.clone(),
            password: self.password.clone(),
            description: self.description.clone(),
            version: String::new(),
            shadow: self.shadow_text().into(),
            channels: 0,
            channel_formats: String::new(),
            preview_channel: self.preview_channel_value(),
            locked_channel: self.locked_channel_value(),
            template_path: self.template_path.clone(),
            media_path: self.media_path.clone(),
            server_path: self.server_path.clone(),
        }
    }

    /// The server to update (`deviceItemDoubleClicked`): what the server
    /// reported is kept.
    pub fn updated_model(&self, existing: &DeviceModel) -> DeviceModel {
        DeviceModel {
            id: existing.id,
            version: existing.version.clone(),
            channels: existing.channels,
            channel_formats: existing.channel_formats.clone(),
            ..self.new_model()
        }
    }
}

/// What the OSC Output dialog holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OscOutputForm {
    /// Whether an existing output is being edited.
    pub edit_mode: bool,
    /// Name.
    pub name: String,
    /// Address.
    pub address: String,
    /// Port text ("" for the default).
    pub port: String,
    /// Description.
    pub description: String,
}

impl OscOutputForm {
    /// Port shown when the field is empty.
    pub const PORT_PLACEHOLDER: &'static str = "7250";

    /// The window title.
    pub fn title(&self) -> &'static str {
        if self.edit_mode {
            "Edit OSC Output"
        } else {
            "New OSC Output"
        }
    }

    /// A form for editing an existing output.
    pub fn edit(model: &OscOutputModel) -> Self {
        OscOutputForm {
            edit_mode: true,
            name: model.name.clone(),
            address: model.address.clone(),
            port: model.port.to_string(),
            description: model.description.clone(),
        }
    }

    /// The port to store, as text.
    pub fn port_text(&self) -> String {
        if self.port.is_empty() {
            Self::PORT_PLACEHOLDER.to_string()
        } else {
            self.port.clone()
        }
    }

    /// Whether the name is not used by another output.
    pub fn name_free(&self, backend: &dyn SettingsBackend) -> bool {
        if self.edit_mode {
            return true;
        }
        if self.name.is_empty() {
            return false;
        }
        !matches!(backend.osc_output_by_name(&self.name), Some(m) if m.name == self.name)
    }

    /// Whether the address and port are not used by another output.
    pub fn address_free(&self, backend: &dyn SettingsBackend) -> bool {
        if self.edit_mode {
            return true;
        }
        if self.address.is_empty() {
            return false;
        }
        !matches!(backend.osc_output_by_address(&self.address), Some(m) if m.address == self.address)
    }

    /// Checks the form; the refusal to show when it is not valid.
    pub fn accept(&self, backend: &dyn SettingsBackend) -> Result<(), Refused> {
        if !self.name_free(backend) || !self.address_free(backend) {
            return Err(Refused::Silent);
        }
        if !self.edit_mode {
            if let Some(model) = backend.osc_output_by_name(&self.name) {
                if !model.name.is_empty() {
                    return Err(Refused::Message(
                        "Add OSC Output".into(),
                        "The name already exists in the database. Please choose a unique name."
                            .into(),
                    ));
                }
            }
        }
        Ok(())
    }

    /// The model to store under this id.
    pub fn model(&self, id: i32) -> OscOutputModel {
        OscOutputModel {
            id,
            name: self.name.clone(),
            address: self.address.clone(),
            port: qtcompat::to_int(&self.port_text()).unwrap_or(0),
            description: self.description.clone(),
        }
    }
}

/// `ImportDeviceDialog::setImportFile`: the servers in a CasparCG.xml, read
/// with boost::property_tree as the original reads it
/// (`caspar_commands::ptree`, the RapidXML port).
///
/// property_tree also hands back the `<xmlcomment>` and `<xmlattr>` nodes as
/// children of `<servers>`; each of those comes out as a server with every
/// field at its default (an attribute named like a field fills it). That is
/// kept, so the list shows what the original's does.
///
/// The error is what the original throws: `read_xml`'s
/// `xml_parser_error` (`<unspecified file>(1): expected <`) for a file that
/// is not XML, `ptree_bad_path` (`No such node (servers)`) for one without
/// `<servers>`. The original does not catch either and quits; the dialog
/// shows the text instead.
pub fn parse_import_file(text: &str) -> Result<Vec<DeviceModel>, PtreeError> {
    let pt = ptree::read_xml(text)?;
    Ok(pt
        .get_child("servers")?
        .children
        .iter()
        .map(|(_, server)| device_from(server))
        .collect())
}

/// The file's text as `setImportFile` reads it: `QFile` in `Text` mode
/// (every carriage return dropped), then `QTextStream` as UTF-8 (a leading
/// byte order mark dropped, a bad byte read as U+FFFD).
pub fn read_import_file(bytes: &[u8]) -> String {
    qtcompat::utf8::from_utf8(&qtcompat::io::read_text_mode(bytes))
}

/// `ImportDeviceDialog::parseData`.
fn device_from(pt: &Ptree) -> DeviceModel {
    let get = |name: &str, default: &str| pt.get_str(name, default);
    DeviceModel {
        id: 0,
        name: get("name", ""),
        address: get("address", ""),
        port: qtcompat::to_int(&get("port", "5250")).unwrap_or(0),
        username: get("username", ""),
        password: get("password", ""),
        description: get("description", ""),
        version: String::new(),
        shadow: get("shadow", "No"),
        channels: 0,
        channel_formats: String::new(),
        preview_channel: qtcompat::to_int(&get("previewchannel", "0")).unwrap_or(0),
        locked_channel: qtcompat::to_int(&get("lockedchannel", "0")).unwrap_or(0),
        template_path: String::new(),
        media_path: String::new(),
        server_path: String::new(),
    }
}

/// The model inserted for an imported server: the paths are not in the file.
pub fn imported_model(model: &DeviceModel) -> DeviceModel {
    DeviceModel {
        id: 0,
        version: String::new(),
        channels: 0,
        channel_formats: String::new(),
        template_path: String::new(),
        media_path: String::new(),
        server_path: String::new(),
        ..model.clone()
    }
}

/// How a dialog ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Closed {
    /// OK.
    Accepted,
    /// Cancel.
    Rejected,
}

fn red_border(ui: &mut Ui, bad: bool) {
    if bad {
        let style = ui.style_mut();
        style.visuals.widgets.inactive.bg_stroke =
            egui::Stroke::new(1.0, Color32::from_rgb(178, 34, 34));
        style.visuals.widgets.hovered.bg_stroke =
            egui::Stroke::new(1.0, Color32::from_rgb(178, 34, 34));
    }
}

/// A field filling its grid cell, 22 px high, red-bordered when `bad`.
fn grid_field(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    bad: bool,
    password: bool,
) -> egui::Response {
    ui.scope(|ui| {
        red_border(ui, bad);
        ui.add_sized(
            [ui.available_width(), 22.0],
            caspar_common::text_field::TextField::singleline(text)
                .hint_text(hint)
                .password(password),
        )
    })
    .inner
}

/// The Device dialog as a window.
pub struct DeviceDialog {
    /// The fields.
    pub form: DeviceForm,
    prompt: Option<Prompt>,
    /// The file dialog is the host's: the field it fills.
    pub browse: Option<Browse>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Which folder a Browse button picks.
pub enum Browse {
    /// Template folder.
    TemplatePath,
    /// Media folder.
    MediaPath,
    /// Server folder.
    ServerPath,
}

impl DeviceDialog {
    /// A dialog over this form.
    pub fn new(form: DeviceForm) -> Self {
        DeviceDialog {
            form,
            prompt: None,
            browse: None,
        }
    }

    /// `Some` once the dialog closes.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        backend: &dyn SettingsBackend,
        services: &mut dyn SettingsServices,
    ) -> Option<Closed> {
        self.run_browse(services);
        if let Some(prompt) = self.prompt.as_mut() {
            if prompt
                .show(ui.ctx(), ui.scope_id().with("device prompt"))
                .is_some()
            {
                self.prompt = None;
            }
        }

        let mut closed = None;
        // DeviceDialog.ui's QGridLayout, column by column as Qt sizes it:
        // ServerBig.png (rows 0-1), the right-aligned labels, the fields,
        // "Port", the port field and the tool buttons, 6 px apart.
        use caspar_common::qt_grid::{Col, QtGrid};
        let mut grid = QtGrid::new(
            ui,
            &[
                Col::Fixed(64.0),
                Col::Labels(&[
                    "Name",
                    "Address",
                    "Description",
                    "Username",
                    "Password",
                    "Template path",
                    "Media path",
                    "Server path",
                ]),
                Col::Fill,
                Col::Labels(&["Port"]),
                Col::Fixed(65.0),
                Col::Fixed(21.0),
            ],
        );
        let right = egui::Align::Max;
        let picture_top = grid.y();
        let ok;
        {
            let form = &mut self.form;
            let browse = &mut self.browse;
            // Rows 0 and 1 share the picture's 64 px.
            grid.row(ui, 30.0, |r| {
                let rect = r.rect(0, 1).with_max_y(picture_top + 64.0);
                r.in_rect(rect, egui::Layout::top_down(egui::Align::Min), |ui| {
                    big_picture(ui, SERVER_BIG)
                });
                r.label(1, "Name", right);
                let name_bad = form.name.is_empty() || !form.name_free(backend);
                r.cell(2, 4, |ui| {
                    // lineEditDeviceName has the focus when the dialog opens.
                    if caspar_common::os_window::focus_on_open(grid_field(
                        ui,
                        &mut form.name,
                        "",
                        name_bad,
                        false,
                    ))
                    .changed()
                    {
                        form.name = filter_name(&form.name);
                    }
                });
            });
            grid.row(ui, 28.0, |r| {
                r.label(1, "Address", right);
                let address_bad = form.address.is_empty() || !form.address_free(backend);
                r.cell(2, 1, |ui| {
                    grid_field(
                        ui,
                        &mut form.address,
                        "IP address / Hostname",
                        address_bad,
                        false,
                    )
                });
                r.label(3, "Port", right);
                r.cell(4, 1, |ui| {
                    // DeviceDialog.ui: the port is Qt::ClickFocus and Test
                    // Connection Qt::NoFocus, so Tab passes over both.
                    caspar_common::focus::click_focus(ui, |ui| {
                        ui.add_sized(
                            [ui.available_width(), 22.0],
                            caspar_common::text_field::TextField::singleline(&mut form.port)
                                .hint_text(DeviceForm::PORT_PLACEHOLDER),
                        )
                    });
                });
                r.cell(5, 1, |ui| {
                    // toolButtonTestConnection: TestConnection.png, no text.
                    let look = caspar_common::images::ToolButtonLook::from_visuals(ui.visuals());
                    if caspar_common::images::no_focus_tool_button(
                        ui,
                        true,
                        egui::vec2(21.0, 21.0),
                        TEST_CONNECTION,
                        TEST_CONNECTION,
                        "Test Connection",
                        look,
                    )
                    .clicked()
                    {
                        let port = if form.port.is_empty() {
                            None
                        } else {
                            Some(qtcompat::to_int(&form.port).unwrap_or(0))
                        };
                        services.test_connection(&form.address, port);
                    }
                });
            });
            for (label, text, password) in [
                ("Description", &mut form.description, false),
                ("Username", &mut form.username, false),
                ("Password", &mut form.password, true),
            ] {
                grid.row(ui, 22.0, |r| {
                    r.label(1, label, right);
                    r.cell(2, 4, |ui| grid_field(ui, text, "Optional", false, password));
                });
            }
            let browse_row = |grid: &mut QtGrid,
                              ui: &mut Ui,
                              label: &str,
                              text: &mut String,
                              hint: &str,
                              tip: &str,
                              which: Browse,
                              browse: &mut Option<Browse>| {
                grid.row(ui, 22.0, |r| {
                    r.label(1, label, right);
                    r.cell(2, 3, |ui| grid_field(ui, text, hint, false, false));
                    r.cell(5, 1, |ui| {
                        // A QToolButton: the text and a 1 px frame.
                        ui.spacing_mut().button_padding.x = 1.0;
                        // The browse buttons are Qt::NoFocus in DeviceDialog.ui.
                        if caspar_common::focus::no_focus_button(
                            ui,
                            egui::Button::new("...").min_size(ui.available_size()),
                        )
                        .qt_tooltip(tip)
                        .clicked()
                        {
                            *browse = Some(which);
                        }
                    });
                });
            };
            browse_row(
                &mut grid,
                ui,
                "Template path",
                &mut form.template_path,
                "Optional - path to template files",
                "Browse for template folder",
                Browse::TemplatePath,
                browse,
            );
            browse_row(
                &mut grid,
                ui,
                "Media path",
                &mut form.media_path,
                "Optional - path to media files",
                "Browse for media folder",
                Browse::MediaPath,
                browse,
            );
            grid.row(ui, 22.0, |r| {
                r.cell(2, 2, |ui| {
                    let mut on = form.preview;
                    if caspar_widgets::checkbox(
                        ui,
                        &mut on,
                        "Preview on channel (requires restart)",
                    )
                    .changed()
                    {
                        form.set_preview(on);
                    }
                });
                r.cell(4, 2, |ui| {
                    ui.add_enabled_ui(form.preview, |ui| {
                        let width = ui.available_width();
                        ui.add(
                            caspar_widgets::SpinBox::new(&mut form.preview_channel)
                                .range(1..=99)
                                .width(width),
                        )
                    });
                });
            });
            grid.row(ui, 22.0, |r| {
                r.cell(2, 2, |ui| {
                    let mut on = form.locked;
                    if caspar_widgets::checkbox(ui, &mut on, "Locked on channel").changed() {
                        form.set_locked(on);
                    }
                });
                r.cell(4, 2, |ui| {
                    ui.add_enabled_ui(form.locked, |ui| {
                        let width = ui.available_width();
                        ui.add(
                            caspar_widgets::SpinBox::new(&mut form.locked_channel)
                                .range(1..=99)
                                .width(width),
                        )
                    });
                });
            });
            grid.row(ui, 19.0, |r| {
                r.cell(2, 2, |ui| {
                    caspar_widgets::checkbox(ui, &mut form.shadow, "Shadow server")
                });
            });
            // The .ui's lone OK (Qt::NoFocus, Alt+O); Esc rejects. The C++
            // dialog has no Cancel button: the title bar's close box and Esc
            // cancel. Server path was added under it.
            let keys = self.prompt.is_none();
            ok = grid.row(ui, 23.0, |r| {
                let rect = r.rect(0, 6);
                r.in_rect(rect, egui::Layout::top_down(egui::Align::Min), |ui| {
                    ok_row_keys(ui, keys)
                })
            });
            grid.space(1.0);
            browse_row(
                &mut grid,
                ui,
                "Server path",
                &mut form.server_path,
                "Optional - casparcg.exe, or the folder holding it",
                "Browse for server executable",
                Browse::ServerPath,
                browse,
            );
            grid.finish(ui);
        }
        match ok {
            Some(true) => match self.form.accept(backend) {
                Ok(()) => closed = Some(Closed::Accepted),
                Err(Refused::Silent) => {}
                Err(Refused::Message(title, text)) => {
                    // `setIconPixmap(Attention.png)`.
                    self.prompt = Some(Prompt::attention(&title, text))
                }
            },
            Some(false) => closed = Some(Closed::Rejected),
            None => {}
        }
        closed
    }

    /// What the host's folder or file picker chose.
    /// The Browse buttons (`browseTemplatePath` and the others): the picker
    /// starts at what is typed, and a cancelled picker changes nothing.
    /// Asked each frame until the picker answers.
    pub fn run_browse(&mut self, services: &mut dyn SettingsServices) {
        let chosen = match self.browse {
            None => return,
            Some(Browse::TemplatePath) => {
                services.choose_directory("Select Template Folder", &self.form.template_path)
            }
            Some(Browse::MediaPath) => {
                services.choose_directory("Select Media Folder", &self.form.media_path)
            }
            Some(Browse::ServerPath) => services.choose_file(
                "Select CasparCG Server Executable",
                &self.form.server_path,
                "Executables (*.exe);;All Files (*)",
            ),
        };
        match chosen {
            std::task::Poll::Pending => {}
            std::task::Poll::Ready(Some(path)) if !path.is_empty() => self.browsed(path),
            std::task::Poll::Ready(_) => self.browse = None,
        }
    }

    /// Takes the folder the host picked.
    pub fn browsed(&mut self, path: String) {
        match self.browse.take() {
            Some(Browse::TemplatePath) => self.form.template_path = path,
            Some(Browse::MediaPath) => self.form.media_path = path,
            Some(Browse::ServerPath) => self.form.server_path = path,
            None => {}
        }
    }

    /// The answer to a Test Connection, as the original reports it: only a
    /// success says anything.
    pub fn connection_tested(&mut self, address: &str, port: i32, connected: bool) {
        if connected {
            // `setIconPixmap(Information.png)`.
            self.prompt = Some(Prompt::information_picture(
                "Test Connection",
                format!("Successfully connected to CasparCG server: {address}:{port}"),
            ));
        }
    }

    /// Whether a question is waiting for an answer.
    pub fn answer_pending(&self) -> bool {
        self.prompt.is_some()
    }
}

/// The OSC Output dialog.
pub struct OscOutputDialog {
    /// The fields.
    pub form: OscOutputForm,
    prompt: Option<Prompt>,
}

impl OscOutputDialog {
    /// A dialog over this form.
    pub fn new(form: OscOutputForm) -> Self {
        OscOutputDialog { form, prompt: None }
    }

    /// Draws the dialog; `Some` when it closed.
    pub fn ui(&mut self, ui: &mut Ui, backend: &dyn SettingsBackend) -> Option<Closed> {
        if let Some(prompt) = self.prompt.as_mut() {
            if prompt
                .show(ui.ctx(), ui.scope_id().with("osc prompt"))
                .is_some()
            {
                self.prompt = None;
            }
        }
        let form = &mut self.form;
        // OscOutputDialog.ui's QGridLayout: ServerBig.png (rows 0-1), the
        // right-aligned labels, the address, "Port", the port; OK under the
        // port, as wide as its column.
        use caspar_common::qt_grid::{Col, QtGrid};
        let mut grid = QtGrid::new(
            ui,
            &[
                Col::Fixed(64.0),
                Col::Labels(&["Name", "Address", "Description"]),
                Col::Fill,
                Col::Fixed(62.0),
                Col::Fill,
            ],
        );
        let right = egui::Align::Max;
        let picture_top = grid.y();
        grid.row(ui, 30.0, |r| {
            let rect = r.rect(0, 1).with_max_y(picture_top + 64.0);
            r.in_rect(rect, egui::Layout::top_down(egui::Align::Min), |ui| {
                big_picture(ui, SERVER_BIG)
            });
            r.label(1, "Name", right);
            let name_bad = form.name.is_empty() || !form.name_free(backend);
            r.cell(2, 3, |ui| {
                // lineEditDeviceName has the focus when the dialog opens.
                if caspar_common::os_window::focus_on_open(grid_field(
                    ui,
                    &mut form.name,
                    "",
                    name_bad,
                    false,
                ))
                .changed()
                {
                    form.name = filter_name(&form.name);
                }
            });
        });
        grid.row(ui, 28.0, |r| {
            r.label(1, "Address", right);
            let address_bad = form.address.is_empty() || !form.address_free(backend);
            r.cell(2, 1, |ui| {
                grid_field(
                    ui,
                    &mut form.address,
                    "IP address / Hostname",
                    address_bad,
                    false,
                )
            });
            r.label(3, "Port", right);
            r.cell(4, 1, |ui| {
                // OscOutputDialog.ui: the port is Qt::ClickFocus.
                caspar_common::focus::click_focus(ui, |ui| {
                    grid_field(
                        ui,
                        &mut form.port,
                        OscOutputForm::PORT_PLACEHOLDER,
                        false,
                        false,
                    )
                })
            });
        });
        grid.row(ui, 22.0, |r| {
            r.label(1, "Description", right);
            r.cell(2, 3, |ui| {
                grid_field(ui, &mut form.description, "Optional", false, false)
            });
        });
        let mut closed = None;
        // The .ui's lone OK (Qt::NoFocus, Alt+O); Esc rejects. The C++ dialog
        // has no Cancel button: the title bar's close box and Esc cancel.
        let keys = self.prompt.is_none();
        let ok = grid.row(ui, 23.0, |r| {
            let rect = r.rect(4, 1);
            r.in_rect(rect, egui::Layout::top_down(egui::Align::Min), |ui| {
                let size = egui::vec2(ui.available_width(), 23.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                ok_row_sized(ui, keys, size)
            })
        });
        grid.finish(ui);
        match ok {
            Some(true) => match self.form.accept(backend) {
                Ok(()) => closed = Some(Closed::Accepted),
                Err(Refused::Silent) => {}
                Err(Refused::Message(title, text)) => {
                    // `setIconPixmap(Attention.png)`.
                    self.prompt = Some(Prompt::attention(&title, text))
                }
            },
            Some(false) => closed = Some(Closed::Rejected),
            None => {}
        }
        closed
    }
}

/// The Import CasparCG Servers dialog: every server in the file, pick some.
pub struct ImportDeviceDialog {
    /// The devices in the file.
    pub models: Vec<DeviceModel>,
    /// Which devices are ticked.
    pub selected: Vec<bool>,
    /// Why the file could not be read, in the original's exception text.
    pub error: Option<String>,
}

impl ImportDeviceDialog {
    /// A dialog listing the devices in this export file.
    pub fn new(file_text: &str) -> Self {
        let (models, error) = match parse_import_file(file_text) {
            Ok(models) => (models, None),
            Err(e) => (Vec::new(), Some(e.to_string())),
        };
        let selected = vec![false; models.len()];
        ImportDeviceDialog {
            models,
            selected,
            error,
        }
    }

    /// `getDevice`: the selected servers, in file order.
    pub fn chosen(&self) -> Vec<DeviceModel> {
        self.models
            .iter()
            .zip(&self.selected)
            .filter(|(_, on)| **on)
            .map(|(m, _)| m.clone())
            .collect()
    }

    /// Draws the dialog; `Some` when it closed.
    pub fn ui(&mut self, ui: &mut Ui) -> Option<Closed> {
        let mut closed = None;
        if let Some(error) = &self.error {
            ui.label(error);
        }
        // treeWidgetDevice is one Tab stop with the focus when the dialog
        // opens; its rows take clicks, not the focus. In the .ui's grid it
        // fills the dialog above the OK row: framed, the icon column 25 px,
        // Name 150, Description the rest.
        let ok = caspar_common::dialog::push_button_size(
            ui,
            "OK",
            egui::vec2(77.0, 23.0),
            caspar_common::dialog::PushKind::Plain,
        );
        let height =
            (ui.available_height() - ok.y - caspar_common::dialog::QT_LAYOUT_SPACING).max(100.0);
        let width = ui.available_width();
        let rest = ui.visuals().widgets.inactive;
        let mut tree_rect = egui::Rect::NOTHING;
        egui::Frame::new()
            .inner_margin(1.0)
            .fill(ui.visuals().extreme_bg_color)
            .stroke(rest.bg_stroke)
            .show(ui, |ui| {
                ui.set_width(width - 2.0);
                ui.set_height(height - 2.0);
                let tree = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(height - 2.0)
                    .show_qt(ui, |ui| {
                        let description = (ui.available_width() - 25.0 - 150.0).max(60.0);
                        egui::Grid::new("import grid")
                            .striped(true)
                            .num_columns(3)
                            .spacing([0.0, 0.0])
                            .min_row_height(caspar_common::dialog::qt_line_height(ui))
                            .show(ui, |ui| {
                                ui.add_sized([25.0, 23.0], egui::Label::new(""));
                                for (text, w) in [("Name", 150.0), ("Description", description)] {
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(w, 23.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_size(egui::vec2(w, 23.0));
                                            ui.add_space(4.0);
                                            ui.label(text);
                                        },
                                    );
                                }
                                ui.end_row();
                                for (i, model) in self.models.iter().enumerate() {
                                    server_icon(ui);
                                    let response = ui.add(
                                        egui::Button::selectable(
                                            self.selected[i],
                                            (model.name.as_str(), egui::Atom::grow()),
                                        )
                                        .min_size(egui::vec2(150.0, 0.0))
                                        .sense(egui::Sense::CLICK),
                                    );
                                    if response.clicked() {
                                        let extend = ui.input(|input| {
                                            input.modifiers.command || input.modifiers.shift
                                        });
                                        if !extend {
                                            let keep = !self.selected[i];
                                            self.selected.iter_mut().for_each(|s| *s = false);
                                            self.selected[i] = keep;
                                        } else {
                                            self.selected[i] = !self.selected[i];
                                        }
                                    }
                                    ui.label(&model.description);
                                    ui.end_row();
                                }
                            });
                    });
                tree_rect = tree.inner_rect;
            });
        caspar_common::os_window::focus_on_open(caspar_common::focus::tab_stop(
            ui,
            tree_rect,
            ui.scope_id().with("import-device-tree"),
            "Servers",
        ));
        match ok_row_sized(ui, true, ok) {
            Some(true) => closed = Some(Closed::Accepted),
            Some(false) => closed = Some(Closed::Rejected),
            None => {}
        }
        closed
    }
}

/// The icon column of the server, OSC output and import lists:
/// `ServerSmall.png` (`treeItem->setIcon(...)`) in a 25 px column.
pub fn server_icon(ui: &mut Ui) {
    ui.allocate_ui(egui::vec2(25.0, 16.0), |ui| {
        ui.set_min_width(25.0);
        if let Some(image) =
            caspar_common::images::image_sized(ui.ctx(), SERVER_ICON, egui::vec2(16.0, 16.0))
        {
            ui.add(image);
        }
    });
}

/// The server and OSC output rows' icon.
pub const SERVER_ICON: &str = "ServerSmall.png";

/// The server and OSC output dialogs' big picture (`labelDeviceIcon` in
/// both `.ui` files).
pub const SERVER_BIG: &str = "ServerBig.png";

/// The server dialog's Test Connection button picture.
pub const TEST_CONNECTION: &str = "TestConnection.png";

/// A dialog's `QLabel` picture at its own size (64x64 for ServerBig.png),
/// with the grid layout's margin to the fields beside it.
pub fn big_picture(ui: &mut Ui, name: &str) {
    if let Some(texture) = caspar_common::images::texture(ui.ctx(), name) {
        let size = texture.resolution_vec2();
        ui.add(egui::Image::new((texture.id(), size)).fit_to_exact_size(size));
        ui.add_space(6.0);
    }
}

/// The `.ui` dialogs' OK row: `Some(true)` for OK (click or Alt+O),
/// `Some(false)` for Esc (`QDialog::reject`), when `keys` is set.
fn ok_row_keys(ui: &mut Ui, keys: bool) -> Option<bool> {
    ok_row_sized(ui, keys, egui::Vec2::ZERO)
}

/// [`ok_row_keys`] with OK at least `size` (a `.ui` OK that fills its
/// grid column).
fn ok_row_sized(ui: &mut Ui, keys: bool, size: egui::Vec2) -> Option<bool> {
    let row = caspar_common::button_box::FixedRow::new()
        .stretch()
        .no_focus_button("&OK");
    let r = caspar_common::dialog::fixed_row_sized(ui, &row, &|_| true, keys, false, size);
    if r.clicked.is_some() {
        Some(true)
    } else if r.rejected {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MemoryBackend;

    fn backend_with_server() -> MemoryBackend {
        let mut backend = MemoryBackend::new();
        backend.insert_device(&DeviceModel {
            name: "Main".into(),
            address: "10.0.0.5".into(),
            port: 5250,
            ..Default::default()
        });
        backend
    }

    /// The textured pictures one frame of `draw` paints, by size.
    fn pictures(mut draw: impl FnMut(&mut Ui)) -> Vec<egui::Vec2> {
        let ctx = egui::Context::default();
        let mut found = Vec::new();
        for _ in 0..2 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| draw(ui));
            output.textures_delta.clear();
            found = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                        Some(m.calc_bounds().size())
                    }
                    egui::Shape::Rect(r) if r.fill_texture_id() != egui::TextureId::default() => {
                        Some(r.rect.size())
                    }
                    _ => None,
                })
                .collect();
        }
        found
    }

    /// Item 362: ServerBig.png at 64x64 left of both dialogs' fields, and
    /// Test Connection is TestConnection.png (16x16) with no text.
    #[test]
    fn server_dialogs_show_the_big_server_picture() {
        let backend = backend_with_server();
        let mut services = crate::mock::RecordingServices::default();
        let mut device = DeviceDialog::new(DeviceForm::default());
        let shown = pictures(|ui| {
            let _ = device.ui(ui, &backend, &mut services);
        });
        assert!(shown.contains(&egui::vec2(64.0, 64.0)), "{shown:?}");
        assert!(shown.contains(&egui::vec2(16.0, 16.0)), "{shown:?}");
        let mut osc = OscOutputDialog::new(OscOutputForm::default());
        let shown = pictures(|ui| {
            let _ = osc.ui(ui, &backend);
        });
        assert_eq!(shown, vec![egui::vec2(64.0, 64.0)]);
    }

    #[test]
    fn a_new_server_needs_a_free_name_and_address() {
        let backend = backend_with_server();
        let mut form = DeviceForm::default();
        assert_eq!(form.accept(&backend), Err(Refused::Silent));
        form.name = "Main".into();
        form.address = "10.0.0.6".into();
        assert_eq!(form.accept(&backend), Err(Refused::Silent));
        form.name = "Backup".into();
        form.address = "10.0.0.5".into();
        assert_eq!(form.accept(&backend), Err(Refused::Silent));
        form.address = "10.0.0.6".into();
        assert_eq!(form.accept(&backend), Ok(()));
        // Editing never checks.
        let edit = DeviceForm::edit(&backend.device_by_name("Main").unwrap());
        assert_eq!(edit.accept(&backend), Ok(()));
        assert_eq!(edit.title(), "Edit CasparCG Server");
    }

    #[test]
    fn the_port_placeholder_is_the_port_when_empty() {
        let mut form = DeviceForm {
            name: "A".into(),
            address: "h".into(),
            ..Default::default()
        };
        assert_eq!(form.new_model().port, 5250);
        form.port = "6000".into();
        assert_eq!(form.new_model().port, 6000);
        form.port = "x".into();
        assert_eq!(form.new_model().port, 0);
    }

    #[test]
    fn channels_are_zero_unless_ticked_and_reset_when_unticked() {
        let mut form = DeviceForm::default();
        assert_eq!(form.preview_channel_value(), 0);
        form.set_preview(true);
        form.preview_channel = 4;
        assert_eq!(form.preview_channel_value(), 4);
        form.set_preview(false);
        assert_eq!(form.preview_channel, 2);
        form.set_locked(true);
        form.locked_channel = 3;
        form.set_locked(false);
        assert_eq!(form.locked_channel, 1);
        assert_eq!(form.locked_channel_value(), 0);
    }

    #[test]
    fn editing_keeps_what_the_server_reported() {
        let existing = DeviceModel {
            id: 7,
            name: "Main".into(),
            version: "2.4.0".into(),
            channels: 2,
            channel_formats: "1080i5000,PAL".into(),
            shadow: "Yes".into(),
            preview_channel: 0,
            locked_channel: 2,
            ..Default::default()
        };
        let form = DeviceForm::edit(&existing);
        assert!(form.shadow && !form.preview && form.locked);
        assert_eq!(form.preview_channel, 2);
        let updated = form.updated_model(&existing);
        assert_eq!(updated.id, 7);
        assert_eq!(updated.version, "2.4.0");
        assert_eq!(updated.channels, 2);
        assert_eq!(updated.locked_channel, 2);
        assert_eq!(updated.shadow, "Yes");
    }

    // difference: panel-settings/name-fields-filter-however-text-arrives
    #[test]
    fn names_lose_commas_and_colons() {
        assert_eq!(filter_name("a,b:c"), "abc");
        // Pasted text too, not only typing.
        assert_eq!(filter_name("Studio, A:1"), "Studio A1");
    }

    #[test]
    fn osc_outputs_check_the_same_way() {
        let mut backend = MemoryBackend::new();
        backend.insert_osc_output(&OscOutputModel {
            name: "Lights".into(),
            address: "10.0.0.9".into(),
            port: 7250,
            ..Default::default()
        });
        let form = OscOutputForm {
            name: "Lights".into(),
            address: "10.0.0.1".into(),
            ..Default::default()
        };
        assert_eq!(form.accept(&backend), Err(Refused::Silent));
        let form = OscOutputForm {
            name: "Sound".into(),
            address: "10.0.0.1".into(),
            ..Default::default()
        };
        assert_eq!(form.accept(&backend), Ok(()));
        assert_eq!(form.model(0).port, 7250);
        assert_eq!(
            OscOutputForm::edit(&backend.osc_outputs()[0]).title(),
            "Edit OSC Output"
        );
    }

    // difference: panel-settings/importing-servers-keeps-boost-property-tree
    #[test]
    fn import_reads_servers_with_defaults() {
        let xml = r#"<?xml version="1.0"?>
<servers>
  <server>
    <name>Main</name>
    <address>10.0.0.5</address>
    <port>5251</port>
    <shadow>Yes</shadow>
    <previewchannel>2</previewchannel>
  </server>
  <!-- the backup -->
  <server>
    <name>Backup</name>
    <address>10.0.0.6</address>
    <description>Spare</description>
  </server>
</servers>"#;
        let models = parse_import_file(xml).unwrap();
        assert_eq!(models.len(), 3);
        assert_eq!(models[0].name, "Main");
        assert_eq!(models[0].port, 5251);
        assert_eq!(models[0].shadow, "Yes");
        assert_eq!(models[0].preview_channel, 2);
        // The comment, as property_tree hands it back.
        assert_eq!(models[1].name, "");
        assert_eq!(models[1].port, 5250);
        assert_eq!(models[1].shadow, "No");
        assert_eq!(models[2].port, 5250);
        assert_eq!(models[2].description, "Spare");
        // What the original throws (and does not catch).
        assert_eq!(
            parse_import_file("not xml").unwrap_err().to_string(),
            "<unspecified file>(1): expected <"
        );
        assert_eq!(
            parse_import_file("<other/>").unwrap_err().to_string(),
            "No such node (servers)"
        );
        // An attribute on <servers> is a blank server whose fields it names.
        let attrs = parse_import_file(r#"<servers name="A" port="1"><server/></servers>"#).unwrap();
        assert_eq!(attrs.len(), 2);
        assert_eq!((attrs[0].name.as_str(), attrs[0].port), ("A", 1));
        let broken = ImportDeviceDialog::new("<servers><server></servers");
        assert!(broken.models.is_empty());
        assert!(broken.error.is_some());

        let mut dialog = ImportDeviceDialog::new(xml);
        dialog.selected[2] = true;
        assert_eq!(dialog.chosen().len(), 1);
        assert_eq!(imported_model(&dialog.chosen()[0]).name, "Backup");
    }
}

#[cfg(test)]
mod tab_order_tests {
    use super::*;
    use crate::mock::{MemoryBackend, RecordingServices};

    /// The Tab stops in the C++ dialogs (dialog_behaviour.golden): the
    /// fields and check boxes only; OK and Cancel are `Qt::NoFocus`.
    #[test]
    fn server_dialog_tab_order_is_qts() {
        let backend = MemoryBackend::new();
        let mut services = RecordingServices::default();
        let mut dialog = DeviceDialog::new(DeviceForm::default());
        let ctx = egui::Context::default();
        let chain = caspar_common::focus::tab_chain(
            &ctx,
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    dialog.ui(ui, &backend, &mut services);
                });
            },
            40,
        );
        let f = "?";
        assert_eq!(
            chain,
            [
                f,
                f,
                f,
                f,
                f,
                f,
                f, // name, address, description, user, password, paths
                "Preview on channel (requires restart)",
                "Locked on channel",
                "Shadow server",
                f, // server path
            ]
        );
    }

    #[test]
    fn osc_output_dialog_tab_order_is_qts() {
        let backend = MemoryBackend::new();
        let mut dialog = OscOutputDialog::new(OscOutputForm::default());
        let ctx = egui::Context::default();
        let chain = caspar_common::focus::tab_chain(
            &ctx,
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    dialog.ui(ui, &backend);
                });
            },
            40,
        );
        // Name, address, description: the port is Qt::ClickFocus.
        assert_eq!(chain, ["?", "?", "?"]);
    }

    #[test]
    fn import_dialog_tab_order_is_qts() {
        let mut dialog = ImportDeviceDialog::new("<servers></servers>");
        let ctx = egui::Context::default();
        let chain = caspar_common::focus::tab_chain(
            &ctx,
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    dialog.ui(ui);
                });
            },
            40,
        );
        // The tree only, focused on open; OK is Qt::NoFocus.
        assert_eq!(chain, ["Servers"]);
    }
}
