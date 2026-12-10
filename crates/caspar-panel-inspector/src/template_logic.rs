//! The rules inside the template sections, apart from their widgets:
//! the value stepper of the data table (`NumericValueDelegate`), the template
//! function scan (`InspectorInvokeWidget::scanTemplateFunctions`), the
//! `window.debugData` import (`InspectorTemplateWidget::loadDebugData`) and the
//! expected-row resolution (`InspectorTemplateWidget::expectedBaseRow`).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use regex::Regex;

use crate::host::{KeyValue, SheetConnection, SheetRow};

/// The edit modes of a template data row (`NumericValueDelegate::Mode`).
pub mod mode {
    /// Text.
    pub const TEXT: i32 = 0;
    /// Integer.
    pub const INTEGER: i32 = 1;
    /// Decimal.
    pub const DECIMAL: i32 = 2;
    /// Boolean.
    pub const BOOLEAN: i32 = 3;
    /// Colour.
    pub const COLOR: i32 = 4;
    /// Cycle through a list.
    pub const CYCLE: i32 = 5;
}

/// `isNumeric`: a trimmed, non-empty text that `toDouble()` reads.
pub fn is_numeric(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && qtcompat::to_double(t).is_some()
}

/// Boolean rows read "true", "1" and "yes" (any case) as true.
pub fn is_true(text: &str) -> bool {
    matches!(text.trim().to_lowercase().as_str(), "true" | "1" | "yes")
}

/// What a click in the interaction column does to a row's value. `up` is the
/// upper half of the cell. `None`: nothing changes. Colour rows open a picker
/// instead and are not handled here.
pub fn step_value(mode: i32, text: &str, cycle_values: &str, up: bool) -> Option<String> {
    match mode {
        mode::BOOLEAN => Some(if is_true(text) { "false" } else { "true" }.to_string()),
        mode::CYCLE => {
            let values: Vec<&str> = cycle_values.split('|').filter(|v| !v.is_empty()).collect();
            if values.is_empty() {
                return None;
            }
            let current = values.iter().position(|v| *v == text.trim());
            let n = values.len();
            let next = if up {
                match current {
                    None => 0,
                    Some(i) => (i + 1) % n,
                }
            } else {
                match current {
                    None | Some(0) => n - 1,
                    Some(i) => i - 1,
                }
            };
            Some(values[next].to_string())
        }
        mode::INTEGER | mode::DECIMAL => {
            if !is_numeric(text) {
                return None;
            }
            let trimmed = text.trim();
            let step = if mode == mode::INTEGER { 1.0 } else { 0.1 };
            let zero_padded = mode == mode::INTEGER
                && trimmed.chars().count() > 1
                && trimmed.starts_with('0')
                && trimmed.chars().all(|c| c.is_numeric());
            let pad = if zero_padded {
                trimmed.chars().count()
            } else {
                0
            };
            let current = qtcompat::to_double_or_zero(trimmed);
            let value = if up { current + step } else { current - step };
            if mode == mode::INTEGER {
                let int = value as i32;
                let result = int.to_string();
                let pad_now = zero_padded && (up || int >= 0);
                Some(if pad_now {
                    qtcompat::string::right_justified(&result, pad, '0')
                } else {
                    result
                })
            } else {
                Some(qtcompat::fmt_f(value, 1))
            }
        }
        _ => None,
    }
}

/// The webcg lifecycle functions, driven by the client's own commands rather
/// than by CG INVOKE, so never offered.
const LIFECYCLE: [&str; 7] = ["update", "play", "stop", "next", "remove", "init", "data"];

fn function_patterns() -> &'static [Regex; 3] {
    static PATTERNS: OnceLock<[Regex; 3]> = OnceLock::new();
    // QRegularExpression without UseUnicodePropertiesOption: \w, \s and \b are ASCII.
    PATTERNS.get_or_init(|| {
        let w = "A-Za-z0-9_";
        let s = r"[ \t\n\x0B\f\r]";
        let compile = |p: String| Regex::new(&p).expect("pattern");
        [
            compile(format!(r"(?-u:\b)function{s}+([A-Za-z_$][{w}$]*){s}*\(")),
            compile(format!(r"window\.([A-Za-z_$][{w}$]*){s}*={s}*(?:async{s}+)?function")),
            compile(format!(r"(?:const|let|var){s}+([A-Za-z_$][{w}$]*){s}*={s}*(?:async{s}+)?(?:function(?-u:\b)|\([^)]*\){s}*=>)")),
        ]
    })
}

