//! Edit a CasparCG server's casparcg.config (ServerConfigDialog).
//!
//! On the left the file's parts - the settings pages, the AMCP ports, the
//! channels with their outputs and producers, custom video modes - and on the
//! right the settings of the one chosen. Below, what the server would make of
//! the file, and the file exactly as it will be written.
//!
//! The settings, their values and the checks are `ServerConfigSchema`, the
//! file handling `ServerConfigXml` (both in caspar-common); here they are
//! reached through [`ServerConfigApi`], which
//! [`crate::rules::CommonServerConfig`] implements over them. Starting and stopping the server is
//! [`ServerHost`] (`ServerProcessControl`, `ServerReleases::configBackupName`).
//!
//! Source: src/Widgets/ServerConfigDialog.{h,cpp}, ServerConfigFile.{h,cpp}.

use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
use egui::{Color32, RichText, Ui};

use crate::modal::{Answer, Buttons, Prompt};

/// `ServerConfigSchema::Version`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Version {
    /// CasparCG Server 2.4.
    V24 = 0,
    /// CasparCG Server 2.5.
    V25 = 1,
    /// The master branch.
    Master = 2,
}

impl Version {
    /// Every version, oldest first.
    pub const ALL: [Version; 3] = [Version::V24, Version::V25, Version::Master];

    /// `ServerConfigSchema::versionText`.
    pub fn text(self) -> &'static str {
        caspar_common::server_config_schema::version_text(self.to_common())
    }

    /// From what the server reports ("2.5.0 7a5e4e2 Stable") or a folder
    /// name. Newer than 2.5 reads what master reads; anything unrecognised is
    /// treated as the newest.
    pub fn from_text(text: &str) -> Version {
        Version::from_common(caspar_common::server_config_schema::version_from_text(text))
    }

    /// Converts from `caspar-common`'s version.
    pub fn from_common(version: caspar_common::server_config_schema::Version) -> Version {
        use caspar_common::server_config_schema::Version as C;
        match version {
            C::V24 => Version::V24,
            C::V25 => Version::V25,
            C::Master => Version::Master,
        }
    }

    /// This version in `caspar-common`'s terms.
    pub fn to_common(self) -> caspar_common::server_config_schema::Version {
        use caspar_common::server_config_schema::Version as C;
        match self {
            Version::V24 => C::V24,
            Version::V25 => C::V25,
            Version::Master => C::Master,
        }
    }
}

/// `ServerConfigSchema::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    /// On/off.
    Bool,
    /// Whole number.
    Int,
    /// Decimal number.
    Float,
    /// Free text.
    Text,
    /// File or folder path.
    Path,
    /// One of a list of values.
    Enum,
    /// A video mode.
    VideoMode,
    /// Host name.
    Host,
    /// IPv4 address.
    IPv4,
    /// Port number.
    Port,
    /// Time span.
    Timespan,
    /// An element that is either there or not.
    Presence,
}

/// `ServerConfigSchema::Field`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// Path of the element, relative to its owner.
    pub path: String,
    /// Value type.
    pub kind: FieldType,
    /// Default value as text.
    pub default_text: String,
    /// Allowed values for an enum.
    pub values: Vec<String>,
    /// First server version that has it.
    pub since: Version,
    /// Label.
    pub label: String,
    /// Help text.
    pub help: String,
    /// Whether the element must be there.
    pub required: bool,
    /// Whether digit groups are kept when writing.
    pub keep_groups: bool,
    /// Whether values are case sensitive.
    pub case_sensitive: bool,
    /// Section heading it is shown under.
    pub section: String,
}

/// `ServerConfigSchema::Page`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Page kind.
    pub kind: String,
    /// Page title.
    pub title: String,
}

/// `ServerConfigSchema::Problem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Whether the server refuses to start with this problem.
    pub stops_server: bool,
    /// Where the problem is.
    pub where_: String,
    /// What is wrong.
    pub text: String,
}

/// `ServerConfigXml::Document`, with nodes as handles.
#[derive(Clone, Debug, PartialEq)]
pub struct Document<N> {
    /// Whether the document parsed.
    pub ok: bool,
    /// Parse error text.
    pub error: String,
    /// Line of the parse error.
    pub error_line: i32,
    /// The root element.
    pub root: Option<N>,
    /// Comments before the root element, written back as read.
    pub before: Vec<N>,
    /// Comments after the root element.
    pub after: Vec<N>,
}

impl<N> Default for Document<N> {
    fn default() -> Self {
        Document {
            ok: false,
            error: String::new(),
            error_line: 0,
            root: None,
            before: Vec::new(),
            after: Vec::new(),
        }
    }
}

/// `ServerConfigXml` and `ServerConfigSchema`. Nodes are handles into a tree
/// the implementation owns, so a node can be changed through a shared
/// reference, as the original changes them through `shared_ptr`.
pub trait ServerConfigApi {
    /// An element of the document.
    type Node: Clone + PartialEq + std::fmt::Debug;

    /// Parses a config file.
    fn parse(&self, xml: &str) -> Document<Self::Node>;
    /// Writes a document back to text.
    fn write(&self, document: &Document<Self::Node>) -> String;
    /// An element's name.
    fn name(&self, node: &Self::Node) -> String;
    /// An element's parent.
    fn parent(&self, node: &Self::Node) -> Option<Self::Node>;
    /// The element at a path below this one.
    fn find(&self, node: &Self::Node, path: &str) -> Option<Self::Node>;
    /// The first child with this name.
    fn child(&self, node: &Self::Node, name: &str) -> Option<Self::Node>;
    /// The element children, in file order; none for `None`.
    fn elements(&self, node: Option<&Self::Node>) -> Vec<Self::Node>;
    /// The element at a path, created when missing.
    fn ensure(&self, node: &Self::Node, path: &str) -> Self::Node;
    /// Removes an element.
    fn remove(&self, node: &Self::Node);
    /// Moves an element among its siblings; whether it moved.
    fn move_node(&self, node: &Self::Node, delta: i32) -> bool;
    /// Appends a child element.
    fn append_child(&self, parent: &Self::Node, child: &Self::Node);
    /// The value at a path, and whether it is there.
    fn value(&self, owner: &Self::Node, path: &str) -> (String, bool);
    /// Sets the text at a path.
    fn set_value(&self, owner: &Self::Node, path: &str, text: &str, keep_groups: bool);

    /// The pages of the editor.
    fn pages(&self) -> Vec<Page>;
    /// The fields for an item kind.
    fn fields_for(&self, kind: &str) -> Vec<Field>;
    /// Consumer kinds that can be added.
    fn consumer_kinds(&self) -> Vec<String>;
    /// The label for a consumer kind.
    fn consumer_label(&self, kind: &str) -> String;
    /// The field kind for a consumer element.
    fn consumer_field_kind(&self, element: &str) -> String;
    /// Built-in video modes.
    fn video_modes(&self) -> Vec<String>;
    /// Custom video modes in the document.
    fn custom_modes(&self, root: &Self::Node) -> Vec<String>;
    /// The title of an item.
    fn item_title(&self, item: &Self::Node, kind: &str, number: i32) -> String;
    /// A new item of a kind.
    fn new_item(&self, kind: &str, root: &Self::Node, context: Option<&Self::Node>) -> Self::Node;
    /// The text of a new, minimal config.
    fn starter_config(&self) -> String;
    /// Checks the document for problems.
    fn check(
        &self,
        document: &Document<Self::Node>,
        version: Version,
        windows: bool,
    ) -> Vec<Problem>;
}

/// The files and the server process (`ServerProcessControl`, `QFile`).
pub trait ServerHost {
    /// The executable for a server path set in Settings, or "".
    fn server_executable_for(&self, server_path: &str) -> String;
    /// The folder a path is in.
    fn folder_of(&self, path: &str) -> String;
    /// Joins a folder and a file name.
    fn join(&self, folder: &str, name: &str) -> String;
    /// Whether a file exists.
    fn is_file(&self, path: &str) -> bool;
    /// Reads a text file.
    fn read(&self, path: &str) -> Option<String>;
    /// `ServerReleases::configBackupName` for now, in that folder.
    fn backup_name(&self, folder: &str) -> String;
    /// Copies a file; whether it worked.
    fn copy(&mut self, from: &str, to: &str) -> bool;
    /// Writes through a save file; the error text when it fails.
    fn write(&mut self, path: &str, text: &str) -> Result<(), String>;
    /// A path in the OS's own form.
    fn native(&self, path: &str) -> String;
    /// Whether the client can stop and start servers here.
    fn process_control_supported(&self) -> bool;
    /// Whether two paths name the same file.
    fn same_path(&self, a: &str, b: &str) -> bool;
    /// The scanner executable beside a server.
    fn scanner_path_for(&self, executable: &str) -> String;
    /// Whether an executable is running.
    fn is_running(&self, executable: &str) -> bool;
    /// Stop these, then start those; the answer comes back through
    /// [`ServerConfigDialog::restart_finished`] with a problem ("" when fine).
    fn stop_then_start(&mut self, stop: Vec<String>, start: Vec<String>);
    /// Whether this is Windows.
    fn windows(&self) -> bool;
}

/// One list in the tree: what it holds, where it lives, the kind of a new one.
pub struct ListSpec {
    /// Heading in the tree.
    pub heading: &'static str,
    /// Title of the list.
    pub title: &'static str,
    /// Containing element.
    pub container: &'static str,
    /// Kind of each item.
    pub item_kind: &'static str,
    /// Help text.
    pub help: &'static str,
}

