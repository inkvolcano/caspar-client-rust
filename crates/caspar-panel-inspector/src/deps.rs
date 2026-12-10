//! Stand-ins for crates that are not merged yet.
//!
//! The Inspector edits rundown items (`caspar-core` commands), reads the
//! database (`caspar-db`), and asks a handful of subsystems for answers (media
//! scanner, reference pictures, sheets, NDI, watch folders). None of those
//! crates is merged, so this file names the interface the panel needs from
//! each of them, as [`InspectorHost`]. The shell implements it over the real
//! crates; `examples/inspector.rs` implements it over mock data.
//!
//! Each item says which crate it stands in for. Reconciliation happens at
//! merge: the names of the properties are the C++ getter names without `get`,
//! so `getTransitionDuration()` is `"transitionDuration"`.

use std::fmt;

/// A rundown item, as the host knows it. Stands in for `AbstractCommand*`.
/// An id whose item has gone away answers `None` from [`InspectorHost::kind`],
/// which is what the C++ `QPointer<...>` checks were for.
pub type ItemId = u64;

/// Which command type an item is (the C++ `dynamic_cast` targets).
/// Stands in for caspar-core's command enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Anchor,
    Audio,
    BlendMode,
    Brightness,
    Chroma,
    ClearOutput,
    Clip,
    Commit,
    Contrast,
    Crop,
    Custom,
    DeckLinkInput,
    FadeToBlack,
    FileRecorder,
    Fill,
    Gateway,
    GpiOutput,
    Grid,
    Group,
    Html,
    HttpGet,
    HttpPost,
    ImageScroller,
    Keyer,
    Levels,
    Movie,
    NdiInput,
    Opacity,
    OscOutput,
    Perspective,
    Playout,
    Print,
    Reset,
    Rotation,
    RouteChannel,
    RouteVideolayer,
    Saturation,
    Separator,
    Shell,
    SolidColor,
    Still,
    StopAutoLoops,
    Template,
    Volume,
}

/// The library entry behind the selected item (`LibraryModel`). Stands in for
/// caspar-core's `LibraryModel`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibraryItem {
    pub device_name: String,
    pub name: String,
    pub label: String,
    /// `Rundown::MOVIE`, `Rundown::TEMPLATE`, ... as the C++ spells them.
    pub kind: String,
}

/// The library type names the Inspector compares against (`Rundown::` in Global.h).
pub mod rundown_type {
    pub const MOVIE: &str = "MOVIE";
    pub const AUDIO: &str = "AUDIO";
    pub const STILL: &str = "STILL";
    pub const TEMPLATE: &str = "TEMPLATE";
    pub const IMAGESCROLLER: &str = "IMAGESCROLLER";
    pub const AUTOPLAYGATEWAY: &str = "AUTOPLAYGATEWAY";
    pub const COMMANDGATEWAY: &str = "COMMANDGATEWAY";
    pub const FOCUSGATEWAY: &str = "FOCUSGATEWAY";
}

/// One template data row or HTTP data row (`KeyValueModel`). Stands in for
/// caspar-core's `KeyValueModel`; its own test (`KeyValueModelTest`) is ported
/// with it in `tests/key_value_model.rs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyValue {
    pub key: String,
    pub value: String,
    /// 0 text, 1 integer, 2 decimal, 3 boolean, 4 colour, 5 cycle.
    pub mode: i32,
    pub cycle_values: String,
}

impl KeyValue {
    pub fn new(key: &str, value: &str) -> Self {
        Self::with_mode(key, value, 0, "")
    }

    pub fn with_mode(key: &str, value: &str, mode: i32, cycle_values: &str) -> Self {
        Self {
            key: key.to_string(),
            value: value.to_string(),
            mode,
            cycle_values: cycle_values.to_string(),
        }
    }
}

