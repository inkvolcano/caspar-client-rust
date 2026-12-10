//! What the panel needs from the rest of the client.
//!
//! The Inspector edits rundown items (caspar-commands' `Command`), reads the
//! database (caspar-db's models) and asks a handful of subsystems for answers
//! (media scanner, reference pictures, sheets, NDI, watch folders). The data
//! types are the real crates' own; [`InspectorHost`] is the interface the
//! panel asks through. The shell implements it over the running client
//! (`caspar-ui/src/host/inspector.rs`); `mock::MockHost` (tests and the `mock` feature) implements
//! it over in-memory data for the example and the tests.
//!
//! Properties are named as the C++ getters without `get`, so
//! `getTransitionDuration()` is `"transitionDuration"`.

use std::fmt;

use caspar_commands::Command;

/// A rundown item, as the host knows it: the `AbstractCommand*` the C++ holds.
/// An id whose item has gone away answers `None` from [`InspectorHost::kind`],
/// which is what the C++ `QPointer<...>` checks were for.
pub type ItemId = u64;

/// Which command type an item is (the C++ `dynamic_cast` targets): one per
/// [`Command`] variant. The panel keys its sections on it.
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

impl ItemKind {
    /// The kind of a command: the class the C++ `dynamic_cast`s find.
    pub fn of(command: &Command) -> ItemKind {
        match command {
            Command::Anchor(_) => ItemKind::Anchor,
            Command::Audio(_) => ItemKind::Audio,
            Command::BlendMode(_) => ItemKind::BlendMode,
            Command::Brightness(_) => ItemKind::Brightness,
            Command::Chroma(_) => ItemKind::Chroma,
            Command::ClearOutput(_) => ItemKind::ClearOutput,
            Command::Clip(_) => ItemKind::Clip,
            Command::Commit(_) => ItemKind::Commit,
            Command::Contrast(_) => ItemKind::Contrast,
            Command::Crop(_) => ItemKind::Crop,
            Command::Custom(_) => ItemKind::Custom,
            Command::DeckLinkInput(_) => ItemKind::DeckLinkInput,
            Command::FadeToBlack(_) => ItemKind::FadeToBlack,
            Command::FileRecorder(_) => ItemKind::FileRecorder,
            Command::Fill(_) => ItemKind::Fill,
            Command::Gateway(_) => ItemKind::Gateway,
            Command::GpiOutput(_) => ItemKind::GpiOutput,
            Command::Grid(_) => ItemKind::Grid,
            Command::Group(_) => ItemKind::Group,
            Command::Html(_) => ItemKind::Html,
            Command::HttpGet(_) => ItemKind::HttpGet,
            Command::HttpPost(_) => ItemKind::HttpPost,
            Command::ImageScroller(_) => ItemKind::ImageScroller,
            Command::Keyer(_) => ItemKind::Keyer,
            Command::Levels(_) => ItemKind::Levels,
            Command::Movie(_) => ItemKind::Movie,
            Command::NdiInput(_) => ItemKind::NdiInput,
            Command::Opacity(_) => ItemKind::Opacity,
            Command::OscOutput(_) => ItemKind::OscOutput,
            Command::Perspective(_) => ItemKind::Perspective,
            Command::Playout(_) => ItemKind::Playout,
            Command::Print(_) => ItemKind::Print,
            Command::Reset(_) => ItemKind::Reset,
            Command::Rotation(_) => ItemKind::Rotation,
            Command::RouteChannel(_) => ItemKind::RouteChannel,
            Command::RouteVideolayer(_) => ItemKind::RouteVideolayer,
            Command::Saturation(_) => ItemKind::Saturation,
            Command::Separator(_) => ItemKind::Separator,
            Command::Shell(_) => ItemKind::Shell,
            Command::SolidColor(_) => ItemKind::SolidColor,
            Command::Still(_) => ItemKind::Still,
            Command::StopAutoLoops(_) => ItemKind::StopAutoLoops,
            Command::Template(_) => ItemKind::Template,
            Command::Volume(_) => ItemKind::Volume,
        }
    }

    /// The kind of a rundown row by its type name (`MOVIE`, `GROUP`, ...);
    /// `None` for a type no command answers.
    pub fn from_type(type_name: &str) -> Option<ItemKind> {
        Command::for_item_type(type_name).map(|c| ItemKind::of(&c))
    }
}

/// The library entry behind the selected item (`LibraryModel`). Its
/// `r#type` is `Rundown::MOVIE`, `Rundown::TEMPLATE`, ... as the C++ spells them.
pub use caspar_db::models::LibraryModel as LibraryItem;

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

