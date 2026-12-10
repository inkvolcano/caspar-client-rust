//! `src/Widgets/HoverNote`: an item's reference picture and operator note on
//! a Simple Mode key or a Shotbox row. Hovering shows them, and a small mark
//! in the corner says there is something to hover.
//!
//! egui draws every frame from the item's current values, so there is nothing
//! to keep in step when the note or picture changes.

use caspar_common::tool_tip::QtToolTip;
use egui::{Color32, RichText};

use crate::style::rgba;
use caspar_common::reference_image::mark_glyphs;

/// What an item offers to hover.
pub trait HoverSource {
    /// The reference picture as a `data:image/...` URI, empty for none.
    fn reference_image(&self) -> &str;
    /// The item's note, empty for none.
    fn note(&self) -> &str;
}

/// The picture, decoded by the host for display.
pub type Picture = Option<egui::TextureId>;

/// Adds the hover and the corner mark to a key or row.
///
/// `hint` is what the host's hover said before ("Drag to reorder"); it is kept
/// beneath. The mark sits at `mark_at` in the host's rect; a negative x is
/// measured from the right edge.
pub fn attach(
    ui: &egui::Ui,
    response: egui::Response,
    source: &dyn HoverSource,
    picture: Picture,
    hint: &str,
    mark_at: egui::Vec2,
    with_mark: bool,
) -> egui::Response {
    let image = source.reference_image();
    let note = source.note().trim();
    let has_picture = image.starts_with("data:image/") && picture.is_some();

    if with_mark {
        let glyphs = mark_glyphs(image, source.note());
        if !glyphs.is_empty() {
            let rect = response.rect;
            let count = glyphs.chars().count() as f32;
            let size = egui::vec2(count * 12.0 + 4.0, 14.0);
            let x = if mark_at.x < 0.0 {
                rect.right() + mark_at.x - size.x
            } else {
                rect.left() + mark_at.x
            };
            let mark = egui::Rect::from_min_size(egui::pos2(x, rect.top() + mark_at.y), size);
            ui.painter().rect_filled(mark, 3.0, rgba(0, 0, 0, 110));
            for (i, c) in glyphs.chars().enumerate() {
                if let Some(icon) = crate::icons::Icon::for_glyph(c) {
                    let cell = egui::Rect::from_min_size(
                        mark.min + egui::vec2(2.0 + i as f32 * 12.0, 1.0),
                        egui::vec2(12.0, 12.0),
                    );
                    crate::icons::paint(ui.painter(), cell, icon, Color32::WHITE);
                }
            }
        }
    }

    if !has_picture && note.is_empty() {
        return if hint.is_empty() {
            response
        } else {
            response.qt_tooltip(hint)
        };
    }

    let qt_text = caspar_common::reference_image::hover_with_hint(image, note, hint);
    response.qt_tooltip_ui(&qt_text, |ui| {
        ui.set_max_width(384.0);
        if let (true, Some(texture)) = (has_picture, picture) {
            ui.add(egui::Image::new((texture, egui::vec2(320.0, 180.0))).max_width(384.0));
        }
        if !note.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Note:").strong());
                ui.label(note);
            });
        }
        if !hint.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(hint).color(Color32::from_rgb(0x9a, 0xa0, 0xa6)));
        }
    })
}