/// The embedded transform of a content item (`TransformData`). Stands in for
/// caspar-core's `TransformData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransformData {
    pub fill: Option<TransformFill>,
    pub opacity: Option<f32>,
    pub rotation: Option<f32>,
    pub anchor: Option<(f32, f32)>,
    /// left, top, right, bottom
    pub crop: Option<[f32; 4]>,
    /// x, y, width, height
    pub clip: Option<[f32; 4]>,
    pub brightness: Option<f32>,
    pub contrast: Option<f32>,
    pub saturation: Option<f32>,
    pub volume: Option<f32>,
    pub entrance: Option<TransformEntrance>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransformFill {
    pub x: f32,
    pub y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    /// The fifth member of `TransformData::Fill`; the Inspector always writes false.
    pub flag: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransformEntrance {
    pub property: String,
    pub from: f32,
    pub to: f32,
    pub duration: i32,
    pub tween: String,
}

/// A property value. The C++ getters return `bool`, `int`, `float` or
/// `QString`; the few structured ones have their own variants.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i32),
    Float(f32),
    Text(String),
    TextList(Vec<String>),
    KeyValues(Vec<KeyValue>),
    Transform(Box<TransformData>),
    None,
}

impl Value {
    pub fn as_bool(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            _ => false,
        }
    }

    pub fn as_int(&self) -> i32 {
        match self {
            Value::Int(i) => *i,
            Value::Bool(b) => *b as i32,
            Value::Float(f) => *f as i32,
            _ => 0,
        }
    }

    pub fn as_float(&self) -> f32 {
        match self {
            Value::Float(f) => *f,
            Value::Int(i) => *i as f32,
            _ => 0.0,
        }
    }

    pub fn as_text(&self) -> String {
        match self {
            Value::Text(s) => s.clone(),
            _ => String::new(),
        }
    }

    pub fn as_text_list(&self) -> Vec<String> {
        match self {
            Value::TextList(l) => l.clone(),
            _ => Vec::new(),
        }
    }

    pub fn as_key_values(&self) -> Vec<KeyValue> {
        match self {
            Value::KeyValues(l) => l.clone(),
            _ => Vec::new(),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

/// The database lists the Inspector fills its combo boxes from
/// (`DatabaseManager::getTween()` and friends). Stands in for caspar-db.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListKind {
    Tween,
    Transition,
    Direction,
    BlendMode,
    Chroma,
    /// Format names (`getFormat()`), for DeckLink input.
    Format,
    OscOutput,
    /// The connected servers that are not shadow systems (`DeviceManager`).
    Device,
}

/// A server as the database has it (`DeviceModel`). Stands in for caspar-db.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceInfo {
    pub id: i32,
    pub name: String,
    pub address: String,
    pub port: i32,
    /// Comma separated, one per channel, as `getChannelFormats()` returns it.
    pub channel_formats: String,
    pub locked_channel: i32,
    pub template_path: String,
    pub shadow: bool,
}

/// A video format (`FormatModel`). Stands in for caspar-db.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormatInfo {
    pub width: i32,
    pub height: i32,
    /// `getFramesPerSecond()` is a string in the database; this is its `toDouble()`.
    pub fps: f64,
}

/// Things the Inspector tells the rest of the client (`EventManager::fire...`).
/// The panel delivers its own events to its own sections before handing them
/// to the host, so the host must not feed these back in.
#[derive(Clone, Debug, PartialEq)]
pub enum InspectorEvent {
    Preview,
    DeviceChanged(String),
    ChannelChanged(i32),
    VideolayerChanged(i32),
    TargetChanged(String),
    LabelChanged(String),
    UnitSettingsChanged,
    AutoPlayChanged(bool),
    Statusbar(String, i32),
    ExecutePlayout(PlayoutType),
}

/// The playout command a section asks for (`Playout::PlayoutType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayoutType {
    Invoke,
    Update,
}

/// An answer that may still be on its way.
#[derive(Clone, Debug, PartialEq)]
pub enum Pending<T> {
    Waiting,
    Ready(T),
}

/// What the server's media scanner says about a file (`MediaInfoClient`).
#[derive(Clone, Debug, PartialEq)]
pub struct MediaInfo {
    pub text: String,
    pub known: bool,
}

/// A template's `window.sheetConnection` (`TemplateSheetConnection`). Stands in
/// for caspar-sheets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetConnection {
    pub tab: String,
    pub blocks: Vec<(String, i32)>,
    pub declared: bool,
    pub sets_column: String,
    pub sets_digit: bool,
}