/// `KeyValueModel`: key, value, edit mode (0 text, 1 integer, 2 decimal,
/// 3 boolean, 4 colour, 5 cycle) and cycle values.
pub use caspar_db::models::KeyValueModel as KeyValue;

/// The embedded transform of a content item (`TransformData`), with its parts.
pub use caspar_commands::transform::{
    Anchor as TransformAnchor, Clip as TransformClip, Crop as TransformCrop,
    Entrance as TransformEntrance, Fill as TransformFill,
};
pub use caspar_commands::TransformData;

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

/// A server as the database has it (`DeviceModel`).
pub use caspar_db::models::DeviceModel as DeviceInfo;

/// A video format (`FormatModel`).
pub use caspar_db::models::FormatModel as FormatInfo;

/// `FormatModel::getFramesPerSecond().toDouble()`: 0 when it is not a number.
pub fn format_fps(format: &FormatInfo) -> f64 {
    qtcompat::to_double(&format.frames_per_second).unwrap_or(0.0)
}

/// Things the Inspector tells the rest of the client (`EventManager::fire...`).
/// The panel delivers its own events to its own sections before handing them
/// to the host, so the host must not feed these back in.
#[derive(Clone, Debug, PartialEq)]
pub enum InspectorEvent {
    /// `firePreviewEvent`: a mixer value changed. The host hands it to the
    /// active rundown's `caspar_rundown::Rundown::preview_event`, whose
    /// selected mixer rows then play (`Effect::ExecutePlay`).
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

/// The playout command a section asks for (`Playout::PlayoutType`); the
/// Inspector asks for `Invoke` and `Update`.
pub use caspar_common::playout::PlayoutType;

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
    fn media_info(
        &mut self,
        _device: &str,
        _name: &str,
        _still: bool,
    ) -> Pending<Option<MediaInfo>> {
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
    /// `QFileDialog::getOpenFileName` with this caption, start folder and Qt
    /// filter (`"Pictures (*.png *.jpg)"`): `None` when cancelled.
    fn choose_file(&mut self, _title: &str, _start: &str, _filter: &str) -> Option<String> {
        None
    }
    /// `ReferenceCapture::capture`; polled until ready: picture, problem, how.
    fn capture_reference(
        &mut self,
        _device: &str,
        _channel: i32,
    ) -> Pending<(String, String, String)> {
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
    fn sheet_rows(
        &mut self,
        _request: &str,
    ) -> Option<Result<(Vec<SheetRow>, SheetRowsOrigin), String>> {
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

/// `WatchFolderRules`, from caspar-common.
pub use caspar_common::watch_folder_rules;

/// `InspectorUndoRules`, from caspar-common.
pub mod inspector_undo_rules {
    // caspar-common's rules, fed with Qt key codes mapped from egui.
    pub use caspar_common::inspector_undo_rules::key;

    /// A key press as a Qt key code (`Qt::Key`).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Key(pub i32);

    impl Key {
        /// A key the rules do not single out (a letter, say): it can edit.
        pub const OTHER: Key = Key(key::A);

        pub fn function(n: i32) -> Key {
            Key(key::F1 + n - 1)
        }

        /// egui's key events, mapped. egui reports modifiers apart from keys, so a
        /// bare modifier never arrives as a key and needs no mapping.
        pub fn from_egui(k: egui::Key, shift: bool) -> Key {
            use egui::Key as K;
            let function = [
                K::F1,
                K::F2,
                K::F3,
                K::F4,
                K::F5,
                K::F6,
                K::F7,
                K::F8,
                K::F9,
                K::F10,
                K::F11,
                K::F12,
                K::F13,
                K::F14,
                K::F15,
                K::F16,
                K::F17,
                K::F18,
                K::F19,
                K::F20,
                K::F21,
                K::F22,
                K::F23,
                K::F24,
                K::F25,
                K::F26,
                K::F27,
                K::F28,
                K::F29,
                K::F30,
                K::F31,
                K::F32,
                K::F33,
                K::F34,
                K::F35,
            ];
            if let Some(n) = function.iter().position(|f| *f == k) {
                return Key::function(n as i32 + 1);
            }
            match k {
                K::Escape => Key(key::ESCAPE),
                K::Tab if shift => Key(key::BACKTAB),
                K::Tab => Key(key::TAB),
                K::Backspace => Key(key::BACKSPACE),
                K::Delete => Key(key::DELETE),
                K::Enter => Key(key::RETURN),
                K::ArrowUp => Key(key::UP),
                K::ArrowDown => Key(key::DOWN),
                K::Space => Key(key::SPACE),
                _ => Key::OTHER,
            }
        }
    }

    pub fn key_can_edit(k: Key) -> bool {
        caspar_common::inspector_undo_rules::key_can_edit(k.0)
    }
}