/// The functions a template declares, in the order the three patterns find
/// them, each once, the lifecycle functions left out.
pub fn discover_functions(content: &str) -> Vec<String> {
    let mut discovered: Vec<String> = Vec::new();
    for pattern in function_patterns() {
        for captures in pattern.captures_iter(content) {
            let name = captures[1].to_string();
            if !LIFECYCLE.contains(&name.as_str()) && !discovered.contains(&name) {
                discovered.push(name);
            }
        }
    }
    discovered
}

/// `modeToInt` of the debug data import.
pub fn debug_mode_to_int(mode: &str) -> i32 {
    match mode {
        "integer" => mode::INTEGER,
        "decimal" => mode::DECIMAL,
        "boolean" => mode::BOOLEAN,
        "color" => mode::COLOR,
        m if m.starts_with("cycle") => mode::CYCLE,
        _ => mode::TEXT,
    }
}

/// What a `window.debugData` import found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugData {
    /// Key, value, declared mode spec (empty when none), in the order written.
    pub fields: Vec<(String, String, String)>,
}

fn kv_pattern() -> &'static Regex {
    static P: OnceLock<Regex> = OnceLock::new();
    P.get_or_init(|| {
        Regex::new(r#"['"]([^'"]+)['"][ \t\n\x0B\f\r]*:[ \t\n\x0B\f\r]*['"]([^'"]*)['"]"#)
            .expect("pattern")
    })
}

/// Finds `window.debugData = { ... }` (and `window.debugDataModes`) in a
/// template. `None` when there is no debugData block.
pub fn parse_debug_data(content: &str) -> Option<DebugData> {
    let space = r"[ \t\n\x0B\f\r]";
    let data = Regex::new(&format!(
        r"window\.debugData{space}*={space}*\{{([^}}]*)\}}"
    ))
    .expect("pattern");
    let modes = Regex::new(&format!(
        r"window\.debugDataModes{space}*={space}*\{{([^}}]*)\}}"
    ))
    .expect("pattern");
    let block = data.captures(content)?.get(1)?.as_str().to_string();

    let mut field_modes: BTreeMap<String, String> = BTreeMap::new();
    if let Some(m) = modes.captures(content) {
        for c in kv_pattern().captures_iter(&m[1]) {
            field_modes.insert(c[1].to_string(), c[2].to_string());
        }
    }
    let fields = kv_pattern()
        .captures_iter(&block)
        .map(|c| {
            (
                c[1].to_string(),
                c[2].to_string(),
                field_modes.get(&c[1]).cloned().unwrap_or_default(),
            )
        })
        .collect();
    Some(DebugData { fields })
}

/// The merge rule of both imports: keys already in the table keep their row
/// and value; new keys are appended (with the parsed value only when
/// `with_values`). A declared mode is the template's to say. Returns the number
/// of rows added.
pub fn merge_debug_data(rows: &mut Vec<KeyValue>, data: &DebugData, with_values: bool) -> usize {
    let mut added = 0;
    for (key, value, mode_spec) in &data.fields {
        // QMap<key, row>: with a key in the table twice, the later row answers.
        let index = match rows.iter().rposition(|r| r.key == *key) {
            Some(i) => i,
            None => {
                rows.push(KeyValue::new(key, if with_values { value } else { "" }));
                added += 1;
                rows.len() - 1
            }
        };
        if !mode_spec.is_empty() {
            rows[index].mode = debug_mode_to_int(mode_spec);
            if let Some(values) = mode_spec.strip_prefix("cycle:") {
                rows[index].cycle_values = values.to_string();
            }
        }
    }
    added
}