impl SheetConnection {
    pub fn counts_sets(&self) -> bool {
        !self.sets_column.is_empty()
    }
    pub fn is_valid(&self) -> bool {
        !self.tab.is_empty()
    }
    pub fn has_blocks(&self) -> bool {
        !self.blocks.is_empty()
    }
    pub fn fields(&self) -> Vec<String> {
        self.blocks.iter().map(|(f, _)| f.clone()).collect()
    }
}

/// One sheet row (`SheetRow`, a `QMap<QString, QString>`: keys sorted).
pub type SheetRow = std::collections::BTreeMap<String, String>;

/// Where a set of rows came from (`SheetRowsOrigin`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetRowsOrigin {
    pub source: SheetSource,
    /// Seconds since the rows were stored, or `None` when the source cannot say.
    pub age_seconds: Option<i64>,
    /// `cachedAt` as `yyyy-MM-dd HH:mm:ss`, for the tooltip.
    pub cached_at_text: String,
    pub columns: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetSource {
    Memory,
    Cache,
    #[default]
    Sheet,
    Proxy,
}

impl SheetRowsOrigin {
    pub fn is_cached(&self) -> bool {
        matches!(self.source, SheetSource::Memory | SheetSource::Cache)
    }
    pub fn describe(&self) -> &'static str {
        match self.source {
            SheetSource::Memory | SheetSource::Cache => "cache",
            SheetSource::Proxy => "proxy",
            SheetSource::Sheet => "live",
        }
    }
}

/// An EBU OGraf manifest's editable fields (`Ograf::Manifest`, `Ograf::fieldsFor`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OgrafManifest {
    pub valid: bool,
    pub error: String,
    pub name: String,
    pub fields: Vec<OgrafField>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OgrafField {
    pub key: String,
    pub value: String,
    pub label: String,
    pub mode: i32,
    pub cycle_values: String,
}

/// What reading a template file for its function names found
/// (`TemplateScan` in src/Common, by interface).
#[derive(Clone, Debug, PartialEq)]
pub enum TemplateScanRead {
    /// The file does not exist, or could not be read.
    Missing,
    /// Too large to scan on a selection; the size in bytes.
    Skipped(i64),
    /// The scan cache had it.
    Cached(Vec<String>),
    /// The scannable text (embedded base64 payloads left out).
    Text(String),
}

/// Everything the Inspector asks of the rest of the client. Most methods have
/// defaults that answer "nothing", so a host implements what it has.
pub trait InspectorHost {
    // ---- items (caspar-core) ----
    /// `None` when the item no longer exists.
    fn kind(&self, item: ItemId) -> Option<ItemKind>;
    fn get(&self, item: ItemId, property: &str) -> Value;
    fn set(&mut self, item: ItemId, property: &str, value: Value);

    // ---- database (caspar-db) ----
    fn list(&self, _list: ListKind) -> Vec<String> {
        Vec::new()
    }
    /// `getConfigurationByName(name).getValue()`.
    fn config(&self, _name: &str) -> String {
        String::new()
    }
    fn set_config(&mut self, _name: &str, _value: &str) {}
    /// `getDeviceByName`; `None` where the C++ gets a model with an empty name.
    fn device(&self, _name: &str) -> Option<DeviceInfo> {
        None
    }
    /// `getFormat(name)`; a default (all zero) format when unknown, as the C++.
    fn format(&self, _name: &str) -> FormatInfo {
        FormatInfo::default()
    }
    /// The names of one kind of library entry on one server
    /// (`getLibraryByDeviceId` filtered on type), unfiltered by the Library panel.
    fn library_names(&self, _device_id: i32, _kind: &str) -> Vec<String> {
        Vec::new()
    }

    // ---- events (caspar-core EventManager) ----
    fn emit(&mut self, _event: InspectorEvent) {}
    /// `RundownWidgetHelper::invalidateConfigCache()`.
    fn invalidate_config_cache(&mut self) {}

    // ---- gateways (caspar-rundown) ----
    /// `(gatewayId, label)` of every gateway entrance of this library type.
    fn gateway_entrances(&self, _item_type: &str) -> Vec<(String, String)> {
        Vec::new()
    }
    fn gateway_exit_labels(&self, _gateway_id: &str) -> Vec<String> {
        Vec::new()
    }

