//! The configuration rows the NDI panel reads and writes, and the grid rules
//! that go with them (`NdiPanelWidget`'s `restoreConfig`, `saveConfig`,
//! `defaultLayoutForCount`, `validLayoutsForCount`, `updateGridSize`).

use std::sync::Arc;

use caspar_common::qt_json::{self, Json, JsonObject, JsonValue};
use caspar_ndi::{RecvBandwidth, TransformationMode};

/// Where settings live: the `Configuration` table in the client, a map in
/// tests. `get` answers an empty string for a row that does not exist, as
/// `getConfigurationByName(name).getValue()` does.
pub trait ConfigStore {
    /// The value of row `name`, or an empty string when there is none.
    fn get(&self, name: &str) -> String;
    /// `updateConfiguration(ConfigurationModel(0, name, value))`.
    fn set(&mut self, name: &str, value: &str);
}

impl ConfigStore for caspar_db::Database {
    fn get(&self, name: &str) -> String {
        self.get_configuration_by_name(name).value
    }

    fn set(&mut self, name: &str, value: &str) {
        self.update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
    }
}

impl ConfigStore for Arc<caspar_db::Database> {
    fn get(&self, name: &str) -> String {
        self.get_configuration_by_name(name).value
    }

    fn set(&mut self, name: &str, value: &str) {
        self.update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
    }
}

impl ConfigStore for std::collections::BTreeMap<String, String> {
    fn get(&self, name: &str) -> String {
        std::collections::BTreeMap::get(self, name)
            .cloned()
            .unwrap_or_default()
    }

    fn set(&mut self, name: &str, value: &str) {
        self.insert(name.to_string(), value.to_string());
    }
}

/// The row names, as the C++ writes them.
pub mod keys {
    /// Number of tiles in the grid.
    pub const OUTPUT_COUNT: &str = "NdiOutputCount";
    /// Grid shape, as `<cols>x<rows>`.
    pub const LAYOUT: &str = "NdiLayout";
    /// JSON with each tile's source and mute state.
    pub const OUTPUT_CONFIG: &str = "NdiOutputConfig";
    /// Whether tiles get their sources back on start.
    pub const RESTORE_OUTPUTS: &str = "NdiRestoreOutputs";
    /// The Quality > Bandwidth choice.
    pub const BANDWIDTH: &str = "NdiBandwidth";
    /// The Quality > Frame rate choice.
    pub const FPS_LIMIT: &str = "NdiFpsLimit";
    /// The Quality > Scaling choice.
    pub const SCALING_QUALITY: &str = "NdiScalingQuality";
    /// `PanelHelper::isPanelCollapsed("NDI")`.
    pub const COLLAPSED: &str = "PanelCollapsed_NDI";
}

/// `QString::toInt()` without `ok`: 0 when it is not a number.
pub(crate) fn to_int(text: &str) -> i32 {
    qtcompat::to_int(text).unwrap_or(0)
}

/// `defaultLayoutForCount`: (columns, rows), square or near-square.
pub fn default_layout_for_count(count: i32) -> (i32, i32) {
    match count {
        1 => (1, 1),
        2 => (2, 1),
        3 => (3, 1),
        4 => (2, 2),
        5 => (5, 1),
        6 => (3, 2),
        7 => (7, 1),
        8 => (4, 2),
        9 => (3, 3),
        _ => (1, 1),
    }
}

/// `validLayoutsForCount`: every (columns, rows) that holds exactly `count`.
pub fn valid_layouts_for_count(count: i32) -> Vec<(i32, i32)> {
    (1..=count)
        .filter(|c| count % c == 0)
        .map(|c| (c, count / c))
        .collect()
}

/// A Layout menu entry's text (`QString("%1 x %2")`).
pub fn layout_label(cols: i32, rows: i32) -> String {
    format!("{cols} x {rows}")
}

/// `qBound(1, count, 9)`.
pub fn bound_count(count: i32) -> i32 {
    count.clamp(1, 9)
}

/// What `restoreConfig` reads back: the grid's shape and, when restoring is
/// on, which source was in which tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoredConfig {
    /// Number of tiles.
    pub output_count: i32,
    /// Grid columns.
    pub cols: i32,
    /// Grid rows.
    pub rows: i32,
    /// `pendingAssignments`: (source name, muted) per tile.
    pub assignments: Vec<(String, bool)>,
}

/// `restoreOutputsEnabled`: on unless the row says something other than "true".
pub fn restore_outputs_enabled(config: &dyn ConfigStore) -> bool {
    let value = config.get(keys::RESTORE_OUTPUTS);
    value.is_empty() || value == "true"
}

