//! The visual sweep harness's hook (`tests/visual/sweep`, work item 372).
//!
//! The C++ client opens its dialogs, menus and popups as windows of their
//! own, which the harness finds with xdotool and crops out of the screen.
//! egui draws them inside the one window, so the harness cannot see where
//! they are. With `CASPAR_VISUAL_AREAS` naming a file, the window writes the
//! rectangles of its visible egui areas there (windows, modals, menus,
//! popups, tooltips; in physical pixels from the window's top left corner),
//! one per line, whenever they change. Without the variable this does
//! nothing and costs nothing: the C++ client has no such hook.

use std::path::PathBuf;

use eframe::egui;

/// The variable naming the file the areas are written to.
pub const AREAS_FILE_VAR: &str = "CASPAR_VISUAL_AREAS";

/// The hook, when the variable is set.
#[derive(Debug)]
pub struct VisualAreas {
    file: PathBuf,
    last: String,
}

impl VisualAreas {
    /// The hook, if [`AREAS_FILE_VAR`] is set.
    pub fn from_env() -> Option<Self> {
        let file = std::env::var_os(AREAS_FILE_VAR)?;
        Some(Self {
            file: PathBuf::from(file),
            last: String::new(),
        })
    }

    /// After a frame: write the visible areas when they changed.
    pub fn frame(&mut self, ctx: &egui::Context) {
        let text = describe(ctx);
        if text == self.last {
            return;
        }
        // Written beside and renamed, so the harness never reads half a file.
        let tmp = self.file.with_extension("tmp");
        if std::fs::write(&tmp, &text).is_ok() && std::fs::rename(&tmp, &self.file).is_ok() {
            self.last = text;
        }
    }
}

/// One line per visible area above the background, bottom to top within
/// each order: `<order> <x> <y> <width> <height> <id>`, physical pixels.
pub fn describe(ctx: &egui::Context) -> String {
    let ppp = ctx.pixels_per_point();
    let layers: Vec<(egui::LayerId, bool)> = ctx.memory(|memory| {
        let areas = memory.areas();
        areas
            .visible_layer_ids()
            .into_iter()
            .filter(|layer| layer.order != egui::Order::Background)
            .filter(|layer| areas.parent_layer(*layer).is_none())
            .map(|layer| (layer, areas.top_layer_id(layer.order) == Some(layer)))
            .collect()
    });
    let mut lines: Vec<(egui::Order, bool, String)> = layers
        .into_iter()
        .filter_map(|(layer, top)| {
            let rect = egui::AreaState::load(ctx, layer.id)?.rect();
            if !rect.is_positive() || !rect.is_finite() {
                return None;
            }
            Some((
                layer.order,
                top,
                format!(
                    "{:?} {} {} {} {} {:?}{}",
                    layer.order,
                    (rect.min.x * ppp).round() as i64,
                    (rect.min.y * ppp).round() as i64,
                    (rect.width() * ppp).round() as i64,
                    (rect.height() * ppp).round() as i64,
                    layer.id,
                    if top { " top" } else { "" },
                ),
            ))
        })
        .collect();
    // The set has no order of its own: sort by order, the top one last, then
    // by text, so the file only changes when the areas do.
    lines.sort();
    let mut out = String::new();
    for (_, _, line) in &lines {
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: ui/caspar-visual-areas-writes-dialog-rects
    #[test]
    fn describes_a_window_in_physical_pixels() {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(2.5);
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        let show = |ctx: &egui::Context| {
            egui::Window::new("Dialog")
                .fixed_pos(egui::pos2(10.0, 20.0))
                .fixed_size(egui::vec2(100.0, 50.0))
                .show(ctx, |ui| ui.label("x"));
        };
        for _ in 0..2 {
            let mut output = ctx.run_ui(input(), |ui| show(ui.ctx()));
            output.textures_delta.clear();
        }
        let text = describe(&ctx);
        let line = text
            .lines()
            .find(|l| l.starts_with("Middle"))
            .expect("the window is listed");
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(&words[1..3], &["25", "50"], "{line}");
        assert!(line.ends_with(" top"), "{line}");
        let width: i64 = words[3].parse().expect("a width");
        assert!(width >= 250, "{line}");
    }

    // difference: ui/caspar-visual-areas-writes-dialog-rects
    #[test]
    fn nothing_without_the_variable() {
        if std::env::var_os(AREAS_FILE_VAR).is_none() {
            assert!(VisualAreas::from_env().is_none());
        }
    }
}