/// `expectedBaseRow`: the row a field's value picks in the tab, and how it was
/// picked. `-1` when it picks none.
pub fn expected_base_row(
    connection: &SheetConnection,
    rows: &[SheetRow],
    raw_start: &str,
    lines: i32,
) -> (i32, String) {
    let cell = |row: &SheetRow, column: &str| {
        row.get(column)
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    };

    if connection.counts_sets() {
        let wanted = match qtcompat::to_int(raw_start) {
            Some(n) if n >= 1 => n,
            _ => return (-1, String::new()),
        };
        let is_member = |row: &SheetRow| {
            let value = cell(row, &connection.sets_column);
            if value.is_empty() {
                return false;
            }
            !connection.sets_digit || value.chars().any(|c| c.is_numeric())
        };
        let mut seen = 0;
        let mut i = 0;
        while i < rows.len() {
            if !is_member(&rows[i]) {
                i += 1;
                continue;
            }
            let first = i;
            while i < rows.len() && is_member(&rows[i]) {
                i += 1;
            }
            seen += 1;
            if seen == wanted {
                let header = if first > 0 && !is_member(&rows[first - 1]) {
                    first - 1
                } else {
                    first
                };
                return (header as i32, format!("set {wanted} of {seen}"));
            }
            // The C++ for-loop steps once more past the run's end.
            i += 1;
        }
        return (-1, format!("only {seen} set(s) in the tab"));
    }

    if lines > 1 {
        return match qtcompat::to_int(raw_start) {
            Some(n) if n >= 1 => ((n - 1) * lines, format!("set {n}, stride {lines}")),
            _ => (-1, String::new()),
        };
    }

    let target = raw_start.trim();
    if let Some(i) = rows.iter().position(|row| cell(row, "ID") == target) {
        return (i as i32, format!("ID {target}"));
    }
    if let Some(position) = qtcompat::to_int(target) {
        if position >= 1 && position as usize <= rows.len() {
            return (position - 1, format!("no ID {target}, position {target}"));
        }
    }
    (-1, format!("no row with ID {target}"))
}

