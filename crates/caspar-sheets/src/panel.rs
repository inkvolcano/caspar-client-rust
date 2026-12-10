//! `Widgets/SheetsPanelWidget`'s logic: a Google Sheet's tab as a table, with
//! operator buttons (per row and standalone) that play, update, stop or toggle
//! templates with the row's values (`extensions.json` in the project folder).
//!
//! [`SheetsPanelModel`] holds everything the widget held and does what its
//! slots did; the egui panel ([`crate::panel_ui`]) only draws it. Fetches run
//! on a tokio runtime and come back through [`SheetsPanelModel::pump`], called
//! once per frame.

use crate::project::SheetsProject;
use crate::resolver::{now_ms, percent_encode, SheetDataResolver};
use crate::rows::SheetRow;
use crate::settings::Settings;
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, OnceLock};

/// How often the sheet is read by default, in seconds.
pub const DEFAULT_POLL_SECONDS: i32 = 30;
/// Flash is history; templates always use layer 1.
pub const TEMPLATE_FLASHLAYER: i32 = 1;
/// The poll choices: label and seconds (0 = off).
pub const POLL_CHOICES: [(&str, i32); 6] = [
    ("10s", 10),
    ("30s", 30),
    ("1m", 60),
    ("2m", 120),
    ("5m", 300),
    ("Off", 0),
];
/// `TemplateData::DEFAULT_COMPONENT_DATA_XML`, with its escaped quotes.
pub const DEFAULT_COMPONENT_DATA_XML: &str =
    "<componentData id=\\\"#KEY\\\"><data id=\\\"text\\\" value=\\\"#VALUE\\\"/></componentData>";
/// `Panel::DEFAULT_SHEETS_HEIGHT`, `Panel::COMPACT_SHEETS_HEIGHT`.
pub const DEFAULT_SHEETS_HEIGHT: f32 = 320.0;
/// The panel's height when collapsed.
pub const COMPACT_SHEETS_HEIGHT: f32 = 25.0;

/// One operator button definition, stored in `<project>/extensions.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetsActionDef {
    /// May contain `{COLUMN}` placeholders (row scope).
    pub label: String,
    /// `#rrggbb`, or empty for the default.
    pub color: String,
    /// e.g. `SEVILLE/card`.
    pub template_name: String,
    /// The channel it plays on.
    pub channel: i32,
    /// The video layer it plays on.
    pub videolayer: i32,
    /// `key=value,key2={COLUMN}` pairs.
    pub data: String,
    /// play | stop | update | toggle
    pub action: String,
}

impl Default for SheetsActionDef {
    fn default() -> Self {
        Self {
            label: String::new(),
            color: String::new(),
            template_name: String::new(),
            channel: 1,
            videolayer: 20,
            data: String::new(),
            action: String::new(),
        }
    }
}

impl SheetsActionDef {
    /// The definition as `extensions.json` stores it.
    pub fn to_json(&self) -> Value {
        let mut obj = Map::new();
        obj.insert("label".into(), Value::from(self.label.as_str()));
        obj.insert("color".into(), Value::from(self.color.as_str()));
        obj.insert("template".into(), Value::from(self.template_name.as_str()));
        obj.insert("channel".into(), Value::from(self.channel));
        obj.insert("layer".into(), Value::from(self.videolayer));
        obj.insert("data".into(), Value::from(self.data.as_str()));
        obj.insert("action".into(), Value::from(self.action.as_str()));
        Value::Object(obj)
    }

    /// A definition from `extensions.json`; missing keys read as empty.
    pub fn from_json(obj: &Map<String, Value>) -> Self {
        let text = |key: &str| crate::qjson::to_string(obj.get(key));
        Self {
            label: text("label"),
            color: text("color"),
            template_name: text("template"),
            channel: crate::qjson::to_int(obj.get("channel"), 1),
            videolayer: crate::qjson::to_int(obj.get("layer"), 20),
            data: text("data"),
            action: crate::qjson::to_string_or(obj.get("action"), "play"),
        }
    }
}

/// A tab's buttons.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetsTabActions {
    /// Drawn on every data row, placeholders resolved per row.
    pub row_buttons: Vec<SheetsActionDef>,
    /// Drawn once above the table.
    pub standalone: Vec<SheetsActionDef>,
}

/// Every tab's buttons, by tab name.
pub type Extensions = BTreeMap<String, SheetsTabActions>;

