//! The original's control images as egui textures, made once per context.

use egui::{Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

use crate::image_data;

/// One of the style sheets' images.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Image {
    /// `*::up-arrow`.
    ArrowUp,
    /// `*::up-arrow:disabled`, `:off`.
    ArrowUpDisabled,
    /// `*::down-arrow`.
    ArrowDown,
    /// `*::down-arrow:disabled`, `:off`.
    ArrowDownDisabled,
    /// `*::indicator:checked`.
    CheckboxChecked,
}

impl Image {
    fn data(self) -> ([usize; 2], &'static [u8]) {
        match self {
            Image::ArrowUp => (image_data::ARROW_UP.0, &image_data::ARROW_UP.1),
            Image::ArrowUpDisabled => (
                image_data::ARROW_UP_DISABLED.0,
                &image_data::ARROW_UP_DISABLED.1,
            ),
            Image::ArrowDown => (image_data::ARROW_DOWN.0, &image_data::ARROW_DOWN.1),
            Image::ArrowDownDisabled => (
                image_data::ARROW_DOWN_DISABLED.0,
                &image_data::ARROW_DOWN_DISABLED.1,
            ),
            Image::CheckboxChecked => (
                image_data::CHECKBOX_CHECKED.0,
                &image_data::CHECKBOX_CHECKED.1,
            ),
        }
    }

    /// Its size in pixels.
    pub(crate) fn size(self) -> Vec2 {
        let ([w, h], _) = self.data();
        Vec2::new(w as f32, h as f32)
    }

    fn texture(self, ctx: &egui::Context) -> TextureHandle {
        let id = egui::Id::unique(("caspar-widgets/image", self));
        if let Some(handle) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
            return handle;
        }
        let (size, rgba) = self.data();
        let image = ColorImage::from_rgba_unmultiplied(size, rgba);
        let handle = ctx.load_texture(
            format!("caspar-widgets/{self:?}"),
            image,
            TextureOptions::NEAREST,
        );
        ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
        handle
    }

    /// Draws the image at its own size, centred on `centre` and snapped to
    /// whole pixels as Qt draws it, tinted with `tint` (white: as it is).
    pub(crate) fn paint_centred(self, painter: &Painter, centre: Pos2, tint: Color32) {
        let size = self.size();
        let min = crate::style::snap(painter.pixels_per_point(), centre - size / 2.0);
        self.paint_at(painter, min, tint);
    }

    /// Draws the image with its top left corner at `min`.
    pub(crate) fn paint_at(self, painter: &Painter, min: Pos2, tint: Color32) {
        let texture = self.texture(painter.ctx());
        painter.image(
            texture.id(),
            Rect::from_min_size(min, self.size()),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            tint,
        );
    }
}
