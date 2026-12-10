//! `Common/TemplatePreviewData.h`: what the Preview panel hands a CasparCG
//! template, and how it fits the page to the panel.
//!
//! Stands in for `caspar_common::template_preview_data` (wave-1 item 2).
//!
//! The string is built the way `TemplateCommand::getTemplateData` builds it for
//! the server - same JSON or XML choice, uppercase and newline handling -
//! without the extra escaping AMCP needs on top.

use crate::qt;
use serde_json::Value;

/// The XML escaping `Xml::encode` applies to a value on air.
pub fn xml_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&apos;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            c => out.push(c),
        }
    }
    out
}

/// `newline_behavior` as TemplateCommand has it: 0 strip, 1 keep (innerText),
/// 2 `<br>` (innerHTML).
pub fn apply_newlines(value: &str, newline_behavior: i32) -> String {
    match newline_behavior {
        0 => value.replace("\r\n", "").replace(['\n', '\r'], ""),
        2 => value.replace("\r\n", "<br>").replace(['\n', '\r'], "<br>"),
        _ => value.to_string(),
    }
}

/// The data string for a template, from an item's fields.
pub fn data_string(
    fields: &[(String, String)],
    as_json: bool,
    uppercase: bool,
    newline_behavior: i32,
) -> String {
    if as_json {
        // A QJsonObject: a key given twice keeps its last value, and the keys
        // come out in order.
        let mut object = serde_json::Map::new();
        for (key, value) in fields {
            let value = if uppercase {
                value.to_uppercase()
            } else {
                value.clone()
            };
            object.insert(key.clone(), Value::String(value));
        }
        return qt::json_compact(&Value::Object(object));
    }

    let mut xml = String::from("<templateData>");
    for (key, value) in fields {
        let mut value = xml_encode(&apply_newlines(value, newline_behavior));
        if uppercase {
            // After encoding, as the original does it: `&amp;` goes out as `&AMP;`.
            value = value.to_uppercase();
        }
        xml.push_str(&format!(
            "<componentData id=\"{key}\"><data id=\"text\" value=\"{value}\"/></componentData>"
        ));
    }
    xml.push_str("</templateData>");
    xml
}

/// A template's `window.debugData` object body, as a JSON string the template
/// can parse. Written with double quotes it already is JSON; single quotes are
/// the other way templates write it. Empty when it is neither.
pub fn debug_data_as_json(object_text: &str) -> String {
    let parse = |text: &str| match serde_json::from_str::<Value>(text) {
        Ok(value @ Value::Object(_)) => Some(value),
        _ => None,
    };

    let document = parse(object_text).or_else(|| parse(&object_text.replace('\'', "\"")));
    match document {
        Some(value) => qt::json_compact(&value),
        None => String::new(),
    }
}