    // ---- metadata ----
    /// Ask the media scanner about a file; called again each frame until ready.
    /// `None`: nothing to show.
    fn media_info(&mut self, _device: &str, _name: &str, _still: bool) -> Pending<Option<MediaInfo>> {
        Pending::Ready(None)
    }
    /// `TimeTriggerRules::normalised`: `HH:mm:ss`, or empty when not a time.
    fn normalise_time(&self, text: &str) -> String {
        text.to_string()
    }
    /// The reference picture decoded for a preview (`ReferenceImage::decode`).
    fn reference_preview(&mut self, _picture: &str) -> Option<egui::ColorImage> {
        None
    }
    fn reference_tooltip(&self, _picture: &str) -> String {
        String::new()
    }
    /// Asks for a picture file and reads it (`QFileDialog` + `ReferenceImage::fromFile`).
    /// `Err` carries the warning the C++ shows.
    fn choose_reference(&mut self) -> Option<Result<String, String>> {
        None
    }
    /// `ReferenceCapture::capture`; polled until ready: picture, problem, how.
    fn capture_reference(&mut self, _device: &str, _channel: i32) -> Pending<(String, String, String)> {
        Pending::Ready((String::new(), "Not available".to_string(), String::new()))
    }

    // ---- NDI (caspar-ndi) ----
    /// `NdiSourceQuery::ask`, polled until ready: sources, problem.
    fn ndi_sources(&mut self, _address: &str, _port: i32) -> Pending<(Vec<String>, String)> {
        Pending::Ready((Vec::new(), String::new()))
    }

    // ---- watch folders (caspar-ops) ----
    fn watch_library_names(&self, _server: &str) -> Vec<String> {
        Vec::new()
    }
    fn watch_interval_seconds(&self) -> i32 {
        10
    }
    fn watch_poll(&mut self) {}
    /// `LibraryWidget::dropChannel()` / `dropVideolayer()`.
    fn drop_channel(&self) -> i32 {
        1
    }
    fn drop_videolayer(&self) -> i32 {
        10
    }

    // ---- templates ----
    fn read_template_scannable(&mut self, _path: &str, _force: bool) -> TemplateScanRead {
        TemplateScanRead::Missing
    }
    fn remember_template_functions(&mut self, _path: &str, _functions: &[String]) {}
    /// `TemplateScan::skippedNotice`.
    fn template_skipped_notice(&self, bytes: i64) -> String {
        format!("Template is {bytes} bytes; not scanned on selection")
    }
    /// `TemplateScan::readText`.
    fn read_template_text(&mut self, _path: &str) -> Option<String> {
        None
    }
    /// `Ograf::findManifest` + `Ograf::load` when OGraf is on; `None` when there is none.
    fn ograf_manifest(&mut self, _template_path: &str, _template: &str) -> Option<OgrafManifest> {
        None
    }

    // ---- sheets (caspar-sheets) ----
    fn sheet_connection(&mut self, _device: &str, _template: &str) -> SheetConnection {
        SheetConnection::default()
    }
    fn forget_sheet_connection(&mut self, _device: &str, _template: &str) {}
    /// Whether a sheet project serves this template, rediscovering when asked.
    fn sheet_project_for(&mut self, _template: &str, _rediscover: bool) -> bool {
        false
    }
    fn fetch_sheet_rows(&mut self, _template: &str, _tab: &str, _request: &str, _force: bool) {}
    /// The answer to `fetch_sheet_rows`, once.
    fn sheet_rows(&mut self, _request: &str) -> Option<Result<(Vec<SheetRow>, SheetRowsOrigin), String>> {
        None
    }

    // ---- misc ----
    fn now_millis(&self) -> i64 {
        0
    }
    fn clipboard_text(&self) -> String {
        String::new()
    }
    fn set_clipboard_text(&mut self, _text: &str) {}
}

/// `WatchFolderRules` from src/Common (item 1), the three rules the Group
/// section uses. Moves to caspar-common at merge.
pub mod watch_folder_rules {
    /// "incoming\\", "/Incoming/" and "INCOMING" are the same folder.
    pub fn normalise_folder(folder: &str) -> String {
        let folder = folder.trim().replace('\\', "/");
        let folder = folder.trim_start_matches('/').trim_end_matches('/');
        folder.to_uppercase()
    }

