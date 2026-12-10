//! Widget geometry of each dialog window, for the C++ vs Rust geometry
//! differential (`tools/visual/geometry/dialogs`, item 408).
//!
//! When `CASPAR_GEOMETRY_DUMP` names a folder, every [`crate::os_window::OsWindow`]
//! writes the rect of each widget in its window (from the AccessKit tree
//! egui builds: role, text and bounds) to `<folder>/<scene>.jsonl` every
//! pass, where `<scene>` is what the harness set with [`set_scene`], or the
//! window's title. The C++ half writes the same lines from the `QWidget`
//! tree (`tools/visual/geometry/dialogs/qt_geometry.h`), and `compare.py`
//! matches the two by kind and text.
//!
//! Nothing happens without the variable: the hook is one cached lookup.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use egui::accesskit::{Node, Role};
use egui::Context;

/// The environment variable naming the folder the dumps go to.
pub const ENV: &str = "CASPAR_GEOMETRY_DUMP";

static SCENE: Mutex<Option<String>> = Mutex::new(None);

fn folder() -> Option<&'static PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| std::env::var_os(ENV).map(PathBuf::from))
        .as_ref()
}

/// Whether dumps are being written (the variable is set).
pub fn enabled() -> bool {
    folder().is_some()
}

/// Names the dumps that follow (the harness's scene, e.g. `settings-general`);
/// `None` names them after the window's title again.
pub fn set_scene(scene: Option<&str>) {
    if let Ok(mut s) = SCENE.lock() {
        *s = scene.map(str::to_owned);
    }
}

/// The kind `compare.py` matches on, from an AccessKit role.
pub fn kind(role: Role) -> &'static str {
    match role {
        Role::Button | Role::DefaultButton | Role::Link => "button",
        Role::CheckBox | Role::Switch => "check",
        Role::RadioButton => "radio",
        Role::Label => "label",
        Role::TextInput
        | Role::MultilineTextInput
        | Role::SearchInput
        | Role::PasswordInput
        | Role::SpinButton => "input",
        Role::ComboBox => "combo",
        Role::Tab => "tab",
        Role::TabList => "tabbar",
        Role::List | Role::ListBox | Role::Tree | Role::Table | Role::Grid => "list",
        Role::ListItem | Role::ListBoxOption | Role::TreeItem | Role::Row => "row",
        Role::Slider => "slider",
        Role::ProgressIndicator => "progress",
        Role::Image => "image",
        Role::ScrollBar => "scrollbar",
        _ => "other",
    }
}

fn json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn squeeze(text: Option<&str>) -> String {
    text.unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the widget shows: a label's text, a button's, a field's value.
fn text_of(node: &Node) -> String {
    match kind(node.role()) {
        "label" => squeeze(node.value().or(node.label())),
        "input" | "combo" => squeeze(node.value()),
        _ => squeeze(node.label().or(node.value())),
    }
}

/// The name a field is known by: its own accessible name (Qt: the label of
/// a form row, or a buddy label).
fn name_of(node: &Node) -> String {
    match kind(node.role()) {
        "input" | "combo" | "slider" => squeeze(node.label()),
        _ => String::new(),
    }
}

/// Writes the current viewport's widgets as the dialog `title`. Called by
/// [`crate::os_window::OsWindow`] after the contents are drawn.
pub fn record(ctx: &Context, title: &str) {
    let Some(folder) = folder() else { return };
    ctx.enable_accesskit();
    crate::accessible::name_from_neighbours(ctx);
    let size = ctx.content_rect().size();
    let lines = ctx.viewport(|v| {
        let pass = &v.this_pass;
        let state = pass.accesskit_state.as_ref()?;
        let nodes = &state.nodes;
        let by_ak: std::collections::HashMap<_, _> =
            nodes.iter().map(|(id, n)| (id.accesskit_id(), n)).collect();
        let mut lines = vec![format!(
            "{{\"dialog\":{},\"w\":{},\"h\":{}}}",
            json(title),
            size.x,
            size.y
        )];
        for layer in pass.widgets.layer_ids() {
            for w in pass.widgets.get_layer(layer) {
                let Some(node) = nodes.get(&w.id) else {
                    continue;
                };
                if node.bounds().is_none() {
                    continue;
                }
                // What shows: a widget in a scroll area is cut to its view,
                // as Qt's dump cuts a child to its parents.
                let r = w.rect.intersect(w.interact_rect);
                if !r.is_positive() || r.width() < 0.5 || r.height() < 0.5 {
                    continue;
                }
                let b = egui::accesskit::Rect {
                    x0: r.min.x.into(),
                    y0: r.min.y.into(),
                    x1: r.max.x.into(),
                    y1: r.max.y.into(),
                };
                let named_by = node
                    .labelled_by()
                    .iter()
                    .filter_map(|id| by_ak.get(id).map(|n| text_of(n)))
                    .next()
                    .unwrap_or_else(|| name_of(node));
                lines.push(format!(
                    "{{\"kind\":\"{}\",\"cls\":\"{:?}\",\"text\":{},\"for\":{},\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}}",
                    kind(node.role()),
                    node.role(),
                    json(&text_of(node)),
                    json(&named_by),
                    b.x0,
                    b.y0,
                    b.x1 - b.x0,
                    b.y1 - b.y0,
                ));
            }
        }
        Some(lines)
    });
    let Some(lines) = lines else { return };
    let scene = SCENE
        .lock()
        .ok()
        .and_then(|s| s.clone())
        .unwrap_or_else(|| title.to_owned());
    let name: String = scene
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let _ = std::fs::create_dir_all(folder);
    let _ = std::fs::write(
        folder.join(format!("{name}.jsonl")),
        lines.join("\n") + "\n",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escapes_quotes_and_controls() {
        assert_eq!(json("a\"b\\c\nd\u{1}"), "\"a\\\"b\\\\c\\nd\\u0001\"");
    }

    #[test]
    fn kinds_match_the_qt_side() {
        assert_eq!(kind(Role::Button), "button");
        assert_eq!(kind(Role::SpinButton), "input");
        assert_eq!(kind(Role::Label), "label");
        assert_eq!(kind(Role::Window), "other");
    }
}