/// `extensions.json` text as `loadExtensions` reads it.
pub fn extensions_from_json(text: &[u8]) -> Extensions {
    let mut out = Extensions::new();
    let root = crate::qjson::parse_object(text);
    let tabs = match root.get("tabs") {
        Some(Value::Object(tabs)) => tabs.clone(),
        _ => Map::new(),
    };
    let defs = |tab: &Map<String, Value>, key: &str| -> Vec<SheetsActionDef> {
        match tab.get(key) {
            Some(Value::Array(items)) => items
                .iter()
                .map(|v| match v {
                    Value::Object(o) => SheetsActionDef::from_json(o),
                    _ => SheetsActionDef::from_json(&Map::new()),
                })
                .collect(),
            _ => Vec::new(),
        }
    };
    for (name, tab) in &tabs {
        let tab = match tab {
            Value::Object(o) => o.clone(),
            _ => Map::new(),
        };
        out.insert(
            name.clone(),
            SheetsTabActions {
                row_buttons: defs(&tab, "rowButtons"),
                standalone: defs(&tab, "standalone"),
            },
        );
    }
    out
}

/// `extensions.json` as `saveExtensions` writes it (indented, tabs with no
/// buttons left out).
pub fn extensions_to_json(extensions: &Extensions) -> String {
    let mut tabs = Map::new();
    for (name, actions) in extensions {
        if actions.row_buttons.is_empty() && actions.standalone.is_empty() {
            continue;
        }
        let mut tab = Map::new();
        tab.insert(
            "rowButtons".into(),
            Value::Array(actions.row_buttons.iter().map(|d| d.to_json()).collect()),
        );
        tab.insert(
            "standalone".into(),
            Value::Array(actions.standalone.iter().map(|d| d.to_json()).collect()),
        );
        tabs.insert(name.clone(), Value::Object(tab));
    }
    let mut root = Map::new();
    root.insert("version".into(), Value::from(1));
    root.insert("tabs".into(), Value::Object(tabs));
    crate::qjson::indented(&Value::Object(root))
}

/// The button definitions in `<folder>/extensions.json`; none when unreadable.
pub fn load_extensions(folder: &str) -> Extensions {
    match std::fs::read(Path::new(folder).join("extensions.json")) {
        Ok(bytes) => extensions_from_json(&bytes),
        Err(_) => Extensions::new(),
    }
}

/// Writes the button definitions to `<folder>/extensions.json`.
pub fn save_extensions(folder: &str, extensions: &Extensions) -> Result<(), String> {
    std::fs::write(
        Path::new(folder).join("extensions.json"),
        extensions_to_json(extensions),
    )
    .map_err(|_| "Could not write extensions.json".to_string())
}

/// `{HEADER}` replaced by the row's value for every header, in header order.
/// Outside the rows, the text as it is.
pub fn resolve_placeholders(
    text: &str,
    headers: &[String],
    rows: &[Vec<String>],
    row_index: i32,
) -> String {
    if row_index < 0 || row_index as usize >= rows.len() {
        return text.to_string();
    }
    let row = &rows[row_index as usize];
    let mut result = text.to_string();
    for (col, header) in headers.iter().enumerate() {
        let value = row.get(col).map(String::as_str).unwrap_or("");
        result = result.replace(&format!("{{{header}}}"), value);
    }
    result
}

/// `"key=value,key2=value2"` as componentData XML, built from the same
/// pre-escaped component the rundown's template items use.
pub fn build_template_data_xml(resolved_data: &str) -> String {
    let mut xml = String::from("<templateData>");
    for pair in resolved_data.split(',').filter(|p| !p.is_empty()) {
        let Some(eq) = pair.find('=') else { continue };
        if eq == 0 {
            continue;
        }
        let component = DEFAULT_COMPONENT_DATA_XML
            .replace("#KEY", qt_trimmed(&pair[..eq]))
            .replace(
                "#VALUE",
                &caspar_common::xml::encode(qt_trimmed(&pair[eq + 1..])).replace('\\', "\\\\"),
            );
        xml += &component;
    }
    xml += "</templateData>";
    xml
}

/// `QString::trimmed`: `QChar::isSpace` at both ends.
fn qt_trimmed(text: &str) -> &str {
    text.trim_matches(|c: char| {
        matches!(c, '\t'..='\r' | ' ' | '\u{85}' | '\u{a0}')
            || (c as u32 > 0xff && c.is_whitespace())
    })
}

fn placeholder_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{([^}]+)\}").unwrap())
}