    /// Anywhere under the folder, subfolders included.
    pub fn in_folder(media_name: &str, folder: &str) -> bool {
        let f = normalise_folder(folder);
        if f.is_empty() {
            return false;
        }
        media_name.to_uppercase().starts_with(&(f + "/"))
    }

    /// Every folder the server's media names show, nested ones included:
    /// "A/B/CLIP" gives "A" and "A/B".
    pub fn folders_of(media_names: &[String]) -> Vec<String> {
        let mut folders = std::collections::HashSet::new();
        for name in media_names {
            let upper = name.to_uppercase();
            let parts: Vec<&str> = upper.split('/').filter(|p| !p.is_empty()).collect();
            let mut path = String::new();
            for part in parts.iter().take(parts.len().saturating_sub(1)) {
                path = if path.is_empty() { part.to_string() } else { format!("{path}/{part}") };
                folders.insert(path.clone());
            }
        }
        let mut sorted: Vec<String> = folders.into_iter().collect();
        sorted.sort_by(|a, b| qtcompat::compare_utf16(a, b));
        sorted
    }
}

/// `InspectorUndoRules` from src/Common (item 1). Moves to caspar-common at merge.
pub mod inspector_undo_rules {
    /// Which key presses in an Inspector field can be an edit, for Inspector undo.
    ///
    /// Capturing costs a serialisation of the whole rundown, so keys that cannot
    /// edit a field must not start one: the playout function keys, Escape (the
    /// panic key), Tab, and bare modifiers.
    pub fn key_can_edit(key: Key) -> bool {
        !matches!(
            key,
            Key::Function(_)
                | Key::Escape
                | Key::Tab
                | Key::Backtab
                | Key::Shift
                | Key::Control
                | Key::Alt
                | Key::Meta
                | Key::AltGr
                | Key::CapsLock
                | Key::NumLock
                | Key::Unknown
        )
    }

    /// The keys the rule distinguishes. Everything else is `Other`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Key {
        /// F1..F35.
        Function(u8),
        Escape,
        Tab,
        Backtab,
        Shift,
        Control,
        Alt,
        Meta,
        AltGr,
        CapsLock,
        NumLock,
        Unknown,
        Other,
    }

    impl Key {
        /// egui's key events, mapped. egui reports modifiers apart from keys, so a
        /// bare modifier never arrives as a key and needs no mapping.
        pub fn from_egui(key: egui::Key, shift: bool) -> Key {
            use egui::Key as K;
            match key {
                K::F1 => Key::Function(1),
                K::F2 => Key::Function(2),
                K::F3 => Key::Function(3),
                K::F4 => Key::Function(4),
                K::F5 => Key::Function(5),
                K::F6 => Key::Function(6),
                K::F7 => Key::Function(7),
                K::F8 => Key::Function(8),
                K::F9 => Key::Function(9),
                K::F10 => Key::Function(10),
                K::F11 => Key::Function(11),
                K::F12 => Key::Function(12),
                K::F13 => Key::Function(13),
                K::F14 => Key::Function(14),
                K::F15 => Key::Function(15),
                K::F16 => Key::Function(16),
                K::F17 => Key::Function(17),
                K::F18 => Key::Function(18),
                K::F19 => Key::Function(19),
                K::F20 => Key::Function(20),
                K::F21 => Key::Function(21),
                K::F22 => Key::Function(22),
                K::F23 => Key::Function(23),
                K::F24 => Key::Function(24),
                K::F25 => Key::Function(25),
                K::F26 => Key::Function(26),
                K::F27 => Key::Function(27),
                K::F28 => Key::Function(28),
                K::F29 => Key::Function(29),
                K::F30 => Key::Function(30),
                K::F31 => Key::Function(31),
                K::F32 => Key::Function(32),
                K::F33 => Key::Function(33),
                K::F34 => Key::Function(34),
                K::F35 => Key::Function(35),
                K::Escape => Key::Escape,
                K::Tab if shift => Key::Backtab,
                K::Tab => Key::Tab,
                _ => Key::Other,
            }
        }
    }
}
