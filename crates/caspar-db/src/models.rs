//! The value types of `src/Core/Models`, one struct per C++ class.
//!
//! The C++ classes are immutable bags of getters (two have a few setters); here
//! they are plain structs with public fields. Constructors keep the C++
//! argument order and its defaults, so a call site ported from the original
//! reads the same. `OscFileModel`, `KeyValueModel`, `GpiModel` and
//! `RundownModel` never touch the database but live in `Core/Models` too, so
//! they live here.

use crate::playout::PlayoutType;

/// `BlendModeModel`, a row of the `BlendMode` lookup table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BlendModeModel {
    /// Row id.
    pub id: i32,
    /// Value.
    pub value: String,
}

/// `ChromaModel`, a row of the `Chroma` lookup table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChromaModel {
    /// Row id.
    pub id: i32,
    /// Value.
    pub value: String,
}

/// `DirectionModel`, a row of the `Direction` lookup table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DirectionModel {
    /// Row id.
    pub id: i32,
    /// Value.
    pub value: String,
}

/// `TransitionModel`, a row of the `Transition` lookup table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TransitionModel {
    /// Row id.
    pub id: i32,
    /// Value.
    pub value: String,
}

/// `TweenModel`, a row of the `Tween` lookup table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TweenModel {
    /// Row id.
    pub id: i32,
    /// Value.
    pub value: String,
}

macro_rules! id_value_new {
    ($($model:ident),*) => {$(
        impl $model {
            /// Creates a new value from the given parts.
            pub fn new(id: i32, value: impl Into<String>) -> Self {
                Self { id, value: value.into() }
            }
        }
    )*};
}
id_value_new!(
    BlendModeModel,
    ChromaModel,
    DirectionModel,
    TransitionModel,
    TweenModel
);

/// `TypeModel`, a row of the `Type` table (`AUDIO`, `MOVIE`, `STILL`, ...).
///
/// The C++ field is called `name` although the column is `Value`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TypeModel {
    /// Row id.
    pub id: i32,
    /// Name.
    pub name: String,
}

impl TypeModel {
    /// Creates a `TypeModel` from the given parts.
    pub fn new(id: i32, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
        }
    }
}

/// `ConfigurationModel`, one setting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConfigurationModel {
    /// Row id.
    pub id: i32,
    /// Name.
    pub name: String,
    /// Value.
    pub value: String,
}

impl ConfigurationModel {
    /// Creates a `ConfigurationModel` from the given parts.
    pub fn new(id: i32, name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            value: value.into(),
        }
    }
}

/// `DeviceModel`, a CasparCG server the client talks to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceModel {
    /// Row id.
    pub id: i32,
    /// Name the operator gave it.
    pub name: String,
    /// Host name or IP address of the server.
    pub address: String,
    /// AMCP port.
    pub port: i32,
    /// User name for the server, if it needs one.
    pub username: String,
    /// Password for the server, if it needs one.
    pub password: String,
    /// Description the operator gave it.
    pub description: String,
    /// Server version it last reported.
    pub version: String,
    /// `"Yes"` for a shadow server, one that gets a copy of the commands sent to
    /// the others; `"No"` otherwise.
    pub shadow: String,
    /// Number of channels it last reported.
    pub channels: i32,
    /// Video format of each channel, comma separated.
    pub channel_formats: String,
    /// Channel used for preview, 0 for none.
    pub preview_channel: i32,
    /// Channel locked against playout, 0 for none.
    pub locked_channel: i32,
    /// Template folder, as the client sees it.
    pub template_path: String,
    /// Media folder, as the client sees it.
    pub media_path: String,
    /// Folder the server is installed in, as the client sees it.
    pub server_path: String,
}

impl DeviceModel {
    /// The C++ constructor without its three defaulted paths, which are empty.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: i32,
        name: impl Into<String>,
        address: impl Into<String>,
        port: i32,
        username: impl Into<String>,
        password: impl Into<String>,
        description: impl Into<String>,
        version: impl Into<String>,
        shadow: impl Into<String>,
        channels: i32,
        channel_formats: impl Into<String>,
        preview_channel: i32,
        locked_channel: i32,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            address: address.into(),
            port,
            username: username.into(),
            password: password.into(),
            description: description.into(),
            version: version.into(),
            shadow: shadow.into(),
            channels,
            channel_formats: channel_formats.into(),
            preview_channel,
            locked_channel,
            template_path: String::new(),
            media_path: String::new(),
            server_path: String::new(),
        }
    }

    /// Sets the three paths the C++ constructor takes as trailing defaults.
    pub fn with_paths(
        mut self,
        template_path: impl Into<String>,
        media_path: impl Into<String>,
        server_path: impl Into<String>,
    ) -> Self {
        self.template_path = template_path.into();
        self.media_path = media_path.into();
        self.server_path = server_path.into();
        self
    }
}

