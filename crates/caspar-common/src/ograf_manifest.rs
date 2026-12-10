//! `Common/OgrafManifest.h` (namespace `Ograf`): reading an EBU OGraf
//! graphic's manifest.
//!
//! OGraf is an open specification for HTML broadcast graphics, published by
//! the EBU. A graphic is a folder holding a `<something>.ograf.json` manifest,
//! a Javascript module whose default export is a class extending HTMLElement,
//! and whatever resources it needs.
//!
//! This is the part that is pure data: turning the manifest into something the
//! client can act on, and working out the data a graphic should be given when
//! nobody has typed anything - the JSON Schema `default` of each property,
//! the standard version of the `window.debugData` convention this fork reads
//! for CasparCG templates.
//!
//! Spec: <https://ograf.ebu.io/> (v1 specification, Manifest Model)

use std::path::{Path, PathBuf};

use crate::ograf_library::strip_suffix_ci;
use crate::qt_json::{self, Json, JsonObject, JsonValue};
use qtcompat::string::trimmed;

/// The one switch. Off by default, and every entry point asks first.
pub fn is_enabled_in(setting_value: &str) -> bool {
    trimmed(setting_value) == "true"
}

/// A manifest file is identified by its name, not by its content: the spec
/// says the name MUST end with `.ograf.json`, and a folder may hold several,
/// each a separate graphic sharing the folder's resources.
pub fn is_manifest_file_name(file_name: &str) -> bool {
    strip_suffix_ci(file_name, ".ograf.json").is_some_and(|stem| !stem.is_empty())
}

/// An action the graphic offers besides play, update and stop.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomAction {
    /// Id.
    pub id: String,
    /// Name.
    pub name: String,
}

/// An OGraf graphic's manifest (`*.ograf.json`), as far as the client uses it.
#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    /// Whether the manifest parsed.
    pub valid: bool,
    /// Error.
    pub error: String,

    /// Id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Description.
    pub description: String,
    /// Version.
    pub version: String,
    /// The graphic's main file, relative to the manifest.
    pub main: String,

    /// A graphic triggered by one play and one stop is a stepCount of 1, and
    /// -1 means dynamic or unknown.
    pub step_count: i32,

    /// Whether the graphic plays in real time.
    pub supports_real_time: bool,
    /// Whether the graphic can be rendered frame by frame.
    pub supports_non_real_time: bool,

    /// JSON schema of the graphic's data.
    pub schema: JsonObject,
    /// Actions besides play, update and stop.
    pub custom_actions: Vec<CustomAction>,
    /// Thumbnail files, relative to the manifest.
    pub thumbnails: Vec<String>,
}

impl Default for Manifest {
    fn default() -> Self {
        Manifest {
            valid: false,
            error: String::new(),
            id: String::new(),
            name: String::new(),
            description: String::new(),
            version: String::new(),
            main: String::new(),
            step_count: 1,
            supports_real_time: false,
            supports_non_real_time: false,
            schema: JsonObject::new(),
            custom_actions: Vec::new(),
            thumbnails: Vec::new(),
        }
    }
}

/// The data object to hand a graphic when nobody has typed anything: each
/// property's `default`. A property with no default is left out rather than
/// guessed at, and a nested object only appears when something inside it had
/// one.
pub fn default_data_for(schema: &JsonObject) -> JsonObject {
    let mut data = JsonObject::new();
    let Some(properties) = schema.get("properties").object() else {
        return data;
    };
    for (key, value) in properties.iter() {
        let Some(property) = value.object() else {
            continue;
        };
        if let Some(default) = property.get("default") {
            data.insert(key, default.clone());
            continue;
        }
        if property.get("type").str() == "object" {
            let nested = default_data_for(property);
            if !nested.is_empty() {
                data.insert(key, Json::Object(nested));
            }
        }
    }
    data
}

/// The edit modes the Inspector's key/value table understands. They are ints
/// on the tree item, so the numbers matter: this is the same mapping
/// `window.debugDataModes` produces.
pub mod mode {
    /// Text.
    pub const TEXT: i32 = 0;
    /// Integer.
    pub const INTEGER: i32 = 1;
    /// Decimal.
    pub const DECIMAL: i32 = 2;
    /// Boolean.
    pub const BOOLEAN: i32 = 3;
    /// Color.
    pub const COLOR: i32 = 4;
    /// Cycle.
    pub const CYCLE: i32 = 5;
}

