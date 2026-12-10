//! Small pieces every panel here draws the same way.

use egui::{Color32, Rect, Response, Sense, Ui, Vec2};

/// The "Expand" / "Collapse" entry every panel menu ends with. True when
/// it was picked.
pub fn expand_collapse_entry(ui: &mut Ui, collapsed: bool) -> bool {
    let picked = ui
        .button(if collapsed { "Expand" } else { "Collapse" })
        .clicked();
    if picked {
        ui.close();
    }
    picked
}

/// A checkable menu entry (`QAction::setCheckable`). True when it was picked.
pub fn check_entry(ui: &mut Ui, checked: bool, text: &str) -> bool {
    let mut value = checked;
    let picked = ui.checkbox(&mut value, text).clicked();
    if picked {
        ui.close();
    }
    picked
}

/// Reserve `size` and return its rectangle, sensing clicks.
pub fn area(ui: &mut Ui, size: Vec2, sense: Sense) -> (Rect, Response) {
    ui.allocate_exact_size(size, sense)
}

/// `StreamNotAvailableSmall.png`, the Live panel's picture while there is
/// no stream: drawn at its own size, centred in `rect` and cut to it
/// (`background-position: center; background-repeat: no-repeat`).
pub fn stream_not_available(ui: &Ui, rect: Rect) {
    const PNG: &[u8] = include_bytes!("../assets/StreamNotAvailableSmall.png");
    let id = egui::Id::unique("caspar_preview::stream_not_available");
    let texture = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(id));
    let texture = match texture {
        Some(texture) => texture,
        None => {
            let Ok(decoded) = image::load_from_memory_with_format(PNG, image::ImageFormat::Png)
            else {
                return;
            };
            let rgba = decoded.to_rgba8();
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                rgba.as_raw(),
            );
            let texture =
                ui.ctx()
                    .load_texture("stream-not-available", image, egui::TextureOptions::NEAREST);
            ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        }
    };
    // One image pixel to a point, as Qt draws a 1x background image.
    let size = texture.resolution_vec2();
    let target = Rect::from_center_size(rect.center(), size);
    // Whole pixels, as Qt places a background image.
    let target = Rect::from_min_size(target.min.round(), size);
    let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .image(texture.id(), target, uv, Color32::WHITE);
}

/// `rgb(r, g, b)`.
pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// CSS `rgba(r, g, b, a)` with `a` out of 255, as the original's style sheets
/// write it.
pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// A decoded picture drawn fitted into a rectangle over black, keeping its
/// shape. Holds the texture between frames.
#[derive(Default)]
pub struct VideoSurface {
    texture: Option<egui::TextureHandle>,
    size: Vec2,
}

impl VideoSurface {
    /// Put a new picture up.
    pub fn set_frame(&mut self, ctx: &egui::Context, frame: &crate::media::Frame, name: &str) {
        if frame.width == 0 || frame.height == 0 {
            return;
        }
        let image = frame.to_color_image();
        self.size = Vec2::new(frame.width as f32, frame.height as f32);
        match &mut self.texture {
            Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
            None => {
                self.texture = Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR))
            }
        }
    }

    /// Removes the picture.
    pub fn clear(&mut self) {
        self.texture = None;
    }

    /// Whether there is a picture.
    pub fn has_picture(&self) -> bool {
        self.texture.is_some()
    }

    /// Draws the picture in `rect`, letterboxed on black.
    pub fn paint(&self, ui: &Ui, rect: Rect) {
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(rect, 0.0, Color32::BLACK);
        if let Some(texture) = &self.texture {
            let target =
                crate::preview::content::image_rect(rect.size(), self.size, false, Vec2::ZERO)
                    .translate(rect.min.to_vec2());
            let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            painter.image(texture.id(), target, uv, Color32::WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    // difference: preview/transport-menu-glyphs-painted
    #[test]
    fn the_menu_glyph_is_painted_not_typed() {
        let ctx = egui::Context::default();
        let labels = vec!["Live".to_string()];
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            caspar_common::panel_tabs::TabBar::new(&labels, 0).show(ui, |_| {});
        });
        output.textures_delta.clear();
        let mut bars = 0;
        let mut glyphs = 0;
        for clipped in &output.shapes {
            match &clipped.shape {
                // The bars are painted as runs of one row each (#386 reads
                // their coverage off the C++ pictures).
                egui::Shape::Rect(r) if r.rect.width() <= 7.0 && r.rect.height() == 1.0 => {
                    bars += 1
                }
                egui::Shape::Text(text) if text.galley.text().contains('\u{2261}') => glyphs += 1,
                _ => {}
            }
        }
        assert!(bars >= 3, "painted bars, found {bars}");
        assert_eq!(
            glyphs, 0,
            "no \u{2261} character for a font that may not have it"
        );
    }
}