/// `FormatModel`, a video format a channel can run at.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FormatModel {
    /// Row id.
    pub id: i32,
    /// Name.
    pub name: String,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
    /// Kept as the text the table holds ("59.94", "25"), as the C++ does.
    pub frames_per_second: String,
}

impl FormatModel {
    /// Creates a `FormatModel` from the given parts.
    pub fn new(
        id: i32,
        name: impl Into<String>,
        width: i32,
        height: i32,
        fps: impl Into<String>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            width,
            height,
            frames_per_second: fps.into(),
        }
    }
}

/// `GpiModel`: a trigger and an action, both as text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GpiModel {
    /// Row id.
    pub id: i32,
    /// The trigger, as text.
    pub trigger: String,
    /// The action it runs, as text.
    pub action: String,
}

impl GpiModel {
    /// Creates a `GpiModel` from the given parts.
    pub fn new(id: i32, trigger: impl Into<String>, action: impl Into<String>) -> Self {
        Self {
            id,
            trigger: trigger.into(),
            action: action.into(),
        }
    }
}

/// `GpiPortModel`. `port` counts from 0; the table's `Id` counts from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpiPortModel {
    /// Port.
    pub port: i32,
    /// Whether the trigger fires on the rising edge (otherwise the falling edge).
    pub rising_edge: bool,
    /// Action.
    pub action: PlayoutType,
}

impl GpiPortModel {
    /// Creates a `GpiPortModel` from the given parts.
    pub fn new(port: i32, rising_edge: bool, action: PlayoutType) -> Self {
        Self {
            port,
            rising_edge,
            action,
        }
    }
}

/// `GpoPortModel`. `port` counts from 0; the table's `Id` counts from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GpoPortModel {
    /// Port.
    pub port: i32,
    /// Whether the trigger fires on the rising edge (otherwise the falling edge).
    pub rising_edge: bool,
    /// Pulse length, in milliseconds.
    pub pulse_length_millis: i32,
}

impl GpoPortModel {
    /// Creates a `GpoPortModel` from the given parts.
    pub fn new(port: i32, rising_edge: bool, pulse_length_millis: i32) -> Self {
        Self {
            port,
            rising_edge,
            pulse_length_millis,
        }
    }
}

/// `KeyValueModel`, a template field: key, value, and how the value cycles.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyValueModel {
    /// Key.
    pub key: String,
    /// Value.
    pub value: String,
    /// How the value cycles (0: it does not).
    pub mode: i32,
    /// The values it cycles through.
    pub cycle_values: String,
}

impl KeyValueModel {
    /// `KeyValueModel(key, value)`: mode 0 and no cycle values.
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self::with_mode(key, value, 0, "")
    }

    /// `KeyValueModel(key, value, mode, cycleValues)`.
    pub fn with_mode(
        key: impl Into<String>,
        value: impl Into<String>,
        mode: i32,
        cycle_values: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            mode,
            cycle_values: cycle_values.into(),
        }
    }
}

/// `LayoutPresetModel`, a saved panel arrangement.
///
/// Scope tells the normal layout (`panel`) apart from the one Simple Mode uses
/// (`simple`); `data` is the JSON of the configuration keys that scope owns.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LayoutPresetModel {
    /// Row id.
    pub id: i32,
    /// Name.
    pub name: String,
    /// `panel` or `simple`.
    pub scope: String,
    /// JSON of the configuration keys the scope owns.
    pub data: String,
}

impl LayoutPresetModel {
    /// Creates a `LayoutPresetModel` from the given parts.
    pub fn new(
        id: i32,
        name: impl Into<String>,
        scope: impl Into<String>,
        data: impl Into<String>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            scope: scope.into(),
            data: data.into(),
        }
    }
}

