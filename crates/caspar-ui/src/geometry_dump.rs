//! `CASPAR_GEOMETRY_DUMP=<file>`: every widget the window drew this frame,
//! with its AccessKit role, its text and its rectangle, written as JSON for
//! the widget geometry differential against the C++ window
//! (`tools/visual/geometry`, item 407). The C++ side is the same list read
//! from `QApplication::allWidgets` by a preloaded library.
//!
//! Rectangles are in points (Qt's device-independent pixels), relative to
//! the window's inside, as Qt's `mapTo(window, ...)` gives them. The file is
//! rewritten each frame the list changes, so the harness reads it once the
//! window has settled. Nothing is written without the variable.

use eframe::egui;
use egui::accesskit::Role;
use std::sync::OnceLock;

fn target() -> Option<&'static str> {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    PATH.get_or_init(|| std::env::var("CASPAR_GEOMETRY_DUMP").ok())
        .as_deref()
}

/// Turns AccessKit on when a dump was asked for (it is otherwise on only
/// while a screen reader is listening), so the widgets carry their roles
/// and text. Call every frame before drawing.
pub fn enable_if_asked(ctx: &egui::Context) {
    if target().is_some() {
        ctx.enable_accesskit();
    }
}

/// One widget of the dump.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The AccessKit role, as its `Debug` name ("Button", "Label", "Tab").
    pub role: String,
    /// The widget's label, else its value; trimmed.
    pub text: String,
    /// Where it is, in points from the window's inside top-left.
    pub rect: egui::Rect,
}

/// The widgets drawn so far this frame that have an AccessKit node, are not
/// hidden and are (at least partly) inside their clip and the window, in
/// drawing order.
pub fn collect(ctx: &egui::Context) -> Vec<Entry> {
    let window = ctx.content_rect();
    let origin = window.min;
    ctx.viewport(|v| {
        let pass = &v.this_pass;
        let Some(state) = pass.accesskit_state.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for layer in pass.widgets.layer_ids() {
            for w in pass.widgets.get_layer(layer) {
                let Some(node) = state.nodes.get(&w.id) else {
                    continue;
                };
                // Scrolled out of its view (interact_rect is the part left
                // after clipping) or outside the window: not shown.
                if node.is_hidden()
                    || node.role() == Role::Window
                    || !w.rect.is_positive()
                    || !w.interact_rect.is_positive()
                    || !w.interact_rect.intersects(window)
                {
                    continue;
                }
                let text = node
                    .label()
                    .or_else(|| node.value())
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                out.push(Entry {
                    role: format!("{:?}", node.role()),
                    text,
                    rect: w.rect.translate(-origin.to_vec2()),
                });
            }
        }
        out
    })
}

/// The dump as JSON: `{"scale": f, "size": [w, h], "widgets": [{"role",
/// "text", "rect": [x, y, w, h]}]}`.
pub fn to_json(scale: f32, size: egui::Vec2, entries: &[Entry]) -> String {
    let mut s = format!(
        "{{\"client\":\"rust\",\"scale\":{scale},\"size\":[{},{}],\"widgets\":[",
        size.x, size.y
    );
    for (i, e) in entries.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            "\n{{\"role\":{},\"text\":{},\"rect\":[{},{},{},{}]}}",
            quote(&e.role),
            quote(&e.text),
            e.rect.min.x,
            e.rect.min.y,
            e.rect.width(),
            e.rect.height()
        ));
    }
    s.push_str("\n]}\n");
    s
}

fn quote(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 2);
    s.push('"');
    for c in text.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            c if (c as u32) < 0x20 => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// Writes the dump when one was asked for and it changed since the last
/// write. Call at the end of the frame, after every panel, menu and dialog
/// has drawn.
pub fn write_if_asked(ctx: &egui::Context) {
    let Some(path) = target() else {
        return;
    };
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let json = to_json(
        ctx.pixels_per_point(),
        ctx.content_rect().size(),
        &collect(ctx),
    );
    let Ok(mut last) = LAST.lock() else {
        return;
    };
    if *last != json {
        // Written beside and renamed, so the harness never reads half a file.
        let tmp = format!("{path}.tmp");
        if std::fs::write(&tmp, &json).is_ok() && std::fs::rename(&tmp, path).is_ok() {
            *last = json;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escapes_text_and_lists_rects() {
        let json = to_json(
            2.5,
            egui::vec2(1460.0, 950.0),
            &[Entry {
                role: "Button".into(),
                text: "Say \"hi\"\\\n".into(),
                rect: egui::Rect::from_min_size(egui::pos2(1.0, 2.0), egui::vec2(3.0, 4.0)),
            }],
        );
        assert_eq!(
            json,
            "{\"client\":\"rust\",\"scale\":2.5,\"size\":[1460,950],\"widgets\":[\n\
             {\"role\":\"Button\",\"text\":\"Say \\\"hi\\\"\\\\\\u000a\",\"rect\":[1,2,3,4]}\n]}\n"
        );
    }

    #[test]
    fn collect_lists_labelled_widgets_relative_to_the_window() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut seen = Vec::new();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                ..Default::default()
            },
            |ui| {
                let _ = ui.button("Play");
                seen = collect(ui.ctx());
            },
        );
        out.textures_delta.clear();
        let play = seen.iter().find(|e| e.text == "Play").expect("Play listed");
        assert_eq!(play.role, "Button");
        assert!(play.rect.min.x >= 0.0 && play.rect.width() > 0.0);
    }
}