/// A row button is left out of a row when it names columns and every one of
/// them is empty there (set-header rows, spacer rows).
pub fn row_button_shown(def: &SheetsActionDef, headers: &[String], row: &[String]) -> bool {
    let text = format!("{}{}", def.data, def.label);
    let mut has_placeholders = false;
    let mut any_resolved = false;
    for capture in placeholder_regex().captures_iter(&text) {
        has_placeholders = true;
        if let Some(col) = headers.iter().position(|h| h == &capture[1]) {
            if row.get(col).is_some_and(|v| !qt_trimmed(v).is_empty()) {
                any_resolved = true;
            }
        }
    }
    !has_placeholders || any_resolved
}

/// The on-air key of row button `button` on `row`.
pub fn row_toggle_key(project: &str, tab: &str, row: usize, button: usize) -> String {
    format!("{project}|{tab}|row{row}|{button}")
}

/// The on-air key of standalone button `button`.
pub fn standalone_toggle_key(project: &str, tab: &str, button: usize) -> String {
    format!("{project}|{tab}|standalone|{button}")
}

/// The settings row holding a tab's hidden columns.
pub fn hidden_columns_key(project: &str, tab: &str) -> String {
    format!("SheetsHiddenCols_{project}|{tab}")
}

/// `https://sheets.googleapis.com/v4/spreadsheets/<id>?fields=sheets.properties&key=<key>`.
pub fn tabs_url(api: &str, project: &SheetsProject) -> String {
    format!(
        "{api}/v4/spreadsheets/{}?fields=sheets.properties&key={}",
        project.spreadsheet_id, project.api_key
    )
}

/// `.../values/<tab, percent-encoded>?key=<key>`.
pub fn values_url(api: &str, project: &SheetsProject, tab: &str) -> String {
    format!(
        "{api}/v4/spreadsheets/{}/values/{}?key={}",
        project.spreadsheet_id,
        percent_encode(tab),
        project.api_key
    )
}

/// The URL with its API key hidden, for the HTTP log.
pub fn redacted_url(url: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new("key=[^&]+").unwrap())
        .replace_all(url, "key=REDACTED")
        .into_owned()
}

/// `describeSheetError`: the HTTP status and Google's own message (its JSON
/// body says exactly what is wrong), or the network error.
pub fn describe_sheet_error(status: i32, body: &[u8], error_string: &str) -> String {
    let message = match crate::qjson::parse_object(body).get("error") {
        Some(Value::Object(e)) => crate::qjson::to_string(e.get("message")),
        _ => String::new(),
    };
    if status > 0 && !message.is_empty() {
        format!("HTTP {status}: {message}")
    } else if status > 0 {
        format!("HTTP {status}: {error_string}")
    } else {
        error_string.to_string()
    }
}

/// The tab names in a spreadsheet's `sheets.properties`.
pub fn tab_names(body: &[u8]) -> Vec<String> {
    let root = crate::qjson::parse_object(body);
    let Some(Value::Array(sheets)) = root.get("sheets") else {
        return Vec::new();
    };
    sheets
        .iter()
        .map(|s| {
            let title = s.get("properties").and_then(|p| p.get("title"));
            crate::qjson::to_string(title)
        })
        .collect()
}

/// A values reply as headers (the first row) and data rows. Cells that are
/// not strings are empty, as `QJsonValue::toString` makes them.
pub fn values_table(body: &[u8]) -> (Vec<String>, Vec<Vec<String>>) {
    let root = crate::qjson::parse_object(body);
    let Some(Value::Array(values)) = root.get("values") else {
        return (Vec::new(), Vec::new());
    };
    let mut headers = Vec::new();
    let mut rows = Vec::new();
    for (i, row) in values.iter().enumerate() {
        let cells: Vec<String> = match row {
            Value::Array(cells) => cells
                .iter()
                .map(|c| crate::qjson::to_string(Some(c)))
                .collect(),
            _ => Vec::new(),
        };
        if i == 0 {
            headers = cells;
        } else {
            rows.push(cells);
        }
    }
    (headers, rows)
}

/// The rows the cache holds: every header with the row's value (or empty).
pub fn cache_rows(headers: &[String], rows: &[Vec<String>]) -> Vec<SheetRow> {
    rows.iter()
        .map(|row| {
            headers
                .iter()
                .enumerate()
                .map(|(c, h)| (h.clone(), row.get(c).cloned().unwrap_or_default()))
                .collect::<SheetRow>()
        })
        .filter(|entry| !entry.is_empty())
        .collect()
}