/// The lists shown as tree headings.
pub const LISTS: [ListSpec; 5] = [
    ListSpec { heading: "heading:controllers", title: "AMCP ports", container: "controllers", item_kind: "tcp",
        help: "The ports clients connect to. This client uses the one set for the server in Settings (usually 5250)." },
    ListSpec { heading: "heading:osc-clients", title: "OSC clients", container: "osc/predefined-clients", item_kind: "predefined-client",
        help: "Addresses that always get the server's OSC, whether or not they are connected over AMCP." },
    ListSpec { heading: "heading:channels", title: "Channels", container: "channels", item_kind: "channel",
        help: "Channels are numbered by their order here: moving one renumbers the channels after it." },
    ListSpec { heading: "heading:video-modes", title: "Custom video modes", container: "video-modes", item_kind: "custom-mode",
        help: "Formats beyond the built-in ones, for channels and screens. DeckLink outputs cannot run them." },
    ListSpec { heading: "heading:template-hosts", title: "Flash template hosts", container: "template-hosts", item_kind: "template-host",
        help: "Which Flash template host file plays at which video mode. Only read when Flash is on, on Windows." },
];

/// The list spec for a heading.
pub fn list_for(heading: &str) -> Option<&'static ListSpec> {
    LISTS.iter().find(|l| l.heading == heading)
}

/// The Add menu's text for a kind.
pub fn add_label<A: ServerConfigApi + ?Sized>(api: &A, kind: &str) -> String {
    match kind {
        "channel" => "Channel".into(),
        "tcp" => "AMCP Port".into(),
        "predefined-client" => "OSC Client".into(),
        "custom-mode" => "Custom Video Mode".into(),
        "template-host" => "Flash Template Host".into(),
        "producer" => "Producer (plays at startup)".into(),
        "port" => "DeckLink Port (in sync)".into(),
        "fixture" => "Art-Net Fixture".into(),
        _ => api.consumer_label(kind),
    }
}

/// The settings kind of an element found in the file.
pub fn kind_of_item<A: ServerConfigApi + ?Sized>(
    api: &A,
    node: &A::Node,
    list_kind: &str,
) -> String {
    let name = api.name(node);
    match list_kind {
        "consumer" => {
            if api.consumer_kinds().contains(&name) {
                name
            } else {
                "unknown".into()
            }
        }
        "tcp" => {
            if name == "tcp" {
                "tcp".into()
            } else {
                "unknown".into()
            }
        }
        "predefined-client" | "channel" => {
            if name == list_kind {
                list_kind.into()
            } else {
                "unknown".into()
            }
        }
        "custom-mode" => {
            if name == "video-mode" {
                list_kind.into()
            } else {
                "unknown".into()
            }
        }
        // Any element name is read as a template host.
        _ => list_kind.into(),
    }
}

/// One entry of the tree: a settings page, a heading over a list, or one
/// element of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Target<N> {
    /// Item kind.
    pub kind: String,
    /// The element.
    pub node: N,
    /// Number among items of its kind.
    pub number: i32,
    /// Depth in the tree.
    pub depth: usize,
}

/// The choices of a combo editor: (shown, stored), and which is current.
pub fn combo_items(
    field: &Field,
    current: &str,
    present: bool,
    modes: &[String],
) -> (Vec<(String, String)>, usize) {
    let mut items: Vec<(String, String)> = Vec::new();
    if !field.required || field.path == "." {
        items.push((format!("Default ({})", field.default_text), String::new()));
    }
    if field.kind == FieldType::Bool {
        items.push(("Yes".into(), "true".into()));
        items.push(("No".into(), "false".into()));
    } else {
        let values: Vec<String> = if field.kind == FieldType::VideoMode {
            modes.to_vec()
        } else {
            field.values.clone()
        };
        for v in values {
            items.push((v.clone(), v));
        }
    }
    let mut at: i64 = if present && !current.is_empty() {
        -1
    } else {
        0
    };
    if present && !current.is_empty() {
        let normal = if field.kind == FieldType::Bool {
            match current {
                "1" => "true",
                "0" => "false",
                other => other,
            }
        } else {
            current
        };
        for (i, (_, data)) in items.iter().enumerate() {
            let same = if field.kind == FieldType::VideoMode || !field.case_sensitive {
                qtcompat::compare_case_insensitive(data, normal) == std::cmp::Ordering::Equal
            } else {
                data == normal
            };
            if !data.is_empty() && same {
                at = i as i64;
            }
        }
        if at < 0 {
            // Kept as it is, and shown as what it is.
            items.push((
                format!("{current} (not a value the server takes)"),
                current.to_string(),
            ));
            at = items.len() as i64 - 1;
        }
    }
    (items, at.max(0) as usize)
}

/// The label of a form row.
pub fn field_label(field: &Field, version: Version) -> String {
    let mut label = field.label.clone();
    if field.required {
        label.push_str(" *");
    }
    if field.since > version {
        label.push_str(&format!(" ({}+)", field.since.text()));
    }
    label
}

/// The tooltip of a form row.
pub fn field_tip(field: &Field) -> String {
    let mut tip = field.help.clone();
    tip.push_str(&format!(
        "{}In the file as <{}>.",
        if tip.is_empty() { "" } else { "\n\n" },
        field.path
    ));
    if field.since > Version::V24 {
        tip.push_str(&format!(" Read from version {}.", field.since.text()));
    }
    tip
}

/// The Problems tab's title.
pub fn problems_title(problems: &[Problem]) -> String {
    let stops = problems.iter().filter(|p| p.stops_server).count();
    if stops > 0 {
        format!(
            "Problems ({}, {} stopping the server)",
            problems.len(),
            stops
        )
    } else if problems.is_empty() {
        "Problems".into()
    } else {
        format!("Problems ({})", problems.len())
    }
}

/// One line of the Problems list.
pub fn problem_line(problem: &Problem) -> String {
    format!(
        "{}{}: {}",
        if problem.stops_server {
            "Stops the server - "
        } else {
            ""
        },
        problem.where_,
        problem.text
    )
}

/// What a form row edits.
#[derive(Clone, Debug, PartialEq)]
pub enum Editor {
    /// A present/absent check box.
    Presence(bool),
    /// A combo: (shown, stored) entries and the selected index.
    Combo(Vec<(String, String)>, usize),
    /// A line edit.
    Line {
        /// Text.
        text: String,
        /// Placeholder.
        placeholder: String,
        /// Whether a Browse button picks a folder.
        path: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
/// One row of a form.
pub struct FormRow {
    /// The field edited.
    pub field: Field,
    /// Label.
    pub label: String,
    /// Tool tip.
    pub tip: String,
    /// The editor.
    pub editor: Editor,
}

/// The form for a target.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    /// Title.
    pub title: String,
    /// Notes above the rows.
    pub notes_before: Vec<String>,
    /// The rows.
    pub rows: Vec<FormRow>,
    /// Notes below the rows.
    pub notes_after: Vec<String>,
    /// For a heading: the kind its Add button adds.
    pub add_kind: Option<String>,
}

/// The casparcg.config editor.
pub struct ServerConfigDialog<A: ServerConfigApi> {
    /// Device name.
    pub device_name: String,
    /// Server executable.
    pub server_executable: String,
    /// Config file path.
    pub config_path: String,
    /// Server version as reported.
    pub reported_version: String,
    /// The document.
    pub document: Document<A::Node>,
    /// Server version the config is checked against.
    pub version: Version,
    /// Whether there are unsaved changes.
    pub dirty: bool,
    /// Whether a restart is running.
    pub busy: bool,
    /// The tree entries.
    pub targets: Vec<Target<A::Node>>,
    /// The selected entry.
    pub current: Option<usize>,
    /// File label text.
    pub file_label: String,
    /// Result line and whether it is a problem.
    pub result: (String, bool),
    /// Problems found.
    pub problems: Vec<Problem>,
    /// Source text view.
    pub source: String,
    /// The bottom QTabWidget's page: 0 Problems, 1 File as it will be saved.
    bottom_tab: usize,
    prompt: Option<(Prompt, Pending)>,
    refresh_due: Option<std::time::Instant>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Pending {
    Remove,
    SaveWithStops { restart: bool },
    Restart,
    DiscardThen(Then),
    CloseSave,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// What to do after discarding changes.
pub enum Then {
    /// Load the file again.
    Reload,
    /// Open another file.
    OpenOther,
}

/// What the dialog wants from its host after a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Nothing.
    None,
    /// Pick a casparcg.config to open (`QFileDialog::getOpenFileName` with
    /// this caption and Qt filter).
    OpenFile {
        /// Folder to start in.
        start_folder: String,
        /// Caption.
        title: &'static str,
        /// Qt filter.
        filter: &'static str,
    },
    /// Pick a folder for a Path field (relative to the config's folder), with
    /// `getExistingDirectory`'s caption.
    ChooseFolder {
        /// Folder to start in.
        start: String,
        /// Path of the field's owner element.
        owner_path: String,
        /// Caption.
        title: &'static str,
    },
    /// Show a folder in the file manager.
    OpenFolder(String),
    /// Close the dialog.
    Close,
}

impl<A: ServerConfigApi> ServerConfigDialog<A> {
    /// Open Other File's request: the caption and filter the original passes.
    fn open_file_request(host: &dyn ServerHost, config_path: &str) -> Request {
        Request::OpenFile {
            start_folder: host.folder_of(config_path),
            title: "Open casparcg.config",
            filter: "CasparCG config (*.config);;All files (*)",
        }
    }