/// `LibraryModel`, a clip, still, audio file, template or dataset on a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryModel {
    /// Row id.
    pub id: i32,
    /// Label shown in the rundown.
    pub label: String,
    /// Name on the server.
    pub name: String,
    /// Server (device) name.
    pub device_name: String,
    /// `MOVIE`, `STILL`, `AUDIO`, `TEMPLATE` or `DATA`.
    pub r#type: String,
    /// Row id of its thumbnail, 0 for none.
    pub thumbnail_id: i32,
    /// Timecode.
    pub timecode: String,
    /// The C++ held a null `QString` timecode (a clip whose listing has no
    /// length), which goes to the table as NULL rather than `''`. Read back,
    /// it is `true` for a NULL column. Both read as an empty timecode.
    pub timecode_null: bool,
    /// Bytes, from the server's listing; -1 when unknown, which is not zero.
    pub size: i64,
    /// The server's timestamp. `None` is the C++ null `QString`, written to the
    /// table as NULL; `Some("")` is written as an empty string.
    pub timestamp: Option<String>,
}

impl Default for LibraryModel {
    /// `LibraryModel()`. Its size is 0, not -1: the C++ default constructor
    /// leaves the member initialiser in place, unlike the other constructor.
    fn default() -> Self {
        Self {
            id: 0,
            label: String::new(),
            name: String::new(),
            device_name: String::new(),
            r#type: String::new(),
            thumbnail_id: 0,
            timecode: String::new(),
            // A default-constructed QString is null.
            timecode_null: true,
            size: 0,
            timestamp: None,
        }
    }
}

impl LibraryModel {
    /// The C++ constructor with its defaults: size -1 (unknown), no timestamp.
    pub fn new(
        id: i32,
        label: impl Into<String>,
        name: impl Into<String>,
        device_name: impl Into<String>,
        r#type: impl Into<String>,
        thumbnail_id: i32,
        timecode: impl Into<String>,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            name: name.into(),
            device_name: device_name.into(),
            r#type: r#type.into(),
            thumbnail_id,
            timecode: timecode.into(),
            timecode_null: false,
            size: -1,
            timestamp: None,
        }
    }

    /// The timecode the C++ held: a null `QString` when `timecode` is
    /// `None`, stored as NULL.
    pub fn with_timecode(mut self, timecode: Option<String>) -> Self {
        self.timecode_null = timecode.is_none();
        self.timecode = timecode.unwrap_or_default();
        self
    }

    /// Sets the size and timestamp the C++ constructor takes as trailing defaults.
    pub fn with_details(mut self, size: i64, timestamp: Option<String>) -> Self {
        self.size = size;
        self.timestamp = timestamp;
        self
    }
}

/// `OscFileModel`: what OSC says about the file a layer is playing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OscFileModel {
    /// Clip position from the server\'s OSC `file/clip`, in seconds.
    pub clip: f64,
    /// Clip length from the server\'s OSC `file/clip`, in seconds.
    pub total_clip: f64,
    /// Elapsed time from the server\'s OSC `file/time`, in seconds.
    pub time: f64,
    /// Total time from the server\'s OSC `file/time`, in seconds.
    pub total_time: f64,
    /// Frames per second.
    pub frames_per_second: f64,
    /// Name.
    pub name: String,
}

impl OscFileModel {
    /// Creates an `OscFileModel` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }
}

/// `OscOutputModel`, a destination the client sends OSC to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OscOutputModel {
    /// Row id.
    pub id: i32,
    /// Name.
    pub name: String,
    /// Address.
    pub address: String,
    /// Port.
    pub port: i32,
    /// Description.
    pub description: String,
}

impl OscOutputModel {
    /// Creates an `OscOutputModel` from the given parts.
    pub fn new(
        id: i32,
        name: impl Into<String>,
        address: impl Into<String>,
        port: i32,
        description: impl Into<String>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            address: address.into(),
            port,
            description: description.into(),
        }
    }
}

/// `PresetModel`, a saved set of rundown items.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PresetModel {
    /// Row id.
    pub id: i32,
    /// Name.
    pub name: String,
    /// Value.
    pub value: String,
}

impl PresetModel {
    /// Creates a `PresetModel` from the given parts.
    pub fn new(id: i32, name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            value: value.into(),
        }
    }
}

/// `RundownModel`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RundownModel {
    /// Row id.
    pub id: i32,
    /// Page it was stored under.
    pub page: String,
    /// Name.
    pub name: String,
    /// Server (device) name.
    pub device_name: String,
    /// Item type.
    pub r#type: String,
}

impl RundownModel {
    /// Creates a `RundownModel` from the given parts.
    pub fn new(
        id: i32,
        page: impl Into<String>,
        name: impl Into<String>,
        device_name: impl Into<String>,
        r#type: impl Into<String>,
    ) -> Self {
        Self {
            id,
            page: page.into(),
            name: name.into(),
            device_name: device_name.into(),
            r#type: r#type.into(),
        }
    }
}