/// `restoreConfig`.
pub fn restore(config: &dyn ConfigStore) -> RestoredConfig {
    let count = config.get(keys::OUTPUT_COUNT);
    let output_count = if count.is_empty() {
        1
    } else {
        bound_count(to_int(&count))
    };

    // The C++ splits on 'x' and reads the first two parts; anything past them
    // is ignored ("3x2x9" is 3 x 2).
    let layout = config.get(keys::LAYOUT);
    let mut shape = None;
    if !layout.is_empty() && layout.contains('x') {
        let mut parts = layout.split('x');
        let cols = to_int(parts.next().unwrap_or(""));
        let rows = to_int(parts.next().unwrap_or(""));
        if cols > 0 && rows > 0 {
            shape = Some((cols, rows));
        }
    }
    let (cols, rows) = shape.unwrap_or_else(|| default_layout_for_count(output_count));

    let mut assignments = Vec::new();
    if restore_outputs_enabled(config) {
        assignments = parse_output_config(&config.get(keys::OUTPUT_CONFIG));
    }

    RestoredConfig {
        output_count,
        cols,
        rows,
        assignments,
    }
}

/// The tiles in `NdiOutputConfig`: nothing unless it is a JSON array; an
/// entry that is not an object reads as an empty, unmuted tile
/// (`QJsonValue::toObject()` of anything else is `{}`).
pub fn parse_output_config(json: &str) -> Vec<(String, bool)> {
    if json.is_empty() {
        return Vec::new();
    }
    let Ok(Json::Array(entries)) = qt_json::parse(json.as_bytes()) else {
        return Vec::new();
    };
    entries
        .iter()
        .map(|entry| {
            let object = entry.object();
            let field = |key: &str| object.and_then(|o| o.get(key));
            (
                field("source").str().to_string(),
                field("muted").bool_or(false),
            )
        })
        .collect()
}

/// `saveConfig`'s `NdiOutputConfig`: compact Qt JSON, keys in Qt's order.
pub fn output_config_json(tiles: &[(String, bool)]) -> String {
    let array = tiles
        .iter()
        .map(|(source, muted)| {
            let mut object = JsonObject::new();
            object.insert("source", Json::String(source.clone()));
            object.insert("muted", Json::Bool(*muted));
            Json::Object(object)
        })
        .collect();
    qt_json::to_compact(&Json::Array(array))
}

/// `saveConfig`: count, shape and tiles.
pub fn save(
    config: &mut dyn ConfigStore,
    count: i32,
    cols: i32,
    rows: i32,
    tiles: &[(String, bool)],
) {
    config.set(keys::OUTPUT_COUNT, &count.to_string());
    config.set(keys::LAYOUT, &format!("{cols}x{rows}"));
    config.set(keys::OUTPUT_CONFIG, &output_config_json(tiles));
}

/// The Quality settings every viewer gets (`applyPerformanceSettings`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Performance {
    /// Receiver bandwidth.
    pub bandwidth: RecvBandwidth,
    /// Frame-rate cap; 0 means none.
    pub fps_limit: i32,
    /// How frames are scaled to the tile.
    pub scaling: TransformationMode,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            bandwidth: RecvBandwidth::Highest,
            fps_limit: 0,
            scaling: TransformationMode::Smooth,
        }
    }
}

/// `applyPerformanceSettings`' reading of the three rows.
pub fn performance(config: &dyn ConfigStore) -> Performance {
    let bandwidth = if config.get(keys::BANDWIDTH) == "low" {
        RecvBandwidth::Lowest
    } else {
        RecvBandwidth::Highest
    };
    let fps = config.get(keys::FPS_LIMIT);
    let fps_limit = if fps.is_empty() { 0 } else { to_int(&fps) };
    let scaling = if config.get(keys::SCALING_QUALITY) == "fast" {
        TransformationMode::Fast
    } else {
        TransformationMode::Smooth
    };
    Performance {
        bandwidth,
        fps_limit,
        scaling,
    }
}

/// One choice in a Quality submenu: its text, the value written, and whether
/// it is the current one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The menu text.
    pub label: &'static str,
    /// The value written to the settings when chosen.
    pub value: String,
    /// Whether this is the current choice.
    pub checked: bool,
}

/// Quality > Bandwidth, as built when the menu opens.
pub fn bandwidth_choices(config: &dyn ConfigStore) -> Vec<Choice> {
    let mut current = config.get(keys::BANDWIDTH);
    if current.is_empty() {
        current = "high".into();
    }
    [("High (Full Quality)", "high"), ("Low (Reduced)", "low")]
        .into_iter()
        .map(|(label, value)| Choice {
            label,
            value: value.into(),
            checked: value == current,
        })
        .collect()
}