    /// Opens on the casparcg.config beside the server's executable.
    pub fn open(
        api: &A,
        host: &dyn ServerHost,
        device_name: &str,
        server_path: &str,
        reported_version: &str,
    ) -> Self {
        let server_executable = host.server_executable_for(server_path);
        let reported = reported_version.trim().to_string();
        let version = if !reported.is_empty() {
            Version::from_text(&reported)
        } else if !server_executable.is_empty() {
            let folder = host.folder_of(&server_executable);
            let name = folder
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&folder)
                .to_string();
            Version::from_text(&name)
        } else {
            Version::Master
        };
        let mut dialog = ServerConfigDialog {
            device_name: device_name.to_string(),
            server_executable,
            config_path: String::new(),
            reported_version: reported,
            document: Document::default(),
            version,
            dirty: false,
            busy: false,
            targets: Vec::new(),
            current: None,
            file_label: String::new(),
            result: (String::new(), false),
            problems: Vec::new(),
            source: String::new(),
            bottom_tab: 0,
            prompt: None,
            refresh_due: None,
        };
        if dialog.server_executable.is_empty() {
            dialog.load(api, host, "");
            dialog.say(
                &format!(
                    "No server folder is set for '{device_name}' (Settings \u{2192} Servers). Use Open Other File to edit a casparcg.config."
                ),
                true,
            );
        } else {
            let folder = host.folder_of(&dialog.server_executable);
            let path = host.join(&folder, "casparcg.config");
            dialog.load(api, host, &path);
        }
        dialog
    }

    /// Tool tip for the version combo.
    pub fn version_tip(&self) -> String {
        if self.reported_version.is_empty() {
            "Which server version's settings are shown and checked. The server has not reported its version yet.".into()
        } else {
            format!(
                "Which server version's settings are shown and checked. The server reports {}.",
                self.reported_version
            )
        }
    }

    /// Sets the result line.
    pub fn say(&mut self, text: &str, problem: bool) {
        self.result = (text.to_string(), problem);
    }

    /// The window title.
    pub fn window_title(&self) -> String {
        let mut title = format!("Server Config - {}", self.device_name);
        if self.dirty {
            title.push_str(" *");
        }
        title
    }

    /// Whether a restart can run.
    pub fn can_restart(&self, host: &dyn ServerHost) -> bool {
        host.process_control_supported()
            && !self.server_executable.is_empty()
            && !self.config_path.is_empty()
            && host.same_path(
                &host.folder_of(&self.config_path),
                &host.folder_of(&self.server_executable),
            )
    }

    /// Loads a config file.
    pub fn load(&mut self, api: &A, host: &dyn ServerHost, path: &str) {
        self.config_path = path.to_string();
        self.dirty = false;
        if path.is_empty() {
            self.document = Document::default();
            self.file_label = "No file.".into();
        } else if !host.is_file(path) {
            // A server folder with no config: start from one that works.
            self.document = api.parse(&api.starter_config());
            self.dirty = true;
            self.file_label = format!("{} (not there yet)", host.native(path));
            self.say(
                "There is no casparcg.config here. This is one that works - a channel on screen, AMCP on 5250 - to start from. Save writes it.",
                false,
            );
        } else {
            let text = host.read(path).unwrap_or_default();
            self.document = api.parse(&text);
            self.file_label = host.native(path);
            if self.document.ok {
                self.say("", false);
            } else {
                let message = format!(
                    "The file is not readable XML ({}, line {}), so it cannot be edited here. The server cannot read it either: fix it in a text editor, or rename it and Reload to start from a working one.",
                    self.document.error, self.document.error_line
                );
                self.say(&message, true);
            }
        }
        self.rebuild(api, None, None);
        self.refresh(api, host);
    }

    /// The tree title for a target.
    pub fn title_of(&self, api: &A, target: &Target<A::Node>) -> String {
        if target.kind.starts_with("heading:") {
            return list_for(&target.kind)
                .map(|l| l.title.to_string())
                .unwrap_or_default();
        }
        if let Some(page) = api.pages().into_iter().find(|p| p.kind == target.kind) {
            return page.title;
        }
        if target.kind == "unknown" {
            return format!("<{}> (not read here)", api.name(&target.node));
        }
        api.item_title(&target.node, &target.kind, target.number)
    }

    /// `rebuildTree`: the tree as a flat list with depths. What was chosen
    /// stays chosen, unless something else is asked for.
    pub fn rebuild(&mut self, api: &A, select: Option<A::Node>, select_kind: Option<String>) {
        let (keep_node, keep_kind) = match (select, self.current.and_then(|i| self.targets.get(i)))
        {
            (Some(node), _) => (Some(node), select_kind.unwrap_or_default()),
            (None, Some(t)) => (Some(t.node.clone()), t.kind.clone()),
            (None, None) => (None, String::new()),
        };
        self.targets.clear();
        self.current = None;
        let Some(root) = self.document.root.clone().filter(|_| self.document.ok) else {
            return;
        };
        let mut chosen = None;
        let mut add = |targets: &mut Vec<Target<A::Node>>,
                       kind: String,
                       node: A::Node,
                       number: i32,
                       depth: usize| {
            if chosen.is_none() {
                if let Some(keep) = &keep_node {
                    if *keep == node && (keep_kind.is_empty() || keep_kind == kind) {
                        chosen = Some(targets.len());
                    }
                }
            }
            targets.push(Target {
                kind,
                node,
                number,
                depth,
            });
        };
        let mut targets = Vec::new();
        for page in api.pages() {
            add(&mut targets, page.kind, root.clone(), 0, 0);
        }
        for spec in &LISTS {
            add(&mut targets, spec.heading.to_string(), root.clone(), 0, 0);
            let container = api.find(&root, spec.container);
            for (n, element) in api.elements(container.as_ref()).into_iter().enumerate() {
                let kind = kind_of_item(api, &element, spec.item_kind);
                add(&mut targets, kind, element.clone(), n as i32 + 1, 1);
                if spec.item_kind != "channel" || api.name(&element) != "channel" {
                    continue;
                }
                for consumer in api.elements(api.child(&element, "consumers").as_ref()) {
                    add(
                        &mut targets,
                        kind_of_item(api, &consumer, "consumer"),
                        consumer.clone(),
                        0,
                        2,
                    );
                    let name = api.name(&consumer);
                    if name == "decklink" {
                        for port in api.elements(api.child(&consumer, "ports").as_ref()) {
                            let kind = if api.name(&port) == "port" {
                                "port"
                            } else {
                                "unknown"
                            };
                            add(&mut targets, kind.into(), port, 0, 3);
                        }
                    } else if name == "artnet" {
                        for fixture in api.elements(api.child(&consumer, "fixtures").as_ref()) {
                            let kind = if api.name(&fixture) == "fixture" {
                                "fixture"
                            } else {
                                "unknown"
                            };
                            add(&mut targets, kind.into(), fixture, 0, 3);
                        }
                    }
                }
                for producer in api.elements(api.child(&element, "producers").as_ref()) {
                    let kind = if api.name(&producer) == "producer" {
                        "producer"
                    } else {
                        "unknown"
                    };
                    add(&mut targets, kind.into(), producer, 0, 2);
                }
            }
        }
        self.targets = targets;
        self.current = Some(chosen.unwrap_or(0));
    }

    fn current_target(&self) -> Option<&Target<A::Node>> {
        self.current.and_then(|i| self.targets.get(i))
    }

    /// The channel, DeckLink or Art-Net output the selection is in, if any.
    pub fn enclosing(&self, api: &A, name: &str) -> Option<A::Node> {
        let target = self.current_target()?;
        let root = self.document.root.clone();
        let mut node = Some(target.node.clone());
        while let Some(n) = node {
            if api.name(&n) == name && Some(&n) != root.as_ref() {
                return Some(n);
            }
            node = api.parent(&n);
        }
        None
    }

    /// Whether the selection is an element that can be removed or moved.
    pub fn item_selected(&self) -> bool {
        match self.current_target() {
            Some(t) => {
                !t.kind.starts_with("heading:") && Some(&t.node) != self.document.root.as_ref()
            }
            None => false,
        }
    }

    /// The Add menu: (submenu, label, kind, owner).
    pub fn add_menu(&self, api: &A) -> Vec<(Option<String>, String, String, A::Node)> {
        let mut menu = Vec::new();
        let Some(root) = self.document.root.clone().filter(|_| self.document.ok) else {
            return menu;
        };
        if let Some(channel) = self.enclosing(api, "channel") {
            let channels = api.elements(api.child(&root, "channels").as_ref());
            let number = channels
                .iter()
                .position(|c| *c == channel)
                .map(|i| i as i64 + 1)
                .unwrap_or(0);
            let submenu = format!("Output on Channel {number}");
            for kind in api.consumer_kinds() {
                menu.push((
                    Some(submenu.clone()),
                    add_label(api, &kind),
                    kind,
                    channel.clone(),
                ));
            }
            menu.push((
                None,
                add_label(api, "producer"),
                "producer".into(),
                channel.clone(),
            ));
            if let Some(decklink) = self.enclosing(api, "decklink") {
                menu.push((None, add_label(api, "port"), "port".into(), decklink));
            }
            if let Some(artnet) = self.enclosing(api, "artnet") {
                menu.push((None, add_label(api, "fixture"), "fixture".into(), artnet));
            }
            menu.push((None, String::new(), String::new(), root.clone())); // separator
        }
        for kind in [
            "channel",
            "tcp",
            "predefined-client",
            "custom-mode",
            "template-host",
        ] {
            menu.push((None, add_label(api, kind), kind.into(), root.clone()));
        }
        menu
    }