/// One data field of the schema, as a row of the data table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Field {
    /// Dotted path, so a nested object flattens onto one row.
    pub key: String,
    /// The schema's `title`, or the key when it has none.
    pub label: String,
    /// The default rendered for the table.
    pub value: String,
    /// Whether the schema gives a default.
    pub has_default: bool,
    /// Mode.
    pub mode: i32,
    /// `left|center|right` for a select.
    pub cycle_values: String,
}

/// C++ `static_cast<qlonglong>(double)` as x86-64 does it: out of range is
/// the "integer indefinite" value.
fn to_long_long(d: f64) -> i64 {
    if d.is_finite() && (-9.223372036854776e18..9.223372036854776e18).contains(&d) {
        d as i64
    } else {
        i64::MIN
    }
}

/// A default value as the key/value table wants it: a string. A boolean
/// arrives as "true", a whole number without a decimal point.
pub fn render_default(value: &Json) -> String {
    match value {
        Json::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Json::String(s) => s.clone(),
        Json::Integer(_) | Json::Double(_) => {
            let number = value.double();
            let whole = to_long_long(number);
            if number == whole as f64 {
                whole.to_string()
            } else {
                crate::qt_extra::fmt_g(number)
            }
        }
        Json::Array(_) | Json::Object(_) => trimmed(&qt_json::to_compact(value)).to_string(),
        Json::Null => String::new(),
    }
}

/// Which editor a property wants, from JSON Schema plus GDD's `gddType`
/// extension.
pub fn mode_for(property: &JsonObject) -> i32 {
    let gdd_type = property.get("gddType").str();
    let kind = property.get("type").str();

    if gdd_type.starts_with("color-") {
        return mode::COLOR;
    }
    // An enum is a choice whether or not GDD named it one.
    if property.get("enum").array().is_some() || gdd_type == "select" {
        return mode::CYCLE;
    }
    if kind == "boolean" {
        return mode::BOOLEAN;
    }
    if kind == "integer" || gdd_type == "integer" || gdd_type == "duration-ms" {
        return mode::INTEGER;
    }
    if kind == "number" || gdd_type == "number" || gdd_type == "percentage" {
        return mode::DECIMAL;
    }
    mode::TEXT
}

/// The choices for a select, in the order the schema lists them. A choice
/// containing a pipe would silently become two, so it is dropped.
pub fn cycle_values_for(property: &JsonObject) -> String {
    let Some(values) = property.get("enum").array() else {
        return String::new();
    };
    values
        .iter()
        .map(render_default)
        .filter(|v| !v.is_empty() && !v.contains('|'))
        .collect::<Vec<_>>()
        .join("|")
}

/// Every editable field in a manifest's schema, flattened: a nested property
/// becomes `parent.child`.
pub fn fields_for(schema: &JsonObject, prefix: &str) -> Vec<Field> {
    let mut fields = Vec::new();
    let Some(properties) = schema.get("properties").object() else {
        return fields;
    };
    for (name, value) in properties.iter() {
        let Some(property) = value.object() else {
            continue;
        };
        let key = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}.{name}")
        };

        // An object with properties is a group of fields, not a field.
        if property.get("type").str() == "object" && property.get("properties").object().is_some() {
            fields.extend(fields_for(property, &key));
            continue;
        }

        let mut label = property.get("title").str().to_string();
        if label.is_empty() {
            label = name.to_string();
        }
        let default = property.get("default");
        fields.push(Field {
            key,
            label,
            value: default.map(render_default).unwrap_or_default(),
            has_default: default.is_some(),
            mode: mode_for(property),
            cycle_values: cycle_values_for(property),
        });
    }
    fields
}

fn refused(error: &str) -> Manifest {
    Manifest {
        error: error.to_string(),
        ..Manifest::default()
    }
}

