//! `Common/TemplatePreviewData.h`: what the Preview panel hands a CasparCG
//! template, and how it fits the page to the panel.
//!
//! A CasparCG template's `update(data)` is written for what the server sends:
//! a string, either `<templateData>` XML or JSON. The string here is built the
//! way TemplateCommand builds it for the server - same JSON or XML choice,
//! uppercase and newline handling - without the extra escaping AMCP needs on
//! top. A template is laid out for the channel (1920x1080 almost always), so
//! the page is laid out at that size and scaled into the panel.

use crate::qt_json::{self, Json, JsonObject};

/// The XML escaping `Xml::encode` applies to a value on air.
pub fn xml_encode(value: &str) -> String {
    crate::xml::encode(value)
}

/// `newline_behavior` as TemplateCommand has it: 0 strip, 1 keep
/// (innerText), 2 `<br>` (innerHTML).
pub fn apply_newlines(value: &str, newline_behavior: i32) -> String {
    let with = match newline_behavior {
        0 => "",
        2 => "<br>",
        _ => return value.to_string(),
    };
    value.replace("\r\n", with).replace(['\n', '\r'], with)
}

/// The data string for a template, from an item's fields.
pub fn data_string(
    fields: &[(String, String)],
    as_json: bool,
    uppercase: bool,
    newline_behavior: i32,
) -> String {
    if as_json {
        let mut object = JsonObject::new();
        for (key, value) in fields {
            let value = if uppercase {
                value.to_uppercase()
            } else {
                value.clone()
            };
            object.insert(key, Json::String(value));
        }
        return qt_json::to_compact(&Json::Object(object));
    }

    let mut xml = String::from("<templateData>");
    for (key, value) in fields {
        let mut value = xml_encode(&apply_newlines(value, newline_behavior));
        if uppercase {
            // As the original: the entities are uppercased with the text.
            value = value.to_uppercase();
        }
        xml += &format!(
            "<componentData id=\"{key}\"><data id=\"text\" value=\"{value}\"/></componentData>"
        );
    }
    xml += "</templateData>";
    xml
}

/// A template's `window.debugData` object body, as a JSON string the template
/// can parse. Written with double quotes it already is JSON; single quotes are
/// the other way templates write it. Empty when it is neither.
pub fn debug_data_as_json(object_text: &str) -> String {
    let document = match qt_json::parse(object_text.as_bytes()) {
        Ok(doc @ Json::Object(_)) => doc,
        _ => match qt_json::parse(object_text.replace('\'', "\"").as_bytes()) {
            Ok(doc @ Json::Object(_)) => doc,
            _ => return String::new(),
        },
    };
    qt_json::to_compact(&document)
}

/// A string as a JavaScript string literal, quotes and all, safe to put into a
/// script: every quote, backslash and line break escaped.
pub fn js_string(value: &str) -> String {
    let array = qt_json::to_compact(&Json::Array(vec![Json::String(value.to_string())]));
    let literal = &array[1..array.len() - 1]; // ["..."] -> "..."
                                              // JSON allows these two raw; a JavaScript string literal before ES2019
                                              // does not.
    literal
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// How a page designed at `design_width` x `design_height` fits a panel:
/// scaled to fit whole, keeping its shape, centred.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// Scale factor.
    pub scale: f64,
    /// Horizontal position.
    pub x: f64,
    /// Vertical position.
    pub y: f64,
}

impl Default for Fit {
    fn default() -> Self {
        Fit {
            scale: 1.0,
            x: 0.0,
            y: 0.0,
        }
    }
}

/// How a page designed at `design_width` x `design_height` fits a `panel_width` x `panel_height` panel.
pub fn fit(panel_width: i32, panel_height: i32, design_width: i32, design_height: i32) -> Fit {
    if panel_width <= 0 || panel_height <= 0 || design_width <= 0 || design_height <= 0 {
        return Fit::default();
    }
    let sx = panel_width as f64 / design_width as f64;
    let sy = panel_height as f64 / design_height as f64;
    let scale = if sx < sy { sx } else { sy };
    Fit {
        scale,
        x: (panel_width as f64 - design_width as f64 * scale) / 2.0,
        y: (panel_height as f64 - design_height as f64 * scale) / 2.0,
    }
}

/// The script that lays the page out at its design size and scales it into
/// the panel. A CSS transform rather than the view's zoom factor, which stops
/// at 25 %.
pub fn fit_script(f: &Fit, design_width: i32, design_height: i32) -> String {
    format!(
        concat!(
            "(function () {{",
            " var id = 'casparcg-preview-fit';",
            " var style = document.getElementById(id);",
            " if (!style) {{ style = document.createElement('style'); style.id = id;",
            "   (document.head || document.documentElement).appendChild(style); }}",
            " style.textContent = 'html {{ width: {}px; height: {}px; overflow: hidden;",
            " transform-origin: 0 0; transform: translate({}px, {}px) scale({}); }}",
            " body {{ overflow: hidden; }}';",
            "}})();"
        ),
        design_width,
        design_height,
        crate::qt_extra::fmt_f(f.x, 2),
        crate::qt_extra::fmt_f(f.y, 2),
        crate::qt_extra::fmt_f(f.scale, 5)
    )
}

#[cfg(test)]
mod tests;