/// What the panel asks the rest of the client to do.
pub trait SheetsHost: Send + Sync {
    /// The device by name is known and connected.
    fn device_connected(&self, device: &str) -> bool;
    /// Plays `template` with `data_xml`.
    fn play_template(
        &self,
        device: &str,
        channel: i32,
        layer: i32,
        flash_layer: i32,
        template: &str,
        data_xml: &str,
    );
    /// Sends new data to a template on air.
    fn update_template(
        &self,
        device: &str,
        channel: i32,
        layer: i32,
        flash_layer: i32,
        data_xml: &str,
    );
    /// Stops a template.
    fn stop_template(&self, device: &str, channel: i32, layer: i32, flash_layer: i32);
    /// `EventManager::fireChannelActivityEvent`.
    fn channel_activity(&self, channel: i32, layer: i32, label: &str, kind: &str, on_air: bool);
    /// `EventManager::playoutAction` (the as-run log).
    fn playout_action(&self, action: &str, label: &str, device: &str, channel: i32, layer: i32);
    /// `HttpResponseLog::logResponse`.
    fn log_response(&self, _method: &str, _url: &str, _status: i32, _body: &str) {}
    /// The library's template names, for the actions dialog.
    fn template_names(&self) -> Vec<String> {
        Vec::new()
    }
}

/// What a finished fetch brought back.
#[derive(Debug, Clone)]
pub enum Fetched {
    /// The tab list.
    Tabs {
        /// The tab names, or why they could not be read.
        result: Result<Vec<String>, String>,
    },
    /// A tab's rows.
    Values {
        /// The project read.
        project: SheetsProject,
        /// The tab read.
        tab: String,
        /// The headers and rows, or why they could not be read.
        result: Result<(Vec<String>, Vec<Vec<String>>), String>,
    },
}

/// The panel's state.
pub struct SheetsPanelModel {
    /// The settings.
    pub settings: Arc<dyn Settings>,
    /// Where rows are read.
    pub resolver: SheetDataResolver,
    /// The rest of the client.
    pub host: Arc<dyn SheetsHost>,
    runtime: Option<tokio::runtime::Handle>,
    sender: mpsc::Sender<Fetched>,
    receiver: mpsc::Receiver<Fetched>,

    /// The projects found.
    pub projects: Vec<SheetsProject>,
    /// The project chosen.
    pub project_index: Option<usize>,
    /// The chosen project's tabs.
    pub tabs: Vec<String>,
    /// The tab chosen.
    pub tab_index: Option<usize>,
    /// Every tab's button definitions.
    pub tab_actions: Extensions,
    /// The tab's column headers.
    pub headers: Vec<String>,
    /// The tab's rows.
    pub rows: Vec<Vec<String>>,
    /// Which project and tab the table was drawn for.
    pub rendered_for: String,
    /// Toggle keys on air, and the `channel/layer` each plays on.
    pub lit_toggles: BTreeMap<String, String>,
    /// The status line.
    pub status: String,
    /// How often the tab is read, in seconds; 0 is off.
    pub poll_seconds: i32,
    /// Whether the panel is collapsed.
    pub collapsed: bool,
    /// When the next poll is due (ms), `None` with polling off.
    next_poll: Option<i64>,
    /// Bumped whenever the table must be drawn again.
    pub generation: u64,
}

impl SheetsPanelModel {
    /// The panel, its poll interval from `SheetsPollSeconds`, its projects
    /// discovered. Fetches go to `runtime` (none: nothing is fetched, for
    /// tests and previews).
    pub fn new(
        settings: Arc<dyn Settings>,
        resolver: SheetDataResolver,
        host: Arc<dyn SheetsHost>,
        runtime: Option<tokio::runtime::Handle>,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let mut poll_seconds = DEFAULT_POLL_SECONDS;
        let value = settings.get("SheetsPollSeconds");
        if !value.is_empty() {
            poll_seconds = qtcompat::to_int(&value).unwrap_or(0);
        }
        if !POLL_CHOICES.iter().any(|(_, s)| *s == poll_seconds) {
            poll_seconds = 30;
        }
        let collapsed = settings.get("PanelCollapsed_Sheets") == "true";
        let mut model = Self {
            settings,
            resolver,
            host,
            runtime,
            sender,
            receiver,
            projects: Vec::new(),
            project_index: None,
            tabs: Vec::new(),
            tab_index: None,
            tab_actions: Extensions::new(),
            headers: Vec::new(),
            rows: Vec::new(),
            rendered_for: String::new(),
            lit_toggles: BTreeMap::new(),
            status: String::new(),
            poll_seconds,
            collapsed,
            next_poll: None,
            generation: 0,
        };
        model.apply_poll_interval(now_ms());
        model.discover_projects();
        model
    }