    /// Adds an item of a kind under an owner.
    pub fn add_item(&mut self, api: &A, kind: &str, owner: &A::Node) {
        let Some(root) = self.document.root.clone() else {
            return;
        };
        let context = if *owner == root { None } else { Some(owner) };
        let item = api.new_item(kind, &root, context);
        let consumer = api.consumer_kinds().iter().any(|k| k == kind);
        let container = if consumer {
            Some(api.ensure(owner, "consumers"))
        } else if kind == "producer" {
            Some(api.ensure(owner, "producers"))
        } else if kind == "port" {
            Some(api.ensure(owner, "ports"))
        } else if kind == "fixture" {
            Some(api.ensure(owner, "fixtures"))
        } else {
            LISTS
                .iter()
                .rfind(|s| s.item_kind == kind)
                .map(|s| api.ensure(&root, s.container))
        };
        let Some(container) = container else { return };
        api.append_child(&container, &item);
        self.rebuild(
            api,
            Some(item),
            if consumer {
                Some(kind.to_string())
            } else {
                None
            },
        );
        self.changed();
    }

    /// The question before Remove.
    pub fn remove_question(&self, api: &A) -> Option<String> {
        let target = self.current_target()?;
        if !self.item_selected() {
            return None;
        }
        let mut question = format!("Remove {}?", self.title_of(api, target));
        if target.kind == "channel" {
            question.push_str("\n\nThe channels after it move up one number, and anything that plays to those numbers then plays to another channel.");
        }
        Some(question)
    }

    /// Remove, after Yes. The first other item of the same parent is chosen
    /// after it, or nothing (the first page) when there is none.
    pub fn remove_current(&mut self, api: &A) {
        let Some(target) = self.current_target().cloned() else {
            return;
        };
        if !self.item_selected() {
            return;
        }
        let parent = api.parent(&target.node);
        let next = self
            .targets
            .iter()
            .find(|t| {
                api.parent(&t.node) == parent
                    && t.node != target.node
                    && !t.kind.starts_with("heading:")
            })
            .map(|t| t.node.clone());
        api.remove(&target.node);
        self.current = None;
        self.rebuild(api, next, None);
        self.changed();
    }

    /// Moves the selected item.
    pub fn move_current(&mut self, api: &A, delta: i32) {
        let Some(target) = self.current_target().cloned() else {
            return;
        };
        if api.move_node(&target.node, delta) {
            self.rebuild(api, Some(target.node), Some(target.kind));
            self.changed();
        }
    }

    /// Marks the document changed.
    pub fn changed(&mut self) {
        self.dirty = true;
        self.refresh_due = Some(std::time::Instant::now() + std::time::Duration::from_millis(250));
    }

    /// What the server would make of the file, and the file as it will be
    /// written.
    pub fn refresh(&mut self, api: &A, host: &dyn ServerHost) {
        self.refresh_due = None;
        self.problems = if self.config_path.is_empty() && !self.document.ok {
            Vec::new()
        } else {
            api.check(&self.document, self.version, host.windows())
        };
        self.source = if self.document.ok {
            api.write(&self.document)
        } else {
            String::new()
        };
    }

    /// The form for the selection (`showForm`).
    pub fn form(&self, api: &A) -> Option<Form> {
        let target = self.current_target()?;
        if !self.document.ok {
            return None;
        }
        let mut form = Form {
            title: self.title_of(api, target),
            notes_before: Vec::new(),
            rows: Vec::new(),
            notes_after: Vec::new(),
            add_kind: None,
        };
        if target.kind.starts_with("heading:") {
            if let Some(spec) = list_for(&target.kind) {
                form.notes_before.push(spec.help.into());
                form.add_kind = Some(spec.item_kind.into());
            }
            return Some(form);
        }
        if target.kind == "unknown" {
            form.notes_before.push(
                "The server does not read this element here. It is kept in the file as it is; Remove takes it out.".into(),
            );
            return Some(form);
        }
        match target.kind.as_str() {
            "channel" => form.notes_before.push(format!(
                "Channel {}. Outputs and producers are added with Add, below the list.",
                target.number
            )),
            "ffmpeg" => form
                .notes_before
                .push("Records or streams the channel. A file already at the path is deleted when the server starts.".into()),
            "bluefish" => form.notes_before.push("Windows servers only.".into()),
            _ => {}
        }
        let field_kind = if api.consumer_kinds().contains(&target.kind) {
            api.consumer_field_kind(&target.kind)
        } else {
            target.kind.clone()
        };
        let root = self.document.root.clone();
        for field in api.fields_for(&field_kind) {
            let (current, mut present) = api.value(&target.node, &field.path);
            if field.kind == FieldType::Presence {
                present = api.find(&target.node, &field.path).is_some();
            }
            // A newer server's setting is shown only when the file has it.
            if field.since > self.version && !present {
                continue;
            }
            let editor = match field.kind {
                FieldType::Presence => Editor::Presence(present),
                FieldType::Bool | FieldType::Enum | FieldType::VideoMode => {
                    let mut modes = api.video_modes();
                    if let Some(root) = &root {
                        modes.extend(api.custom_modes(root));
                    }
                    let (items, at) = combo_items(&field, &current, present, &modes);
                    Editor::Combo(items, at)
                }
                _ => Editor::Line {
                    text: current,
                    placeholder: if field.required {
                        "Required".into()
                    } else {
                        format!("Default: {}", field.default_text)
                    },
                    path: field.kind == FieldType::Path,
                },
            };
            form.rows.push(FormRow {
                label: field_label(&field, self.version),
                tip: field_tip(&field),
                editor,
                field,
            });
        }
        if form.rows.is_empty() {
            form.notes_before
                .push("Nothing to set here for this server version.".into());
        }
        if target.kind == "decklink" {
            form.notes_after.push(
                "More DeckLink outputs in sync with this one: Add \u{2192} DeckLink Port.".into(),
            );
        } else if target.kind == "artnet" {
            form.notes_after
                .push("Fixtures are added with Add \u{2192} Art-Net Fixture.".into());
        }
        Some(form)
    }

    /// A field edited on the selected item.
    pub fn set_field(&mut self, api: &A, field: &Field, text: &str) {
        let Some(target) = self.current_target().cloned() else {
            return;
        };
        api.set_value(&target.node, &field.path, text, field.keep_groups);
        self.changed();
    }

    /// A Presence box ticked or unticked.
    pub fn set_presence(&mut self, api: &A, field: &Field, on: bool) {
        let Some(target) = self.current_target().cloned() else {
            return;
        };
        if on {
            api.ensure(&target.node, &field.path);
        } else if let Some(node) = api.find(&target.node, &field.path) {
            api.remove(&node);
        }
        self.changed();
    }

    /// A folder chosen for a Path field: written with forward slashes and a
    /// trailing one.
    pub fn folder_chosen(&mut self, api: &A, field_path: &str, folder: &str) {
        let Some(target) = self.current_target().cloned() else {
            return;
        };
        let mut text = folder.replace('\\', "/");
        if !text.ends_with('/') {
            text.push('/');
        }
        let keep = api
            .fields_for(&target.kind)
            .iter()
            .any(|f| f.path == field_path && f.keep_groups);
        api.set_value(&target.node, field_path, &text, keep);
        self.changed();
    }

    /// How many problems would stop the server.
    pub fn stops(&self, api: &A, host: &dyn ServerHost) -> usize {
        api.check(&self.document, self.version, host.windows())
            .iter()
            .filter(|p| p.stops_server)
            .count()
    }

    /// Save, once any question about stopping problems has been answered yes.
    pub fn save(&mut self, api: &A, host: &mut dyn ServerHost) -> bool {
        if !self.document.ok || self.config_path.is_empty() {
            return false;
        }
        let folder = host.folder_of(&self.config_path);
        let mut backup = String::new();
        if host.is_file(&self.config_path) {
            backup = host.backup_name(&folder);
            let to = host.join(&folder, &backup);
            if !host.copy(&self.config_path.clone(), &to) {
                let message = format!(
                    "The backup could not be written in {}, so nothing was saved.",
                    host.native(&folder)
                );
                self.say(&message, true);
                return false;
            }
        }
        if let Err(error) = host.write(&self.config_path.clone(), &api.write(&self.document)) {
            self.say(
                &format!("casparcg.config could not be written: {error}"),
                true,
            );
            return false;
        }
        self.dirty = false;
        self.file_label = host.native(&self.config_path);
        if backup.is_empty() {
            self.say("Saved. The server reads it when it next starts.", false);
        } else {
            self.say(&format!("Saved; the previous file is {backup}. The server reads it when it next starts."), false);
        }
        self.refresh(api, host);
        true
    }

    /// The question before a restart, after a save.
    pub fn restart_question(&self, host: &dyn ServerHost) -> String {
        if host.is_running(&self.server_executable) {
            format!("Restart '{}' and its scanner now?\n\nEvery output of this server stops until it is back.", self.device_name)
        } else {
            format!(
                "'{}' is not running. Start it and its scanner now?",
                self.device_name
            )
        }
    }