/// A string as a JavaScript string literal, quotes and all, safe to put into a
/// script: every quote, backslash and line break escaped.
pub fn js_string(value: &str) -> String {
    // JSON allows these two raw; a JavaScript string literal before ES2019 does not.
    qt::json_string(value)
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// How a page designed at design_width x design_height fits a panel: scaled to
/// fit whole, keeping its shape, centred.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}

impl Default for Fit {
    fn default() -> Self {
        Self {
            scale: 1.0,
            x: 0.0,
            y: 0.0,
        }
    }
}

pub fn fit(panel_width: i32, panel_height: i32, design_width: i32, design_height: i32) -> Fit {
    let mut result = Fit::default();
    if panel_width <= 0 || panel_height <= 0 || design_width <= 0 || design_height <= 0 {
        return result;
    }

    let sx = panel_width as f64 / design_width as f64;
    let sy = panel_height as f64 / design_height as f64;
    result.scale = if sx < sy { sx } else { sy };
    result.x = (panel_width as f64 - design_width as f64 * result.scale) / 2.0;
    result.y = (panel_height as f64 - design_height as f64 * result.scale) / 2.0;
    result
}

/// The script that lays the page out at its design size and scales it into the
/// panel. A CSS transform rather than the view's zoom factor, which stops at
/// 25 % - still too large for a panel a few hundred pixels wide.
pub fn fit_script(f: &Fit, design_width: i32, design_height: i32) -> String {
    format!(
        "(function () {{ var id = 'casparcg-preview-fit'; var style = document.getElementById(id); \
         if (!style) {{ style = document.createElement('style'); style.id = id;   \
         (document.head || document.documentElement).appendChild(style); }} \
         style.textContent = 'html {{ width: {design_width}px; height: {design_height}px; overflow: hidden; \
         transform-origin: 0 0; transform: translate({}px, {}px) scale({}); }} \
         body {{ overflow: hidden; }}';}})();",
        crate::qt::fmt_f(f.x, 2),
        crate::qt::fmt_f(f.y, 2),
        crate::qt::fmt_f(f.scale, 5),
    )
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-templatepreview.cpp`.
    use super::*;

    fn fields() -> Vec<(String, String)> {
        vec![
            ("f0".to_string(), "S\u{e9}ville & \"Co\"".to_string()),
            ("f1".to_string(), "line one\nline two".to_string()),
            ("label".to_string(), "<b>Keynote</b>".to_string()),
        ]
    }

    fn object(text: &str) -> serde_json::Map<String, Value> {
        match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(map)) => map,
            _ => serde_json::Map::new(),
        }
    }

    #[test]
    fn json() {
        let json = data_string(&fields(), true, false, 1);
        let parsed = object(&json);
        assert!(
            !parsed.is_empty(),
            "the JSON string parses as an object, as a template's JSON.parse will"
        );
        assert!(
            parsed["f0"] == "S\u{e9}ville & \"Co\"",
            "a value with quotes and accents comes back exactly"
        );
        assert!(
            parsed["f1"] == "line one\nline two",
            "and one with a line break"
        );
        assert!(
            !json.contains("\\\"Co\\\\\""),
            "without the extra escaping AMCP adds on air"
        );
        assert!(
            object(&data_string(&fields(), true, true, 1))["label"] == "<B>KEYNOTE</B>",
            "uppercase data is uppercased, as on air"
        );
    }

    #[test]
    fn xml() {
        let xml = data_string(&fields(), false, false, 1);
        assert!(
            xml.starts_with("<templateData>") && xml.ends_with("</templateData>"),
            "XML is a templateData document"
        );
        assert!(
            xml.contains("<componentData id=\"f0\"><data id=\"text\" value=\"S\u{e9}ville &amp; &quot;Co&quot;\"/></componentData>"),
            "each field is a componentData with its value encoded, in plain quotes"
        );
        assert!(
            xml.contains("value=\"line one&#10;line two\""),
            "keeping line breaks encodes them"
        );
        assert!(
            data_string(&fields(), false, false, 0).contains("value=\"line oneline two\""),
            "stripping line breaks removes them"
        );
        assert!(
            data_string(&fields(), false, false, 2)
                .contains("value=\"line one&lt;br&gt;line two\""),
            "innerHTML turns them into an encoded <br>"
        );
        assert!(!xml.contains("\\\""), "no AMCP escaping");
        assert!(
            data_string(&[], false, false, 1) == "<templateData></templateData>",
            "no fields is an empty document"
        );
    }

    #[test]
    fn sample_data() {
        assert!(
            object(&debug_data_as_json(
                "{ \"hours\": \"0\", \"minutes\": \"15\" }"
            ))["minutes"]
                == "15",
            "a double-quoted debugData object becomes a JSON string"
        );
        assert!(
            object(&debug_data_as_json("{ 'f0': 'Name', 'f1': 'Title' }"))["f1"] == "Title",
            "a single-quoted one too"
        );
        assert!(
            debug_data_as_json("{ f0: someVariable }").is_empty(),
            "something that is not data is nothing"
        );
    }

    #[test]
    fn javascript() {
        let nasty = "a \"quote\", a 'quote', a \\backslash\\, a\nbreak, </script> and \u{2028}";
        let literal = js_string(nasty);
        assert!(
            literal.starts_with('"') && literal.ends_with('"'),
            "a literal is quoted"
        );
        assert!(
            !literal.contains('\n') && !literal.contains('\u{2028}'),
            "with no raw line break or line separator inside"
        );
        let back: Vec<String> = serde_json::from_str(&format!("[{literal}]")).unwrap();
        assert!(back[0] == nasty, "and it reads back to exactly the string");
    }

    #[test]
    fn fitting_the_page() {
        let f = fit(480, 270, 1920, 1080);
        assert!(
            (f.scale - 0.25).abs() < 1e-9 && f.x == 0.0 && f.y == 0.0,
            "a 16:9 panel shows the whole frame at a quarter"
        );
        let f = fit(480, 400, 1920, 1080);
        assert!(
            (f.scale - 0.25).abs() < 1e-9 && f.x == 0.0 && (f.y - 65.0).abs() < 1e-9,
            "a tall panel letterboxes, centred"
        );
        let f = fit(300, 270, 1920, 1080);
        assert!(
            (f.scale - 0.15625).abs() < 1e-9 && f.x.abs() < 1e-9,
            "a narrow panel scales below the view's 25 % zoom limit"
        );
        let f = fit(0, 270, 1920, 1080);
        assert!(
            f.scale == 1.0,
            "a panel with no size yet leaves the page alone"
        );

        let script = fit_script(&fit(480, 400, 1920, 1080), 1920, 1080);
        assert!(
            script.contains("width: 1920px; height: 1080px")
                && script.contains("translate(0.00px, 65.00px) scale(0.25000)"),
            "the script lays the page out at its design size and scales it into place"
        );
    }
}