    /// The project chosen.
    pub fn current_project(&self) -> Option<&SheetsProject> {
        self.project_index.and_then(|i| self.projects.get(i))
    }

    /// The chosen project's name; empty when none.
    pub fn project_name(&self) -> String {
        self.current_project()
            .map(|p| p.name.clone())
            .unwrap_or_default()
    }

    /// The chosen tab's name; empty when none.
    pub fn current_tab(&self) -> String {
        self.tab_index
            .and_then(|i| self.tabs.get(i))
            .cloned()
            .unwrap_or_default()
    }

    /// `project|tab`, what [`rendered_for`](Self::rendered_for) is compared with.
    pub fn render_key(&self) -> String {
        format!("{}|{}", self.project_name(), self.current_tab())
    }

    fn redraw(&mut self) {
        self.rendered_for = self.render_key();
        self.generation += 1;
    }

    /// Sets the status line.
    pub fn set_status(&mut self, text: impl Into<String>) {
        self.status = text.into();
    }

    /// Refresh Projects.
    pub fn discover_projects(&mut self) {
        let registry = self.resolver.registry();
        registry.write().unwrap().discover(&*self.settings);
        self.projects = registry.read().unwrap().projects().to_vec();

        let last = self.settings.get("SheetsPanelProject");
        self.project_index = if self.projects.is_empty() {
            None
        } else {
            Some(
                self.projects
                    .iter()
                    .position(|p| p.name == last)
                    .unwrap_or(0),
            )
        };

        if self.projects.is_empty() {
            self.set_status("No project.js found in any device template path");
        } else {
            self.project_changed();
        }
    }

    /// Chooses project `index` and reads its tabs.
    pub fn select_project(&mut self, index: usize) {
        if index < self.projects.len() && Some(index) != self.project_index {
            self.project_index = Some(index);
            self.project_changed();
        }
    }

    fn project_changed(&mut self) {
        let Some(project) = self.current_project().cloned() else {
            return;
        };
        self.settings.set("SheetsPanelProject", &project.name);
        self.tab_actions = load_extensions(&project.folder);
        self.fetch_tabs();
    }

    /// Chooses tab `index` and reads its rows.
    pub fn select_tab(&mut self, index: usize) {
        if index < self.tabs.len() && Some(index) != self.tab_index {
            self.tab_index = Some(index);
            let tab = self.current_tab();
            if tab.is_empty() {
                return;
            }
            self.settings.set("SheetsPanelTab", &tab);
            self.fetch_values();
        }
    }

    /// The refresh button.
    pub fn refresh(&mut self) {
        self.fetch_tabs();
    }

    /// Sets and saves the poll interval.
    pub fn set_poll_seconds(&mut self, seconds: i32) {
        self.poll_seconds = seconds;
        self.settings.set("SheetsPollSeconds", &seconds.to_string());
        self.apply_poll_interval(now_ms());
    }

    fn apply_poll_interval(&mut self, now: i64) {
        self.next_poll = (self.poll_seconds > 0).then(|| now + self.poll_seconds as i64 * 1000);
    }

    /// Collapses or expands the panel and saves it.
    pub fn toggle_collapsed(&mut self) {
        self.collapsed = !self.collapsed;
        self.settings.set(
            "PanelCollapsed_Sheets",
            if self.collapsed { "true" } else { "false" },
        );
    }

    /// Reads the chosen project's tab list in the background.
    pub fn fetch_tabs(&mut self) {
        let Some(project) = self.current_project().cloned() else {
            return;
        };
        self.set_status("Fetching tabs...");
        self.resolver.note_client_read(&project.spreadsheet_id);
        let url = tabs_url(&self.resolver.sheets_api(), &project);
        let http = self.resolver.http();
        let host = self.host.clone();
        let sender = self.sender.clone();
        self.spawn(async move {
            let result = get(&http, &url, &*host).await.map(|body| tab_names(&body));
            let _ = sender.send(Fetched::Tabs { result });
        });
    }