    /// Saves, then restarts the server.
    pub fn restart(&mut self, host: &mut dyn ServerHost) {
        let scanner = host.scanner_path_for(&self.server_executable);
        let running = host.is_running(&self.server_executable);
        self.busy = true;
        self.say(
            if running {
                "Restarting the server..."
            } else {
                "Starting the server..."
            },
            false,
        );
        host.stop_then_start(
            vec![self.server_executable.clone(), scanner.clone()],
            vec![scanner, self.server_executable.clone()],
        );
    }

    /// The restart is done; the caller reconnects the device if it is not.
    pub fn restart_finished(&mut self, problem: &str) {
        self.busy = false;
        if problem.is_empty() {
            self.say(
                "Saved, and the server started with it. If it does not come back, its log says why (the log folder of the server).",
                false,
            );
        } else {
            self.say(problem, true);
        }
    }

    fn ask(&mut self, prompt: Prompt, pending: Pending) {
        self.prompt = Some((prompt, pending));
    }

    /// Save pressed: asks first when problems would stop the server.
    pub fn press_save(&mut self, api: &A, host: &mut dyn ServerHost, then_restart: bool) {
        let stops = self.stops(api, host);
        if stops > 0 {
            self.ask(
                Prompt::question(
                    "Save",
                    format!("{stops} of the problems listed would stop the server from starting. Save anyway?"),
                )
                .with_default(Answer::No),
                Pending::SaveWithStops { restart: then_restart },
            );
            return;
        }
        if self.save(api, host) && then_restart {
            self.ask(
                Prompt::question("Restart Server", self.restart_question(host))
                    .with_default(Answer::No),
                Pending::Restart,
            );
        }
    }

    /// Close, Esc: asks to save changes; refuses while a restart runs.
    pub fn press_close(&mut self) -> Request {
        if self.busy {
            self.say(
                "Restarting the server - this window closes once that is done.",
                false,
            );
            return Request::None;
        }
        if self.dirty {
            self.ask(
                Prompt::question("Server Config", "Save the changes to casparcg.config?")
                    .with_buttons(Buttons::SaveDiscardCancel),
                Pending::CloseSave,
            );
            return Request::None;
        }
        Request::Close
    }

    fn answer(
        &mut self,
        api: &A,
        host: &mut dyn ServerHost,
        pending: Pending,
        answer: Answer,
    ) -> Request {
        match (pending, answer) {
            (Pending::Remove, Answer::Yes) => self.remove_current(api),
            (Pending::SaveWithStops { restart }, Answer::Yes) => {
                if self.save(api, host) && restart {
                    let question = self.restart_question(host);
                    self.ask(
                        Prompt::question("Restart Server", question).with_default(Answer::No),
                        Pending::Restart,
                    );
                }
            }
            (Pending::Restart, Answer::Yes) => self.restart(host),
            (Pending::DiscardThen(Then::Reload), Answer::Yes) => {
                let path = self.config_path.clone();
                self.load(api, host, &path);
            }
            (Pending::DiscardThen(Then::OpenOther), Answer::Yes) => {
                return Self::open_file_request(host, &self.config_path);
            }
            (Pending::CloseSave, Answer::Discard) => return Request::Close,
            (Pending::CloseSave, Answer::Save) => {
                if self.stops(api, host) == 0 && self.save(api, host) {
                    return Request::Close;
                }
                if self.stops(api, host) > 0 {
                    // The original asks about stopping problems inside save();
                    // a No there keeps the window open.
                    let stops = self.stops(api, host);
                    self.ask(
                        Prompt::question(
                            "Save",
                            format!("{stops} of the problems listed would stop the server from starting. Save anyway?"),
                        )
                        .with_default(Answer::No),
                        Pending::SaveWithStops { restart: false },
                    );
                }
            }
            _ => {}
        }
        Request::None
    }

    /// Draws the dialog; what the host must do.
    pub fn ui(&mut self, ui: &mut Ui, api: &A, host: &mut dyn ServerHost) -> Request {
        let mut request = Request::None;
        if let Some((prompt, pending)) = self.prompt.as_mut() {
            if let Some(answer) = prompt.show(ui.ctx(), ui.scope_id().with("server config prompt"))
            {
                let pending = pending.clone();
                self.prompt = None;
                request = self.answer(api, host, pending, answer);
            }
        }
        if self
            .refresh_due
            .is_some_and(|due| std::time::Instant::now() >= due)
        {
            self.refresh(api, host);
        }
        if self.refresh_due.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }

        ui.horizontal(|ui| {
            // labelFile: Qt::TextSelectableByMouse.
            ui.add(egui::Label::new(&self.file_label).selectable(true));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let before = self.version;
                let mut index = Version::ALL
                    .iter()
                    .position(|v| *v == self.version)
                    .unwrap_or(usize::MAX);
                let response = caspar_widgets::ComboBox::from_id_salt("server version")
                    .selected_text(self.version.text())
                    .show_index(ui, &mut index, Version::ALL.len(), |i| {
                        Version::ALL[i].text()
                    });
                if response.changed() {
                    self.version = Version::ALL[index];
                }
                // The version combo box has the focus when the window opens.
                caspar_common::os_window::focus_on_open(response.qt_tooltip(self.version_tip()));
                ui.label("Settings of server version");
                if before != self.version {
                    self.refresh(api, host);
                }
            });
        });

        // The vertical QSplitter (stretch 4:1) between the tree and form
        // above and the Problems / File tabs below, filling what the result
        // line and the button row leave; the horizontal one (setSizes 340,
        // 640, stretch 2:3) between the tree and the form.
        let handle = 6.0;
        let buttons_row = 23.0 + caspar_common::dialog::QT_LAYOUT_SPACING;
        let result_row = if self.result.0.is_empty() {
            0.0
        } else {
            caspar_common::dialog::qt_line_height(ui) + caspar_common::dialog::QT_LAYOUT_SPACING
        };
        let split = (ui.available_height() - buttons_row - result_row - handle).max(200.0);
        let top_height = (split * 4.0 / 5.0).floor();
        let bottom_height = split - top_height;
        let width = ui.available_width();
        let left_width = (340.0 + (width - handle - 980.0) * 2.0 / 5.0)
            .round()
            .clamp(120.0, width - 200.0);
        let tree_buttons = 23.0 + caspar_common::dialog::QT_LAYOUT_SPACING;
        ui.horizontal_top(|ui| {
            ui.set_height(top_height);
            ui.spacing_mut().item_spacing.x = handle;
            ui.vertical(|ui| {
                ui.set_width(left_width);
                // The QTreeWidget: framed, filling the column above the
                // Add/Remove/Up/Down row (leftLayout stretch 1).
                let rest = ui.visuals().widgets.inactive;
                egui::Frame::new()
                    .inner_margin(1.0)
                    .fill(rest.bg_fill)
                    .stroke(rest.bg_stroke)
                    .show(ui, |ui| {
                        let tree_height = (top_height - tree_buttons - 2.0).max(60.0);
                        ui.set_width(left_width - 2.0);
                        ui.set_height(tree_height);
                        egui::ScrollArea::vertical()
                            .id_salt("config tree")
                            .auto_shrink([false, false])
                            .max_height(tree_height)
                            .show_qt(ui, |ui| {
                                // A QTreeWidget's rows: no gap between them, so the
                                // whole tree of a usual config fits without scrolling.
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.add_enabled_ui(self.document.ok, |ui| {
                                    for i in 0..self.targets.len() {
                                        let target = &self.targets[i];
                                        let title = self.title_of(api, target);
                                        let text = if target.kind.starts_with("heading:")
                                            || target.depth == 0 && i < api.pages().len()
                                        {
                                            if target.kind.starts_with("heading:") {
                                                RichText::new(title).strong()
                                            } else {
                                                RichText::new(title)
                                            }
                                        } else {
                                            RichText::new(title)
                                        };
                                        ui.horizontal(|ui| {
                                            ui.add_space(16.0 * target.depth as f32);
                                            if ui
                                                .selectable_label(self.current == Some(i), text)
                                                .clicked()
                                            {
                                                self.current = Some(i);
                                            }
                                        });
                                    }
                                });
                            });
                    });
                ui.horizontal(|ui| {
                    let ok = self.document.ok && !self.busy;
                    ui.add_enabled_ui(ok, |ui| {
                        caspar_common::menu::menu_button(ui, "Add", |ui| {
                            let mut chosen = None;
                            let mut submenu: Option<String> = None;
                            let entries = self.add_menu(api);
                            for (sub, label, kind, owner) in &entries {
                                if label.is_empty() {
                                    caspar_common::menu::separator(ui);
                                    continue;
                                }
                                match sub {
                                    Some(name) => {
                                        if submenu.as_deref() != Some(name.as_str()) {
                                            submenu = Some(name.clone());
                                            let subs: Vec<_> = entries
                                                .iter()
                                                .filter(|e| e.0.as_deref() == Some(name.as_str()))
                                                .collect();
                                            caspar_common::menu::menu_button(ui, name, |ui| {
                                                for (_, label, kind, owner) in subs {
                                                    if caspar_common::menu::entry(ui, label)
                                                        .clicked()
                                                    {
                                                        chosen =
                                                            Some((kind.clone(), owner.clone()));
                                                        ui.close();
                                                    }
                                                }
                                            });
                                        }
                                    }
                                    None => {
                                        if caspar_common::menu::entry(ui, label).clicked() {
                                            chosen = Some((kind.clone(), owner.clone()));
                                            ui.close();
                                        }
                                    }
                                }
                            }
                            if let Some((kind, owner)) = chosen {
                                self.add_item(api, &kind, &owner);
                            }
                        });
                    });
                    let item = self.item_selected() && !self.busy;
                    if ui.add_enabled(item, egui::Button::new("Remove")).clicked() {
                        if let Some(question) = self.remove_question(api) {
                            self.ask(Prompt::question("Remove", question), Pending::Remove);
                        }
                    }
                    if ui.add_enabled(item, egui::Button::new("Up")).clicked() {
                        self.move_current(api, -1);
                    }
                    if ui.add_enabled(item, egui::Button::new("Down")).clicked() {
                        self.move_current(api, 1);
                    }
                });
            });
            // In a column of its own: inside the row the form's fields were
            // laid out side by side, and the window grew off the screen.
            ui.vertical(|ui| {
                egui::ScrollArea::vertical()
                    .id_salt("config form")
                    .auto_shrink([false, false])
                    .max_height(top_height)
                    .show_qt(ui, |ui| {
                        if let Some(r) = self.form_ui(ui, api) {
                            request = r;
                        }
                    });
            });
        });

        // The bottom QTabWidget: Problems and the file, one shown at a time,
        // filling its part of the splitter.
        ui.add_space(handle - ui.spacing().item_spacing.y);
        let title = problems_title(&self.problems);
        ui.horizontal(|ui| {
            for (i, text) in [title.as_str(), "File as it will be saved"]
                .into_iter()
                .enumerate()
            {
                if ui.selectable_label(self.bottom_tab == i, text).clicked() {
                    self.bottom_tab = i;
                }
            }
        });
        let pane = (bottom_height - 22.0).max(40.0);
        let rest = ui.visuals().widgets.inactive;
        egui::Frame::new()
            .inner_margin(1.0)
            .fill(rest.bg_fill)
            .stroke(rest.bg_stroke)
            .show(ui, |ui| {
                ui.set_width(width - 2.0);
                ui.set_height(pane - 2.0);
                if self.bottom_tab == 0 {
                    egui::ScrollArea::vertical()
                        .id_salt("problems")
                        .auto_shrink([false, false])
                        .max_height(pane - 2.0)
                        .show_qt(ui, |ui| {
                            if self.problems.is_empty() && self.document.ok {
                                ui.label(
                                    "Nothing found that would stop the server or lose an output.",
                                );
                            }
                            for problem in &self.problems {
                                let color = if problem.stops_server {
                                    Color32::from_rgb(230, 120, 120)
                                } else {
                                    Color32::from_rgb(220, 180, 100)
                                };
                                ui.colored_label(color, problem_line(problem));
                            }
                        });
                } else {
                    egui::ScrollArea::both()
                        .id_salt("source")
                        .auto_shrink([false, false])
                        .max_height(pane - 2.0)
                        .show_qt(ui, |ui| {
                            ui.add(
                                caspar_common::text_field::TextField::multiline_read_only(
                                    &self.source,
                                )
                                .code_editor()
                                .desired_width(f32::INFINITY),
                            );
                        });
                }
            });

        if !self.result.0.is_empty() {
            let color = if self.result.1 {
                Color32::from_rgb(230, 140, 140)
            } else {
                ui.visuals().text_color()
            };
            // labelResult: Qt::TextSelectableByMouse.
            ui.add(
                egui::Label::new(egui::RichText::new(&self.result.0).color(color))
                    .wrap()
                    .selectable(true),
            );
        }

        ui.horizontal(|ui| {
            if ui.button("Open Other File...").clicked() {
                if self.dirty {
                    self.ask(
                        Prompt::question("Open Other File", "Discard the changes made here?"),
                        Pending::DiscardThen(Then::OpenOther),
                    );
                } else {
                    request = Self::open_file_request(host, &self.config_path);
                }
            }
            if ui
                .button("Reload")
                .qt_tooltip("Read the file again, dropping changes not saved.")
                .clicked()
            {
                if self.dirty {
                    self.ask(
                        Prompt::question("Reload", "Discard the changes made here?"),
                        Pending::DiscardThen(Then::Reload),
                    );
                } else {
                    let path = self.config_path.clone();
                    self.load(api, host, &path);
                }
            }
            if ui.button("Open Folder").clicked() {
                request = Request::OpenFolder(host.folder_of(&self.config_path));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    request = self.press_close();
                }
                let can_restart = self.document.ok && self.can_restart(host) && !self.busy;
                if ui
                    .add_enabled(can_restart, egui::Button::new("Save and Restart Server"))
                    .qt_tooltip("The server reads its config only when it starts.")
                    .clicked()
                {
                    self.press_save(api, host, true);
                }
                let can_save = self.document.ok && !self.config_path.is_empty() && !self.busy;
                if ui
                    .add_enabled(can_save, egui::Button::new("Save"))
                    .clicked()
                {
                    self.press_save(api, host, false);
                }
            });
        });
        request
    }

    fn form_ui(&mut self, ui: &mut Ui, api: &A) -> Option<Request> {
        let form = self.form(api)?;
        let mut request = None;
        ui.label(RichText::new(&form.title).strong().size(17.0));
        let note = |ui: &mut Ui, text: &str| {
            ui.colored_label(Color32::from_rgb(160, 160, 160), text);
        };
        for text in &form.notes_before {
            note(ui, text);
        }
        if let Some(kind) = &form.add_kind {
            if ui.button(format!("Add {}", add_label(api, kind))).clicked() {
                if let Some(root) = self.document.root.clone() {
                    self.add_item(api, kind, &root);
                }
            }
            return None;
        }
        // One QFormLayout for the rows without a section and one in a
        // QGroupBox per section, AllNonFixedFieldsGrow: the labels' column is
        // as wide as its widest label, left-aligned, and the fields take the
        // rest of the width.
        let mut start = 0;
        while start < form.rows.len() {
            let section = form.rows[start].field.section.clone();
            let end = form.rows[start..]
                .iter()
                .position(|r| r.field.section != section)
                .map_or(form.rows.len(), |n| start + n);
            let label_width = form.rows[start..end]
                .iter()
                .map(|r| caspar_common::qt_grid::text_width(ui, &r.label))
                .fold(0.0, f32::max);
            let mut rows_ui = |ui: &mut Ui| {
                for (i, row) in form.rows.iter().enumerate().take(end).skip(start) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = caspar_common::dialog::QT_LAYOUT_SPACING;
                        ui.allocate_ui_with_layout(
                            egui::vec2(label_width, 22.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_size(egui::vec2(label_width, 22.0));
                                ui.label(&row.label).qt_tooltip(&row.tip);
                            },
                        );
                        let field_width = ui.available_width();
                        ui.vertical(|ui| {
                            ui.set_width(field_width);
                            match &row.editor {
                                Editor::Presence(on) => {
                                    let mut checked = *on;
                                    if ui
                                        .add(caspar_widgets::CheckBox::new(&mut checked, "On"))
                                        .qt_tooltip(&row.tip)
                                        .changed()
                                    {
                                        self.set_presence(api, &row.field, checked);
                                    }
                                }
                                Editor::Combo(items, at) => {
                                    let mut index = *at;
                                    caspar_widgets::ComboBox::from_id_salt((
                                        "field",
                                        i,
                                        &row.field.path,
                                    ))
                                    .width(field_width)
                                    .show_index(
                                        ui,
                                        &mut index,
                                        items.len(),
                                        |n| items[n].0.as_str(),
                                    );
                                    if index != *at {
                                        let stored = items[index].1.clone();
                                        self.set_field(api, &row.field, &stored);
                                    }
                                }
                                Editor::Line {
                                    text,
                                    placeholder,
                                    path,
                                } => {
                                    ui.horizontal(|ui| {
                                        let mut value = text.clone();
                                        if ui
                                            .add(
                                                caspar_common::text_field::TextField::singleline(
                                                    &mut value,
                                                )
                                                .hint_text(placeholder)
                                                .desired_width(
                                                    field_width - if *path { 30.0 } else { 0.0 },
                                                ),
                                            )
                                            .qt_tooltip(&row.tip)
                                            .changed()
                                        {
                                            self.set_field(api, &row.field, &value);
                                        }
                                        if *path && ui.button("...").clicked() {
                                            request = Some(Request::ChooseFolder {
                                                start: text.clone(),
                                                owner_path: row.field.path.clone(),
                                                title: "Choose Folder",
                                            });
                                        }
                                    });
                                }
                            }
                            if !row.field.help.is_empty() {
                                ui.label(
                                    RichText::new(&row.field.help)
                                        .size(11.0)
                                        .color(Color32::from_rgb(150, 150, 150)),
                                );
                            }
                        });
                    });
                }
            };
            if section.is_empty() {
                rows_ui(ui);
            } else {
                ui.add_space(6.0);
                caspar_common::group_box::group_box(
                    ui,
                    &section,
                    caspar_common::group_box::DEFAULT_LAYOUT_MARGINS,
                    rows_ui,
                );
            }
            start = end;
        }
        for text in &form.notes_after {
            note(ui, text);
        }
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_read_from_reports_and_folders() {
        assert_eq!(Version::from_text("2.5.0 7a5e4e2 Stable"), Version::V25);
        assert_eq!(Version::from_text("CasparCG Server 2.4.3"), Version::V24);
        assert_eq!(Version::from_text("2.3.0"), Version::V24);
        assert_eq!(Version::from_text("1.9"), Version::V24);
        assert_eq!(Version::from_text("2.6.0"), Version::Master);
        assert_eq!(Version::from_text("3.0"), Version::Master);
        assert_eq!(Version::from_text("server-MASTER-build"), Version::Master);
        assert_eq!(Version::from_text("casparcg-server"), Version::Master);
        assert_eq!(Version::from_text("v2.4"), Version::V24);
        assert_eq!(Version::Master.text(), "2.6 / master");
    }

    fn field(kind: FieldType) -> Field {
        Field {
            path: "x".into(),
            kind,
            default_text: "false".into(),
            values: vec!["low".into(), "High".into()],
            since: Version::V24,
            label: "Thing".into(),
            help: String::new(),
            required: false,
            keep_groups: false,
            case_sensitive: true,
            section: String::new(),
        }
    }

    #[test]
    fn bool_combos_read_one_and_zero() {
        let f = field(FieldType::Bool);
        let (items, at) = combo_items(&f, "", false, &[]);
        assert_eq!(items[0], ("Default (false)".into(), String::new()));
        assert_eq!(at, 0);
        assert_eq!(combo_items(&f, "1", true, &[]).1, 1);
        assert_eq!(combo_items(&f, "false", true, &[]).1, 2);
        let (items, at) = combo_items(&f, "maybe", true, &[]);
        assert_eq!(
            items[at],
            (
                "maybe (not a value the server takes)".into(),
                "maybe".into()
            )
        );
    }

    #[test]
    fn enum_combos_respect_case_and_requirement() {
        let mut f = field(FieldType::Enum);
        assert_eq!(combo_items(&f, "high", true, &[]).0.len(), 4);
        f.case_sensitive = false;
        assert_eq!(combo_items(&f, "high", true, &[]).1, 2);
        f.required = true;
        let (items, _) = combo_items(&f, "", false, &[]);
        assert_eq!(items[0].0, "low");
        f.path = ".".into();
        assert_eq!(combo_items(&f, "", false, &[]).0[0].0, "Default (false)");
        let modes = vec!["PAL".to_string(), "1080i5000".to_string()];
        let v = field(FieldType::VideoMode);
        assert_eq!(combo_items(&v, "1080I5000", true, &modes).1, 2);
    }

    #[test]
    fn labels_tips_and_problem_lines() {
        let mut f = field(FieldType::Text);
        f.required = true;
        f.since = Version::V25;
        assert_eq!(field_label(&f, Version::V24), "Thing * (2.5+)");
        assert_eq!(field_label(&f, Version::Master), "Thing *");
        assert_eq!(field_tip(&f), "In the file as <x>. Read from version 2.5.");
        f.help = "Help.".into();
        f.since = Version::V24;
        assert_eq!(field_tip(&f), "Help.\n\nIn the file as <x>.");

        let problems = vec![
            Problem {
                stops_server: true,
                where_: "Channel 1".into(),
                text: "No video mode.".into(),
            },
            Problem {
                stops_server: false,
                where_: "Screen".into(),
                text: "Ignored.".into(),
            },
        ];
        assert_eq!(
            problems_title(&problems),
            "Problems (2, 1 stopping the server)"
        );
        assert_eq!(problems_title(&problems[1..]), "Problems (1)");
        assert_eq!(problems_title(&[]), "Problems");
        assert_eq!(
            problem_line(&problems[0]),
            "Stops the server - Channel 1: No video mode."
        );
        assert_eq!(problem_line(&problems[1]), "Screen: Ignored.");
    }

    // A tree enough like ServerConfigXml to drive the dialog.
    mod fake {
        use super::super::*;
        use std::cell::RefCell;
        use std::rc::Rc;

        #[derive(Debug)]
        pub struct Data {
            pub name: String,
            pub text: String,
            pub children: Vec<N>,
            pub parent: Option<std::rc::Weak<RefCell<Data>>>,
        }

        #[derive(Clone, Debug)]
        pub struct N(pub Rc<RefCell<Data>>);

        impl PartialEq for N {
            fn eq(&self, other: &Self) -> bool {
                Rc::ptr_eq(&self.0, &other.0)
            }
        }

        pub fn el(name: &str, children: Vec<N>) -> N {
            let n = N(Rc::new(RefCell::new(Data {
                name: name.into(),
                text: String::new(),
                children: Vec::new(),
                parent: None,
            })));
            for c in children {
                Fake.append_child(&n, &c);
            }
            n
        }

        pub struct Fake;

        impl ServerConfigApi for Fake {
            type Node = N;
            fn parse(&self, _xml: &str) -> Document<N> {
                let root = el(
                    "configuration",
                    vec![
                        el(
                            "channels",
                            vec![
                                el(
                                    "channel",
                                    vec![el(
                                        "consumers",
                                        vec![
                                            el("screen", vec![]),
                                            el(
                                                "decklink",
                                                vec![el("ports", vec![el("port", vec![])])],
                                            ),
                                        ],
                                    )],
                                ),
                                el("channel", vec![]),
                            ],
                        ),
                        el("controllers", vec![el("tcp", vec![]), el("udp", vec![])]),
                    ],
                );
                Document {
                    ok: true,
                    error: String::new(),
                    error_line: 0,
                    root: Some(root),
                    before: Vec::new(),
                    after: Vec::new(),
                }
            }
            fn write(&self, _d: &Document<N>) -> String {
                "<configuration/>".into()
            }
            fn name(&self, n: &N) -> String {
                n.0.borrow().name.clone()
            }
            fn parent(&self, n: &N) -> Option<N> {
                n.0.borrow()
                    .parent
                    .as_ref()
                    .and_then(|w| w.upgrade())
                    .map(N)
            }
            fn find(&self, n: &N, path: &str) -> Option<N> {
                let mut at = n.clone();
                for part in path.split('/') {
                    let next = self.child(&at, part)?;
                    at = next;
                }
                Some(at)
            }
            fn child(&self, n: &N, name: &str) -> Option<N> {
                n.0.borrow()
                    .children
                    .iter()
                    .find(|c| c.0.borrow().name == name)
                    .cloned()
            }
            fn elements(&self, n: Option<&N>) -> Vec<N> {
                n.map(|n| n.0.borrow().children.clone()).unwrap_or_default()
            }
            fn ensure(&self, n: &N, path: &str) -> N {
                let mut at = n.clone();
                for part in path.split('/') {
                    at = match self.child(&at, part) {
                        Some(c) => c,
                        None => {
                            let c = el(part, vec![]);
                            self.append_child(&at, &c);
                            c
                        }
                    };
                }
                at
            }
            fn remove(&self, n: &N) {
                if let Some(p) = self.parent(n) {
                    p.0.borrow_mut().children.retain(|c| c != n);
                }
            }
            fn move_node(&self, n: &N, delta: i32) -> bool {
                let Some(p) = self.parent(n) else {
                    return false;
                };
                let mut data = p.0.borrow_mut();
                let at = data.children.iter().position(|c| c == n).unwrap() as i32;
                let to = at + delta;
                if to < 0 || to >= data.children.len() as i32 {
                    return false;
                }
                data.children.swap(at as usize, to as usize);
                true
            }
            fn append_child(&self, parent: &N, child: &N) {
                child.0.borrow_mut().parent = Some(Rc::downgrade(&parent.0));
                parent.0.borrow_mut().children.push(child.clone());
            }
            fn value(&self, owner: &N, path: &str) -> (String, bool) {
                match self.find(owner, path) {
                    Some(n) => (n.0.borrow().text.clone(), true),
                    None => (String::new(), false),
                }
            }
            fn set_value(&self, owner: &N, path: &str, text: &str, _keep: bool) {
                self.ensure(owner, path).0.borrow_mut().text = text.into();
            }
            fn pages(&self) -> Vec<Page> {
                vec![Page {
                    kind: "general".into(),
                    title: "General".into(),
                }]
            }
            fn fields_for(&self, kind: &str) -> Vec<Field> {
                if kind == "channel" {
                    vec![Field {
                        path: "video-mode".into(),
                        kind: FieldType::VideoMode,
                        default_text: "PAL".into(),
                        values: vec![],
                        since: Version::V24,
                        label: "Video mode".into(),
                        help: String::new(),
                        required: true,
                        keep_groups: false,
                        case_sensitive: false,
                        section: String::new(),
                    }]
                } else {
                    vec![]
                }
            }
            fn consumer_kinds(&self) -> Vec<String> {
                vec!["screen".into(), "decklink".into()]
            }
            fn consumer_label(&self, kind: &str) -> String {
                match kind {
                    "screen" => "Screen".into(),
                    "decklink" => "DeckLink".into(),
                    k => k.into(),
                }
            }
            fn consumer_field_kind(&self, element: &str) -> String {
                element.into()
            }
            fn video_modes(&self) -> Vec<String> {
                vec!["PAL".into(), "1080i5000".into()]
            }
            fn custom_modes(&self, _root: &N) -> Vec<String> {
                vec![]
            }
            fn item_title(&self, item: &N, kind: &str, number: i32) -> String {
                if kind == "channel" {
                    format!("Channel {number}")
                } else {
                    self.name(item)
                }
            }
            fn new_item(&self, kind: &str, _root: &N, _context: Option<&N>) -> N {
                el(
                    if kind == "custom-mode" {
                        "video-mode"
                    } else {
                        kind
                    },
                    vec![],
                )
            }
            fn starter_config(&self) -> String {
                String::new()
            }
            fn check(&self, _d: &Document<N>, _v: Version, _w: bool) -> Vec<Problem> {
                vec![]
            }
        }

        #[derive(Default)]
        pub struct Host {
            pub files: std::collections::BTreeMap<String, String>,
            pub copies: Vec<(String, String)>,
        }

        impl ServerHost for Host {
            fn server_executable_for(&self, server_path: &str) -> String {
                if server_path.is_empty() {
                    String::new()
                } else {
                    format!("{server_path}/casparcg")
                }
            }
            fn folder_of(&self, path: &str) -> String {
                path.rsplit_once('/')
                    .map(|(f, _)| f.to_string())
                    .unwrap_or_default()
            }
            fn join(&self, folder: &str, name: &str) -> String {
                format!("{folder}/{name}")
            }
            fn is_file(&self, path: &str) -> bool {
                self.files.contains_key(path)
            }
            fn read(&self, path: &str) -> Option<String> {
                self.files.get(path).cloned()
            }
            fn backup_name(&self, _folder: &str) -> String {
                "casparcg.config.2026-12-10_0600.bak".into()
            }
            fn copy(&mut self, from: &str, to: &str) -> bool {
                self.copies.push((from.into(), to.into()));
                true
            }
            fn write(&mut self, path: &str, text: &str) -> Result<(), String> {
                self.files.insert(path.into(), text.into());
                Ok(())
            }
            fn native(&self, path: &str) -> String {
                path.into()
            }
            fn process_control_supported(&self) -> bool {
                true
            }
            fn same_path(&self, a: &str, b: &str) -> bool {
                a == b
            }
            fn scanner_path_for(&self, executable: &str) -> String {
                format!("{executable}-scanner")
            }
            fn is_running(&self, _executable: &str) -> bool {
                true
            }
            fn stop_then_start(&mut self, _stop: Vec<String>, _start: Vec<String>) {}
            fn windows(&self) -> bool {
                false
            }
        }
    }

    use fake::{Fake, Host};

    fn opened() -> (ServerConfigDialog<Fake>, Host) {
        let mut host = Host::default();
        host.files.insert(
            "/srv/caspar/casparcg.config".into(),
            "<configuration/>".into(),
        );
        let dialog =
            ServerConfigDialog::open(&Fake, &host, "Main", "/srv/caspar", "2.4.3 abc Stable");
        (dialog, host)
    }

    #[test]
    fn the_tree_lists_pages_lists_channels_and_outputs() {
        let (dialog, _) = opened();
        assert_eq!(dialog.version, Version::V24);
        let titles: Vec<(String, usize)> = dialog
            .targets
            .iter()
            .map(|t| (dialog.title_of(&Fake, t), t.depth))
            .collect();
        assert_eq!(
            titles,
            vec![
                ("General".to_string(), 0),
                ("AMCP ports".to_string(), 0),
                ("tcp".to_string(), 1),
                ("<udp> (not read here)".to_string(), 1),
                ("OSC clients".to_string(), 0),
                ("Channels".to_string(), 0),
                ("Channel 1".to_string(), 1),
                ("screen".to_string(), 2),
                ("decklink".to_string(), 2),
                ("port".to_string(), 3),
                ("Channel 2".to_string(), 1),
                ("Custom video modes".to_string(), 0),
                ("Flash template hosts".to_string(), 0),
            ]
        );
        assert_eq!(dialog.current, Some(0));
        assert!(!dialog.item_selected());
        assert_eq!(dialog.window_title(), "Server Config - Main");
    }

    #[test]
    fn the_add_menu_follows_the_selection() {
        let (mut dialog, _) = opened();
        dialog.current = Some(9); // the DeckLink port
        let menu = dialog.add_menu(&Fake);
        let labels: Vec<(Option<String>, String)> =
            menu.iter().map(|m| (m.0.clone(), m.1.clone())).collect();
        assert_eq!(
            labels[0],
            (Some("Output on Channel 1".into()), "Screen".into())
        );
        assert_eq!(
            labels[1],
            (Some("Output on Channel 1".into()), "DeckLink".into())
        );
        assert_eq!(labels[2], (None, "Producer (plays at startup)".into()));
        assert_eq!(labels[3], (None, "DeckLink Port (in sync)".into()));
        assert_eq!(labels[4].1, "");
        assert_eq!(
            labels[5..].iter().map(|l| l.1.as_str()).collect::<Vec<_>>(),
            vec![
                "Channel",
                "AMCP Port",
                "OSC Client",
                "Custom Video Mode",
                "Flash Template Host"
            ]
        );
    }

    #[test]
    fn adding_removing_and_moving_mark_the_file_changed() {
        let (mut dialog, _) = opened();
        let root = dialog.document.root.clone().unwrap();
        dialog.add_item(&Fake, "custom-mode", &root);
        assert!(dialog.dirty);
        assert_eq!(dialog.window_title(), "Server Config - Main *");
        let chosen = &dialog.targets[dialog.current.unwrap()];
        assert_eq!(chosen.kind, "custom-mode");

        dialog.current = Some(6); // Channel 1
        assert_eq!(
            dialog.remove_question(&Fake).unwrap(),
            "Remove Channel 1?\n\nThe channels after it move up one number, and anything that plays to those numbers then plays to another channel."
        );
        dialog.remove_current(&Fake);
        let chosen = &dialog.targets[dialog.current.unwrap()];
        assert_eq!(dialog.title_of(&Fake, chosen), "Channel 1");
        assert_eq!(dialog.targets.len(), 10); // 13 + the new mode - Channel 1 and its 3 children

        dialog.current = Some(2); // tcp
        dialog.move_current(&Fake, 1);
        assert_eq!(
            dialog.title_of(&Fake, &dialog.targets[dialog.current.unwrap()]),
            "tcp"
        );
        assert_eq!(dialog.current, Some(3));
    }

    #[test]
    fn the_channel_form_has_its_note_and_video_mode() {
        let (mut dialog, _) = opened();
        dialog.current = Some(6);
        let form = dialog.form(&Fake).unwrap();
        assert_eq!(
            form.notes_before,
            vec!["Channel 1. Outputs and producers are added with Add, below the list."]
        );
        assert_eq!(form.rows[0].label, "Video mode *");
        match &form.rows[0].editor {
            Editor::Combo(items, at) => {
                assert_eq!(items[0].0, "PAL");
                assert_eq!(*at, 0);
            }
            other => panic!("{other:?}"),
        }
        dialog.set_field(&Fake, &form.rows[0].field, "1080i5000");
        match &dialog.form(&Fake).unwrap().rows[0].editor {
            Editor::Combo(_, at) => assert_eq!(*at, 1),
            other => panic!("{other:?}"),
        }
        dialog.current = Some(1);
        let heading = dialog.form(&Fake).unwrap();
        assert_eq!(heading.add_kind.as_deref(), Some("tcp"));
        dialog.current = Some(3);
        assert_eq!(
            dialog.form(&Fake).unwrap().notes_before[0],
            "The server does not read this element here. It is kept in the file as it is; Remove takes it out."
        );
    }

    #[test]
    fn save_writes_a_backup_first() {
        let (mut dialog, mut host) = opened();
        dialog.changed();
        assert!(dialog.save(&Fake, &mut host));
        assert_eq!(
            host.copies,
            vec![(
                "/srv/caspar/casparcg.config".to_string(),
                "/srv/caspar/casparcg.config.2026-12-10_0600.bak".to_string()
            )]
        );
        assert_eq!(dialog.result.0, "Saved; the previous file is casparcg.config.2026-12-10_0600.bak. The server reads it when it next starts.");
        assert!(!dialog.dirty);
        assert!(dialog.can_restart(&host));
        assert_eq!(dialog.restart_question(&host), "Restart 'Main' and its scanner now?\n\nEvery output of this server stops until it is back.");
    }

    #[test]
    fn no_server_folder_and_no_file_say_so() {
        let host = Host::default();
        let dialog = ServerConfigDialog::open(&Fake, &host, "Main", "", "");
        assert_eq!(dialog.file_label, "No file.");
        assert!(dialog.result.1);
        assert!(dialog
            .result
            .0
            .starts_with("No server folder is set for 'Main'"));
        assert_eq!(dialog.version, Version::Master);
        assert!(dialog
            .version_tip()
            .ends_with("The server has not reported its version yet."));

        let dialog = ServerConfigDialog::open(&Fake, &host, "Main", "/srv/2.5.0", "");
        assert_eq!(dialog.version, Version::V25);
        assert!(dialog.dirty);
        assert_eq!(
            dialog.file_label,
            "/srv/2.5.0/casparcg.config (not there yet)"
        );
    }

    // difference: panel-settings/dialogs-egui-modals-windows
    #[test]
    fn closing_with_changes_asks_and_busy_refuses() {
        let (mut dialog, _) = opened();
        assert_eq!(dialog.press_close(), Request::Close);
        dialog.changed();
        assert_eq!(dialog.press_close(), Request::None);
        dialog.busy = true;
        assert_eq!(dialog.press_close(), Request::None);
        assert_eq!(
            dialog.result.0,
            "Restarting the server - this window closes once that is done."
        );
        dialog.restart_finished("");
        assert!(!dialog.busy);
        assert!(dialog
            .result
            .0
            .starts_with("Saved, and the server started with it."));
    }
}