/// `ThumbnailModel`: a base64 PNG and where it came from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThumbnailModel {
    /// Row id.
    pub id: i32,
    /// The thumbnail, a base64 PNG.
    pub data: String,
    /// The server's timestamp of the file.
    pub timestamp: String,
    /// Size of the file, as the server reported it.
    pub size: String,
    /// Name of the file on the server.
    pub name: String,
    /// Address of the server.
    pub address: String,
}

impl ThumbnailModel {
    /// Creates a `ThumbnailModel` from the given parts.
    pub fn new(
        id: i32,
        data: impl Into<String>,
        timestamp: impl Into<String>,
        size: impl Into<String>,
        name: impl Into<String>,
        address: impl Into<String>,
    ) -> Self {
        Self {
            id,
            data: data.into(),
            timestamp: timestamp.into(),
            size: size.into(),
            name: name.into(),
            address: address.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    //! src/Tests/KeyValueModelTest.cpp and src/Tests/DeviceModelTest.cpp.
    use super::*;

    // KeyValueModelTest::constructionDefaults
    #[test]
    fn key_value_construction_defaults() {
        let model = KeyValueModel::new("key1", "value1");
        assert_eq!(model.key, "key1");
        assert_eq!(model.value, "value1");
        assert_eq!(model.mode, 0);
        assert_eq!(model.cycle_values, "");
    }

    // KeyValueModelTest::constructionAllParams
    #[test]
    fn key_value_construction_all_params() {
        let model = KeyValueModel::with_mode("key2", "value2", 2, "a,b,c");
        assert_eq!(model.key, "key2");
        assert_eq!(model.value, "value2");
        assert_eq!(model.mode, 2);
        assert_eq!(model.cycle_values, "a,b,c");
    }

    // KeyValueModelTest::setters
    #[test]
    fn key_value_setters() {
        let mut model = KeyValueModel::new("k", "v");
        model.key = "newKey".into();
        model.value = "newValue".into();
        model.mode = 3;
        model.cycle_values = "x,y".into();

        assert_eq!(model.key, "newKey");
        assert_eq!(model.value, "newValue");
        assert_eq!(model.mode, 3);
        assert_eq!(model.cycle_values, "x,y");
    }

    // DeviceModelTest::constructionWithDefaults
    #[test]
    fn device_construction_with_defaults() {
        let model = DeviceModel::new(
            1,
            "Server1",
            "192.168.1.1",
            5250,
            "user",
            "pass",
            "desc",
            "2.3",
            "shadow",
            4,
            "PAL,PAL",
            0,
            0,
        );
        assert_eq!(model.id, 1);
        assert_eq!(model.name, "Server1");
        assert_eq!(model.address, "192.168.1.1");
        assert_eq!(model.port, 5250);
        assert_eq!(model.channels, 4);
        assert_eq!(model.template_path, "");
        assert_eq!(model.media_path, "");
    }

    // DeviceModelTest::constructionWithNewFields
    #[test]
    fn device_construction_with_new_fields() {
        let model = DeviceModel::new(
            2, "Server2", "10.0.0.1", 5250, "", "", "", "", "", 2, "HD", 1, 0,
        )
        .with_paths("/templates", "/media", "");
        assert_eq!(model.template_path, "/templates");
        assert_eq!(model.media_path, "/media");
    }

    // DeviceModelTest::allGetters
    #[test]
    fn device_all_getters() {
        let model = DeviceModel::new(
            3, "name", "addr", 1234, "usr", "pwd", "desc", "ver", "shd", 8, "fmts", 2, 1,
        )
        .with_paths("tpl", "med", "");
        assert_eq!(model.username, "usr");
        assert_eq!(model.password, "pwd");
        assert_eq!(model.description, "desc");
        assert_eq!(model.version, "ver");
        assert_eq!(model.shadow, "shd");
        assert_eq!(model.channel_formats, "fmts");
        assert_eq!(model.preview_channel, 2);
        assert_eq!(model.locked_channel, 1);
    }

    #[test]
    fn library_defaults_keep_unknown_size_apart_from_zero() {
        assert_eq!(LibraryModel::new(0, "a", "a", "", "MOVIE", 0, "").size, -1);
        assert_eq!(LibraryModel::default().size, 0);
    }
}