    /// Reads the chosen tab's rows in the background.
    pub fn fetch_values(&mut self) {
        let Some(project) = self.current_project().cloned() else {
            return;
        };
        let tab = self.current_tab();
        if tab.is_empty() {
            return;
        }
        self.resolver.note_client_read(&project.spreadsheet_id);
        let url = values_url(&self.resolver.sheets_api(), &project, &tab);
        let http = self.resolver.http();
        let host = self.host.clone();
        let sender = self.sender.clone();
        self.spawn(async move {
            let result = get(&http, &url, &*host)
                .await
                .map(|body| values_table(&body));
            let _ = sender.send(Fetched::Values {
                project,
                tab,
                result,
            });
        });
    }

    fn spawn(&self, task: impl std::future::Future<Output = ()> + Send + 'static) {
        if let Some(runtime) = &self.runtime {
            runtime.spawn(task);
        }
    }

    /// Takes in finished fetches and runs the poll. Once per frame.
    pub fn pump(&mut self) {
        while let Ok(fetched) = self.receiver.try_recv() {
            self.apply(fetched);
        }
        let now = now_ms();
        if self.next_poll.is_some_and(|due| now >= due) {
            self.apply_poll_interval(now);
            self.fetch_values();
        }
    }

    /// A finished fetch.
    pub fn apply(&mut self, fetched: Fetched) {
        match fetched {
            Fetched::Tabs { result } => match result {
                Err(e) => self.set_status(format!("Tabs failed \u{2014} {e}")),
                Ok(names) => {
                    let mut previous = self.current_tab();
                    if previous.is_empty() {
                        previous = self.settings.get("SheetsPanelTab");
                    }
                    self.tabs = names;
                    self.tab_index = if self.tabs.is_empty() {
                        None
                    } else {
                        Some(self.tabs.iter().position(|t| *t == previous).unwrap_or(0))
                    };
                    self.fetch_values();
                }
            },
            Fetched::Values {
                project,
                tab,
                result,
            } => match result {
                Err(e) => self.set_status(format!("Fetch failed \u{2014} {e}")),
                Ok((headers, rows)) => {
                    let unchanged = self.rendered_for == self.render_key()
                        && headers == self.headers
                        && rows == self.rows;
                    self.headers = headers;
                    self.rows = rows;

                    let cache = cache_rows(&self.headers, &self.rows);
                    if !cache.is_empty() {
                        let resolver = self.resolver.clone();
                        self.spawn(async move {
                            resolver.warm_cache(&project, &tab, &cache).await;
                        });
                    }
                    if !unchanged {
                        self.redraw();
                    }
                    let clock = chrono::Local::now().format("%H:%M:%S");
                    self.set_status(format!("Fetched {} \u{b7} {clock}", self.current_tab()));
                    self.apply_poll_interval(now_ms());
                }
            },
        }
    }

    /// The chosen tab's button definitions.
    pub fn actions(&self) -> SheetsTabActions {
        self.tab_actions
            .get(&self.current_tab())
            .cloned()
            .unwrap_or_default()
    }

    // ---- columns ----