/// The freshness label: text and colour class (0 grey, 1 amber, 2 red).
pub fn freshness(origin: &crate::host::SheetRowsOrigin) -> (String, u8) {
    let source = origin.describe();
    let Some(seconds) = origin.age_seconds else {
        return (
            if origin.is_cached() {
                format!("{source} \u{b7} age unknown")
            } else {
                source.to_string()
            },
            0,
        );
    };
    let seconds = seconds.max(0);
    let age = if seconds < 60 {
        "just now".to_string()
    } else if seconds < 3600 {
        format!("{}m old", seconds / 60)
    } else if seconds < 86400 {
        format!("{}h old", seconds / 3600)
    } else {
        format!("{}d old", seconds / 86400)
    };
    let colour = if seconds >= 86400 {
        2
    } else if seconds >= 3600 {
        1
    } else {
        0
    };
    (format!("{source} \u{b7} {age}"), colour)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boolean_toggles() {
        assert_eq!(
            step_value(mode::BOOLEAN, " Yes ", "", true).as_deref(),
            Some("false")
        );
        assert_eq!(
            step_value(mode::BOOLEAN, "0", "", true).as_deref(),
            Some("true")
        );
    }

    #[test]
    fn cycle_wraps_both_ways() {
        assert_eq!(
            step_value(mode::CYCLE, "center", "left|center|right", true).as_deref(),
            Some("right")
        );
        assert_eq!(
            step_value(mode::CYCLE, "right", "left|center|right", true).as_deref(),
            Some("left")
        );
        assert_eq!(
            step_value(mode::CYCLE, "left", "left|center|right", false).as_deref(),
            Some("right")
        );
        assert_eq!(
            step_value(mode::CYCLE, "other", "left||right", true).as_deref(),
            Some("left")
        );
        assert_eq!(
            step_value(mode::CYCLE, "other", "left|right", false).as_deref(),
            Some("right")
        );
        assert_eq!(step_value(mode::CYCLE, "x", "", true), None);
    }

    #[test]
    fn integers_keep_their_zero_padding() {
        assert_eq!(
            step_value(mode::INTEGER, "007", "", true).as_deref(),
            Some("008")
        );
        assert_eq!(
            step_value(mode::INTEGER, "009", "", true).as_deref(),
            Some("010")
        );
        assert_eq!(
            step_value(mode::INTEGER, "001", "", false).as_deref(),
            Some("000")
        );
        assert_eq!(
            step_value(mode::INTEGER, "00", "", false).as_deref(),
            Some("-1")
        );
        assert_eq!(
            step_value(mode::INTEGER, "5", "", false).as_deref(),
            Some("4")
        );
        assert_eq!(
            step_value(mode::INTEGER, "2.7", "", true).as_deref(),
            Some("3")
        );
        assert_eq!(step_value(mode::INTEGER, "abc", "", true), None);
    }

    #[test]
    fn decimals_step_by_a_tenth() {
        assert_eq!(
            step_value(mode::DECIMAL, "1.25", "", true).as_deref(),
            Some("1.4")
        );
        assert_eq!(
            step_value(mode::DECIMAL, "0", "", false).as_deref(),
            Some("-0.1")
        );
        assert_eq!(step_value(mode::TEXT, "1", "", true), None);
    }

    #[test]
    fn discovers_declared_functions_once_without_lifecycle() {
        let html = r#"
            function play() {}
            function showScore(a, b) {}
            window.hideAll = async function () {}
            const bump = (x) => x + 1;
            let later = async function() {};
            var notAFunction = 3;
            function showScore() {}
            window.update = function() {}
        "#;
        assert_eq!(
            discover_functions(html),
            ["showScore", "hideAll", "bump", "later"]
        );
    }

    #[test]
    fn debug_data_with_modes() {
        let html = r#"<script>
            window.debugData = { "f0": "Home", 'score': "3", "align": "left" };
            window.debugDataModes = { "score": "integer", "align": "cycle:left|center|right" };
        </script>"#;
        let data = parse_debug_data(html).expect("found");
        assert_eq!(
            data.fields,
            vec![
                ("f0".into(), "Home".into(), String::new()),
                ("score".into(), "3".into(), "integer".into()),
                (
                    "align".into(),
                    "left".into(),
                    "cycle:left|center|right".into()
                ),
            ]
        );
        let mut rows = vec![KeyValue::new("score", "7")];
        let added = merge_debug_data(&mut rows, &data, false);
        assert_eq!(added, 2);
        assert_eq!(rows[0], KeyValue::with_mode("score", "7", 1, ""));
        assert_eq!(rows[1], KeyValue::new("f0", ""));
        assert_eq!(
            rows[2],
            KeyValue::with_mode("align", "", 5, "left|center|right")
        );
        assert_eq!(parse_debug_data("<html></html>"), None);
    }

    fn row(pairs: &[(&str, &str)]) -> SheetRow {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn one_line_matches_id_then_position() {
        let connection = SheetConnection {
            tab: "Q".into(),
            blocks: vec![("question".into(), 1)],
            ..Default::default()
        };
        let rows = vec![
            row(&[("ID", "10")]),
            row(&[("ID", "3")]),
            row(&[("ID", "")]),
        ];
        assert_eq!(
            expected_base_row(&connection, &rows, "3", 1),
            (1, "ID 3".into())
        );
        assert_eq!(
            expected_base_row(&connection, &rows, "2", 1),
            (1, "no ID 2, position 2".into())
        );
        assert_eq!(
            expected_base_row(&connection, &rows, "9", 1),
            (-1, "no row with ID 9".into())
        );
    }

    #[test]
    fn several_lines_stride() {
        let connection = SheetConnection {
            tab: "CAL".into(),
            blocks: vec![("week".into(), 6)],
            ..Default::default()
        };
        assert_eq!(
            expected_base_row(&connection, &[], "3", 6),
            (12, "set 3, stride 6".into())
        );
        assert_eq!(expected_base_row(&connection, &[], "0", 6).0, -1);
    }

    #[test]
    fn counted_sets_find_the_header_above_the_run() {
        let connection = SheetConnection {
            tab: "LINEUP".into(),
            blocks: vec![("home".into(), 12)],
            sets_column: "NUMBER".into(),
            sets_digit: true,
            ..Default::default()
        };
        let rows = vec![
            row(&[("NUMBER", "TEAM A")]),
            row(&[("NUMBER", "1")]),
            row(&[("NUMBER", "2")]),
            row(&[("NUMBER", "TEAM B")]),
            row(&[("NUMBER", "7")]),
        ];
        assert_eq!(
            expected_base_row(&connection, &rows, "1", 12),
            (0, "set 1 of 1".into())
        );
        assert_eq!(
            expected_base_row(&connection, &rows, "2", 12),
            (3, "set 2 of 2".into())
        );
        assert_eq!(
            expected_base_row(&connection, &rows, "3", 12),
            (-1, "only 2 set(s) in the tab".into())
        );
    }

    #[test]
    fn freshness_by_age() {
        use crate::host::{SheetRowsOrigin, SheetSource};
        let mut origin = SheetRowsOrigin {
            source: SheetSource::Cache,
            ..Default::default()
        };
        assert_eq!(freshness(&origin), ("cache \u{b7} age unknown".into(), 0));
        origin.age_seconds = Some(30);
        assert_eq!(freshness(&origin).0, "cache \u{b7} just now");
        origin.age_seconds = Some(7200);
        assert_eq!(freshness(&origin), ("cache \u{b7} 2h old".into(), 1));
        origin.age_seconds = Some(200_000);
        assert_eq!(freshness(&origin), ("cache \u{b7} 2d old".into(), 2));
        origin.source = SheetSource::Sheet;
        origin.age_seconds = None;
        assert_eq!(freshness(&origin).0, "live");
    }
}
