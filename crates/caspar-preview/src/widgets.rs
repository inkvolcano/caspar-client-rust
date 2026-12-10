//! Small pieces every panel here draws the same way.

use egui::{Color32, Rect, Response, Sense, Stroke, Ui, Vec2};

/// The 22 by 22 "≡" corner button with the panel's dropdown menu
/// (`menuButton` in each panel's `setupMenus`). The three bars are painted:
/// egui's built-in fonts have no U+2261.
pub fn panel_menu_button(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) -> Response {
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = Vec2::ZERO;
            ui.menu_button(egui::RichText::new("      ").size(14.0), add_contents)
                .response
                // The bars are painted, so the button has no text to read out.
                .accessible_name("Menu")
        })
        .inner;
    let rect = Rect::from_center_size(response.rect.center(), Vec2::splat(22.0));
    let colour = ui.visuals().text_color();
    for dy in [-4.0, 0.0, 4.0] {
        let y = rect.center().y + dy;
        ui.painter().line_segment(
            [
                egui::pos2(rect.center().x - 5.0, y),
                egui::pos2(rect.center().x + 5.0, y),
            ],
            Stroke::new(1.5, colour),
        );
    }
    response
}

/// A panel's header row: `row` on the left and the ≡ menu on the right.
/// Under a dock tab ([`caspar_widgets::in_tab`]) the ≡ goes to the tab bar's
/// corner instead, as the original's `setCornerWidget` puts it, and `row` is
/// drawn only when `row_in_tab` (Audio Levels' channel tabs are content; the
/// Preview and Live titles repeat the dock tab).
pub fn panel_header(
    ui: &mut Ui,
    row_in_tab: bool,
    row: impl FnOnce(&mut Ui),
    add_contents: impl FnOnce(&mut Ui),
) {
    let mut add = Some(add_contents);
    let in_corner = caspar_widgets::corner_menu(ui, |ui| {
        if let Some(add) = add.take() {
            add(ui);
        }
    })
    .is_some();
    if in_corner && !row_in_tab {
        return;
    }
    ui.horizontal(|ui| {
        row(ui);
        if let Some(add) = add.take() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                panel_menu_button(ui, add);
            });
        }
    });
}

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