    /// The chosen tab's hidden columns.
    pub fn hidden_columns(&self) -> BTreeSet<String> {
        if self.current_tab().is_empty() {
            return BTreeSet::new();
        }
        self.settings
            .get(&hidden_columns_key(
                &self.project_name(),
                &self.current_tab(),
            ))
            .split('\t')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// Hides or shows `column` and saves it.
    pub fn set_column_hidden(&mut self, column: &str, hidden: bool) {
        let mut current = self.hidden_columns();
        if hidden {
            current.insert(column.to_string());
        } else {
            current.remove(column);
        }
        let names: Vec<String> = current.into_iter().collect();
        self.settings.set(
            &hidden_columns_key(&self.project_name(), &self.current_tab()),
            &names.join("\t"),
        );
        self.redraw();
    }

    /// Shows every column.
    pub fn show_all_columns(&mut self) {
        self.settings.set(
            &hidden_columns_key(&self.project_name(), &self.current_tab()),
            "",
        );
        self.redraw();
    }

    /// The Columns menu: every named header and whether it shows.
    pub fn column_menu(&self) -> Vec<(String, bool)> {
        let hidden = self.hidden_columns();
        self.headers
            .iter()
            .filter(|h| !qt_trimmed(h).is_empty())
            .map(|h| (h.clone(), !hidden.contains(h)))
            .collect()
    }

    // ---- buttons ----

    /// The row buttons drawn on a row: (button index, label, toggle key, lit).
    pub fn row_buttons(&self, row: usize) -> Vec<(usize, String, String, bool)> {
        let actions = self.actions();
        let (project, tab) = (self.project_name(), self.current_tab());
        let cells = self.rows.get(row).cloned().unwrap_or_default();
        actions
            .row_buttons
            .iter()
            .enumerate()
            .filter(|(_, def)| row_button_shown(def, &self.headers, &cells))
            .map(|(i, def)| {
                let key = row_toggle_key(&project, &tab, row, i);
                let lit = self.lit_toggles.contains_key(&key);
                (
                    i,
                    resolve_placeholders(&def.label, &self.headers, &self.rows, row as i32),
                    key,
                    lit,
                )
            })
            .collect()
    }

    /// The standalone buttons: (button index, label, toggle key, lit).
    pub fn standalone_buttons(&self) -> Vec<(usize, String, String, bool)> {
        let (project, tab) = (self.project_name(), self.current_tab());
        self.actions()
            .standalone
            .iter()
            .enumerate()
            .map(|(i, def)| {
                let key = standalone_toggle_key(&project, &tab, i);
                let lit = self.lit_toggles.contains_key(&key);
                (i, def.label.clone(), key, lit)
            })
            .collect()
    }

    fn clear_lit_toggles_for_target(&mut self, target: &str, except: &str) {
        let before = self.lit_toggles.len();
        self.lit_toggles
            .retain(|key, t| !(t == target && key != except));
        if self.lit_toggles.len() != before {
            self.generation += 1;
        }
    }

    /// A button was pressed: `row` is the data row, `-1` for a standalone one.
    pub fn execute_action(&mut self, def: &SheetsActionDef, row: i32, toggle_key: &str) {
        let Some(project) = self.current_project().cloned() else {
            return;
        };
        let device = project.device_name.clone();
        if !self.host.device_connected(&device) {
            self.set_status(format!("Device not connected: {device}"));
            return;
        }

        let resolved = resolve_placeholders(&def.data, &self.headers, &self.rows, row);
        let data_xml = build_template_data_xml(&resolved);
        let label = resolve_placeholders(&def.label, &self.headers, &self.rows, row);
        let target = format!("{}/{}", def.channel, def.videolayer);
        let (ch, layer) = (def.channel, def.videolayer);

        let mut effective = def.action.clone();
        if def.action == "toggle" {
            effective = if self.lit_toggles.contains_key(toggle_key) {
                "stop".into()
            } else {
                "play".into()
            };
        }

        // Exclusive toggles per channel/layer: pressing another toggle while
        // one is on air on the same layer stops that one (its out animation
        // plays) instead of overwriting it. Press again to play.
        if def.action == "toggle" && effective == "play" {
            let conflict = self
                .lit_toggles
                .iter()
                .find(|(key, t)| **t == target && key.as_str() != toggle_key)
                .map(|(key, _)| key.clone());
            if let Some(conflict) = conflict {
                self.host
                    .stop_template(&device, ch, layer, TEMPLATE_FLASHLAYER);
                self.lit_toggles.remove(&conflict);
                self.host
                    .channel_activity(ch, layer, &label, "TEMPLATE", false);
                self.host
                    .playout_action("STOP (Sheets)", &label, &device, ch, layer);
                self.set_status(format!("Stopped {target} \u{2014} press again to play"));
                self.generation += 1;
                return;
            }
        }

        match effective.as_str() {
            "play" => {
                self.host.play_template(
                    &device,
                    ch,
                    layer,
                    TEMPLATE_FLASHLAYER,
                    &def.template_name,
                    &data_xml,
                );
                self.host
                    .channel_activity(ch, layer, &label, "TEMPLATE", true);
            }
            "update" => {
                self.host
                    .update_template(&device, ch, layer, TEMPLATE_FLASHLAYER, &data_xml)
            }
            "stop" => {
                self.host
                    .stop_template(&device, ch, layer, TEMPLATE_FLASHLAYER);
                self.host
                    .channel_activity(ch, layer, &label, "TEMPLATE", false);
            }
            _ => {}
        }

        if def.action == "toggle" {
            if effective == "play" {
                self.lit_toggles
                    .insert(toggle_key.to_string(), target.clone());
            } else {
                self.lit_toggles.remove(toggle_key);
            }
        }

        // A plain play or stop on this layer ends any toggle lit for it (no
        // extra commands).
        if def.action != "toggle" && (effective == "play" || effective == "stop") {
            self.clear_lit_toggles_for_target(&target, "");
        }

        self.host.playout_action(
            &format!("{} (Sheets)", effective.to_uppercase()),
            &label,
            &device,
            ch,
            layer,
        );
    }

    /// The actions dialog saved: keep the tab's buttons and write the file.
    pub fn set_actions(&mut self, actions: SheetsTabActions) {
        let tab = self.current_tab();
        if tab.is_empty() {
            return;
        }
        self.tab_actions.insert(tab, actions);
        if let Some(project) = self.current_project().cloned() {
            if let Err(e) = save_extensions(&project.folder, &self.tab_actions) {
                self.set_status(e);
            }
        }
        self.redraw();
    }

    /// The template names for the actions dialog, sorted case-insensitively
    /// with duplicates removed.
    pub fn template_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for name in self.host.template_names() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names.sort_by_key(|a| a.to_lowercase());
        names
    }
}