/// Quality > Frame Rate Limit.
pub fn fps_choices(config: &dyn ConfigStore) -> Vec<Choice> {
    let current = config.get(keys::FPS_LIMIT);
    let current = if current.is_empty() {
        0
    } else {
        to_int(&current)
    };
    [
        ("Source Rate (Off)", 0),
        ("30 fps", 30),
        ("15 fps", 15),
        ("10 fps", 10),
        ("5 fps", 5),
    ]
    .into_iter()
    .map(|(label, value)| Choice {
        label,
        value: value.to_string(),
        checked: value == current,
    })
    .collect()
}

/// Quality > Scaling.
pub fn scaling_choices(config: &dyn ConfigStore) -> Vec<Choice> {
    let mut current = config.get(keys::SCALING_QUALITY);
    if current.is_empty() {
        current = "smooth".into();
    }
    [
        ("Smooth (High Quality)", "smooth"),
        ("Fast (Low CPU)", "fast"),
    ]
    .into_iter()
    .map(|(label, value)| Choice {
        label,
        value: value.into(),
        checked: value == current,
    })
    .collect()
}

/// The grid's spacing (`gridLayout->setSpacing(2)`).
pub const GRID_SPACING: i32 = 2;

/// `updateGridSize`: the grid's size in the space it has, each cell 16:9,
/// never wider than the space. `None` where the C++ returns early.
pub fn grid_size(avail_w: i32, avail_h: i32, cols: i32, rows: i32) -> Option<(i32, i32)> {
    if avail_w <= 0 || avail_h <= 0 {
        return None;
    }
    let spacing = GRID_SPACING;
    let cell_aspect = 16.0 / 9.0;
    let mut cell_w = f64::from(avail_w - spacing * (cols - 1)) / f64::from(cols);
    let mut cell_h = f64::from(avail_h - spacing * (rows - 1)) / f64::from(rows);
    if cell_w / cell_h > cell_aspect {
        cell_w = cell_h * cell_aspect;
    } else {
        cell_h = cell_w / cell_aspect;
    }
    let grid_w = (cell_w * f64::from(cols) + f64::from(spacing * (cols - 1))) as i32;
    let grid_h = (cell_h * f64::from(rows) + f64::from(spacing * (rows - 1))) as i32;
    let grid_w = grid_w.min(avail_w);
    Some((grid_w.max(1), grid_h.max(1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn store(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
        rows.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn default_layouts_are_square_or_near_square() {
        let all: Vec<_> = (1..=9).map(default_layout_for_count).collect();
        assert_eq!(
            all,
            [
                (1, 1),
                (2, 1),
                (3, 1),
                (2, 2),
                (5, 1),
                (3, 2),
                (7, 1),
                (4, 2),
                (3, 3)
            ]
        );
        assert_eq!(default_layout_for_count(0), (1, 1));
        assert_eq!(default_layout_for_count(10), (1, 1));
    }

    #[test]
    fn valid_layouts_are_the_divisor_pairs() {
        assert_eq!(valid_layouts_for_count(6), [(1, 6), (2, 3), (3, 2), (6, 1)]);
        assert_eq!(valid_layouts_for_count(7), [(1, 7), (7, 1)]);
        assert_eq!(valid_layouts_for_count(1), [(1, 1)]);
        assert_eq!(layout_label(2, 3), "2 x 3");
    }

    #[test]
    fn an_empty_database_restores_one_empty_tile() {
        let restored = restore(&store(&[]));
        assert_eq!(
            restored,
            RestoredConfig {
                output_count: 1,
                cols: 1,
                rows: 1,
                assignments: vec![]
            }
        );
    }

    #[test]
    fn count_is_bounded_and_bad_layouts_fall_back_to_the_default() {
        let r = restore(&store(&[("NdiOutputCount", "42"), ("NdiLayout", "0x3")]));
        assert_eq!((r.output_count, r.cols, r.rows), (9, 3, 3));
        let r = restore(&store(&[("NdiOutputCount", "abc"), ("NdiLayout", "wide")]));
        // toInt() of "abc" is 0, bounded to 1.
        assert_eq!((r.output_count, r.cols, r.rows), (1, 1, 1));
        let r = restore(&store(&[("NdiOutputCount", "6"), ("NdiLayout", "3x2x9")]));
        assert_eq!((r.output_count, r.cols, r.rows), (6, 3, 2));
        // A shape that does not match the count is kept, as in the C++.
        let r = restore(&store(&[("NdiOutputCount", "4"), ("NdiLayout", "1x1")]));
        assert_eq!((r.output_count, r.cols, r.rows), (4, 1, 1));
        let r = restore(&store(&[("NdiOutputCount", " 4 "), ("NdiLayout", "x")]));
        assert_eq!((r.output_count, r.cols, r.rows), (4, 2, 2));
    }

    #[test]
    fn tiles_are_restored_unless_switched_off() {
        let json = r#"[{"muted":true,"source":"A (1)"},{"muted":false,"source":""},7]"#;
        let on = store(&[("NdiOutputConfig", json)]);
        assert_eq!(
            restore(&on).assignments,
            vec![
                ("A (1)".to_string(), true),
                (String::new(), false),
                (String::new(), false)
            ]
        );
        let explicit = store(&[("NdiOutputConfig", json), ("NdiRestoreOutputs", "true")]);
        assert_eq!(restore(&explicit).assignments.len(), 3);
        let off = store(&[("NdiOutputConfig", json), ("NdiRestoreOutputs", "false")]);
        assert!(restore(&off).assignments.is_empty());
        let odd = store(&[("NdiOutputConfig", json), ("NdiRestoreOutputs", "1")]);
        assert!(restore(&odd).assignments.is_empty());
    }

    #[test]
    fn output_config_that_is_not_an_array_restores_nothing() {
        assert!(parse_output_config(r#"{"source":"A"}"#).is_empty());
        assert!(parse_output_config("[").is_empty());
        assert!(parse_output_config("").is_empty());
    }

    #[test]
    fn save_writes_compact_json_with_sorted_keys() {
        let mut config = store(&[]);
        save(
            &mut config,
            2,
            2,
            1,
            &[("CAM \"1\"".into(), false), (String::new(), true)],
        );
        assert_eq!(config["NdiOutputCount"], "2");
        assert_eq!(config["NdiLayout"], "2x1");
        assert_eq!(
            config["NdiOutputConfig"],
            r#"[{"muted":false,"source":"CAM \"1\""},{"muted":true,"source":""}]"#
        );
        assert_eq!(output_config_json(&[]), "[]");
    }

    #[test]
    fn performance_reads_the_three_rows() {
        assert_eq!(performance(&store(&[])), Performance::default());
        let p = performance(&store(&[
            ("NdiBandwidth", "low"),
            ("NdiFpsLimit", "15"),
            ("NdiScalingQuality", "fast"),
        ]));
        assert_eq!(
            p,
            Performance {
                bandwidth: RecvBandwidth::Lowest,
                fps_limit: 15,
                scaling: TransformationMode::Fast
            }
        );
        // Anything but "low" / "fast" is the default.
        let p = performance(&store(&[
            ("NdiBandwidth", "LOW"),
            ("NdiScalingQuality", "Fast"),
        ]));
        assert_eq!(p, Performance::default());
    }

    #[test]
    fn quality_menus_check_the_current_value() {
        let empty = store(&[]);
        let checked = |c: Vec<Choice>| {
            c.into_iter()
                .filter(|c| c.checked)
                .map(|c| c.label)
                .collect::<Vec<_>>()
        };
        assert_eq!(checked(bandwidth_choices(&empty)), ["High (Full Quality)"]);
        assert_eq!(checked(fps_choices(&empty)), ["Source Rate (Off)"]);
        assert_eq!(checked(scaling_choices(&empty)), ["Smooth (High Quality)"]);
        let set = store(&[
            ("NdiBandwidth", "low"),
            ("NdiFpsLimit", "5"),
            ("NdiScalingQuality", "fast"),
        ]);
        assert_eq!(checked(bandwidth_choices(&set)), ["Low (Reduced)"]);
        assert_eq!(checked(fps_choices(&set)), ["5 fps"]);
        assert_eq!(checked(scaling_choices(&set)), ["Fast (Low CPU)"]);
        // A value no entry has checks nothing.
        let odd = store(&[("NdiBandwidth", "medium"), ("NdiFpsLimit", "24")]);
        assert!(checked(bandwidth_choices(&odd)).is_empty());
        assert!(checked(fps_choices(&odd)).is_empty());
    }

    #[test]
    fn grid_cells_stay_sixteen_by_nine() {
        // Wide space: height decides. (396-0)/1 vs 200: cells 355.55 x 200.
        assert_eq!(grid_size(396, 200, 1, 1), Some((355, 200)));
        // Tall space: width decides.
        assert_eq!(grid_size(320, 400, 1, 1), Some((320, 180)));
        // 2 x 2 with spacing 2: cell w = (400-2)/2 = 199, h = (300-2)/2 = 149;
        // 199/149 < 16/9 so h = 199*9/16 = 111.9375.
        assert_eq!(grid_size(400, 300, 2, 2), Some((400, 225)));
        assert_eq!(grid_size(0, 300, 1, 1), None);
        assert_eq!(grid_size(300, -1, 1, 1), None);
        // Space smaller than the spacing still gives at least one pixel.
        assert_eq!(grid_size(1, 1, 9, 1), Some((1, 1)));
    }
}