/// Parses a manifest; an unreadable one comes back with `valid` false and `error` set.
pub fn parse(json: &[u8]) -> Manifest {
    let root = match qt_json::parse(json) {
        Err(e) => {
            return refused(&format!(
                "The manifest is not valid JSON: {}",
                e.error_string()
            ))
        }
        Ok(Json::Object(root)) => root,
        Ok(_) => return refused("The manifest is not a JSON object."),
    };

    let mut manifest = Manifest {
        id: root.get("id").str().to_string(),
        name: root.get("name").str().to_string(),
        description: root.get("description").str().to_string(),
        version: root.get("version").str().to_string(),
        main: root.get("main").str().to_string(),
        ..Manifest::default()
    };

    if manifest.id.is_empty() {
        manifest.error = "The manifest has no \"id\".".into();
        return manifest;
    }
    if manifest.main.is_empty() {
        manifest.error = "The manifest has no \"main\", so there is no code to load.".into();
        return manifest;
    }
    // Neither id nor main may climb out of the graphic's own folder.
    if manifest.id.contains('/') {
        manifest.error = "The manifest \"id\" may not contain a forward slash.".into();
        return manifest;
    }
    let main = &manifest.main;
    if main.contains("..") || main.starts_with('/') || main.starts_with('\\') || main.contains(':')
    {
        manifest.error = "The manifest \"main\" must stay inside the graphic's own folder.".into();
        return manifest;
    }

    if manifest.name.is_empty() {
        manifest.name = manifest.id.clone();
    }

    if let Some(step_count) = root.get("stepCount") {
        if step_count.numeric() {
            manifest.step_count = step_count.int_or(1);
        }
    }

    manifest.supports_real_time = root.get("supportsRealTime").bool_or(false);
    manifest.supports_non_real_time = root.get("supportsNonRealTime").bool_or(false);

    if let Some(schema) = root.get("schema").object() {
        manifest.schema = schema.clone();
    }

    for value in root.get("customActions").array().unwrap_or(&[]) {
        let Some(action) = value.object() else {
            continue;
        };
        let id = action.get("id").str();
        if id.is_empty() {
            continue;
        }
        let name = action.get("name").str();
        manifest.custom_actions.push(CustomAction {
            id: id.to_string(),
            name: if name.is_empty() { id } else { name }.to_string(),
        });
    }

    for value in root.get("thumbnails").array().unwrap_or(&[]) {
        let Some(thumbnail) = value.object() else {
            continue;
        };
        let file = thumbnail.get("file").str();
        // Same rule as main: a thumbnail must not be able to leave the folder.
        if file.is_empty() || file.contains("..") || file.starts_with('/') || file.contains(':') {
            continue;
        }
        manifest.thumbnails.push(file.to_string());
    }

    manifest.valid = true;
    manifest
}

/// Where a graphic's manifest lives, given a template folder and the name an
/// item carries: the name pointing straight at `<name>.ograf.json`, or the
/// name being a folder that holds exactly one manifest. A folder holding
/// several is left alone on purpose - guessing one would preview the wrong
/// graphic.
pub fn find_manifest(template_path: &str, name: &str) -> Option<PathBuf> {
    if template_path.is_empty() || name.is_empty() {
        return None;
    }
    let base_name = name.replace('\\', "/");
    // The name comes off a rundown item, so it must not reach out of the
    // template folder.
    if base_name.contains("..") || base_name.starts_with('/') || base_name.contains(':') {
        return None;
    }

    let root = Path::new(template_path);
    let direct = root.join(format!("{base_name}.ograf.json"));
    if direct.exists() {
        return Some(direct);
    }

    let folder = root.join(&base_name);
    if folder.is_dir() {
        // QDir::Files without QDir::Hidden: files only, no dot-files.
        let mut manifests: Vec<String> = std::fs::read_dir(&folder)
            .ok()?
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|file| !file.starts_with('.') && is_manifest_file_name(file))
            .collect();
        if manifests.len() == 1 {
            return Some(folder.join(manifests.remove(0)));
        }
    }
    None
}

/// Reads and parses the manifest at this path.
pub fn load(manifest_path: &Path) -> Manifest {
    match std::fs::read(manifest_path) {
        Ok(content) => parse(&content),
        Err(_) => refused("The manifest could not be opened."),
    }
}

#[cfg(test)]
mod tests;