/// One GET the way the panel's QNetworkAccessManager made it: a failure is
/// described and logged with the key redacted.
async fn get(http: &reqwest::Client, url: &str, host: &dyn SheetsHost) -> Result<Vec<u8>, String> {
    match http.get(url).send().await {
        // `reply->errorString()`: DNS, refused, TLS, offline.
        Err(e) => Err(crate::net_error::reply_error_string(&e)),
        Ok(response) => {
            let status = response.status().as_u16() as i32;
            let reason = response
                .status()
                .canonical_reason()
                .unwrap_or("")
                .to_string();
            let body = response
                .bytes()
                .await
                .map(|b| b.to_vec())
                .unwrap_or_default();
            if (200..300).contains(&status) {
                Ok(body)
            } else {
                host.log_response(
                    "GET",
                    &redacted_url(url),
                    status,
                    &String::from_utf8_lossy(&body),
                );
                let error_string = format!(
                    "Error transferring {} - server replied: {reason}",
                    redacted_url(url)
                );
                Err(describe_sheet_error(status, &body, &error_string))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn placeholders_and_skip_rule() {
        let headers = strings(&["NAME", "NUMBER", "SET"]);
        let rows = vec![strings(&["Ana", "7"]), strings(&["", " ", "Set 2"])];
        assert_eq!(
            resolve_placeholders("{NAME} #{NUMBER} {SET}", &headers, &rows, 0),
            "Ana #7 "
        );
        assert_eq!(
            resolve_placeholders("{NAME}", &headers, &rows, -1),
            "{NAME}"
        );
        let def = SheetsActionDef {
            label: "{NAME}".into(),
            data: "n={NUMBER},x={MISSING}".into(),
            ..Default::default()
        };
        assert!(row_button_shown(&def, &headers, &rows[0]));
        assert!(!row_button_shown(&def, &headers, &rows[1]));
        let plain = SheetsActionDef {
            label: "Go".into(),
            ..Default::default()
        };
        assert!(row_button_shown(&plain, &headers, &rows[1]));
    }

    // difference: sheets/error-texts-from-network
    #[test]
    fn errors_and_urls() {
        assert_eq!(
            describe_sheet_error(403, br#"{"error":{"message":"API key not valid"}}"#, "x"),
            "HTTP 403: API key not valid"
        );
        assert_eq!(describe_sheet_error(500, b"oops", "boom"), "HTTP 500: boom");
        assert_eq!(
            describe_sheet_error(0, b"", "Host not found"),
            "Host not found"
        );
        assert_eq!(
            redacted_url("https://x/v4/spreadsheets/abc/values/A%20B?key=SECRET&z=1"),
            "https://x/v4/spreadsheets/abc/values/A%20B?key=REDACTED&z=1"
        );
        let project = SheetsProject {
            spreadsheet_id: "abc".into(),
            api_key: "K".into(),
            ..Default::default()
        };
        assert_eq!(
            values_url("https://sheets.googleapis.com", &project, "Line up/1"),
            "https://sheets.googleapis.com/v4/spreadsheets/abc/values/Line%20up%2F1?key=K"
        );
    }

    #[test]
    fn values_and_tabs() {
        let (headers, rows) = values_table(br#"{"values":[["A","B"],["1"],["x","y",3]]}"#);
        assert_eq!(headers, strings(&["A", "B"]));
        assert_eq!(rows, vec![strings(&["1"]), strings(&["x", "y", ""])]);
        let cached = cache_rows(&headers, &rows);
        assert_eq!(cached[0].get("B").map(String::as_str), Some(""));
        assert_eq!(
            tab_names(br#"{"sheets":[{"properties":{"title":"One"}},{"properties":{}}]}"#),
            strings(&["One", ""])
        );
    }
}
