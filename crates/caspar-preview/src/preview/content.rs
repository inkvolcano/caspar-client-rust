//! `Widgets/PreviewContentWidget`: the picture, fitted into the panel, with
//! the 150 % zoom on double-click, the audio meters drawn over the picture and
//! the placeholder that says why an empty box is empty.

use crate::services::audio_level_track::AudioLevelTrack;

const DB_MIN: f64 = AudioLevelTrack::DB_MIN;
use crate::media::Frame;
use crate::widgets::{rgb, rgba};
use egui::{
    Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2,
};
use std::sync::Arc;

/// Where the picture is drawn in a widget of `widget` size (`paintEvent`).
/// Coordinates are relative to the widget's top left.
pub fn image_rect(widget: Vec2, image: Vec2, zoomed: bool, pan: Vec2) -> Rect {
    let widget_w = f64::from(widget.x);
    let widget_h = f64::from(widget.y);
    let image_w = f64::from(image.x);
    let image_h = f64::from(image.y);

    let fit_scale = (widget_w / image_w).min(widget_h / image_h);
    let scale = if zoomed { fit_scale * 1.5 } else { fit_scale };
    let scaled_w = image_w * scale;
    let scaled_h = image_h * scale;

    let mut x = (widget_w - scaled_w) / 2.0;
    let mut y = (widget_h - scaled_h) / 2.0;
    if zoomed {
        x += f64::from(pan.x);
        y += f64::from(pan.y);
        // Clamp so the image can't be dragged completely off-screen.
        let overflow_x = (scaled_w - widget_w).max(0.0);
        let overflow_y = (scaled_h - widget_h).max(0.0);
        x = q_bound(
            -overflow_x / 2.0 - scaled_w / 4.0,
            x,
            overflow_x / 2.0 + scaled_w / 4.0,
        );
        y = q_bound(
            -overflow_y / 2.0 - scaled_h / 4.0,
            y,
            overflow_y / 2.0 + scaled_h / 4.0,
        );
    }
    Rect::from_min_size(
        Pos2::new(x as f32, y as f32),
        Vec2::new(scaled_w as f32, scaled_h as f32),
    )
}

/// `qBound(min, value, max)`.
fn q_bound(min: f64, value: f64, max: f64) -> f64 {
    value.min(max).max(min)
}

/// Where the meters go inside the drawn frame.
#[derive(Debug, Clone, PartialEq)]
pub struct MeterLayout {
    /// The dark backing behind the meters.
    pub backing: Rect,
    /// One bar's width.
    pub bar_width: f32,
    /// The space between bars.
    pub gap: f32,
    /// The first bar's left edge.
    pub left: f32,
    /// The bars' top.
    pub top: f32,
    /// The bars' bottom.
    pub bottom: f32,
    /// The bars' height.
    pub height: f32,
}

impl MeterLayout {
    /// The unlit track of a channel's bar.
    pub fn track(&self, channel: usize) -> Rect {
        let x = self.left + channel as f32 * (self.bar_width + self.gap);
        Rect::from_min_max(
            Pos2::new(x, self.top),
            Pos2::new(x + self.bar_width, self.bottom),
        )
    }

    /// The lit part of a channel's bar at `db`, if any of it is lit.
    pub fn lit(&self, channel: usize, db: f64) -> Option<Rect> {
        let fraction = meter_fraction(db);
        if fraction <= 0.0 {
            return None;
        }
        let track = self.track(channel);
        let lit_height = self.height * fraction as f32;
        Some(Rect::from_min_max(
            Pos2::new(track.left(), self.bottom - lit_height),
            track.right_bottom(),
        ))
    }
}

/// How much of a bar is lit: the same floor as the server meters.
pub fn meter_fraction(db: f64) -> f64 {
    q_bound(0.0, (db - DB_MIN) / (0.0 - DB_MIN), 1.0)
}

/// Green until it is worth noticing, amber approaching the ceiling, red at the
/// top.
pub fn meter_colour(db: f64) -> Color32 {
    if db > -3.0 {
        rgb(0xee, 0x00, 0x00)
    } else if db > -12.0 {
        rgb(0xdd, 0x99, 0x00)
    } else {
        rgb(0x00, 0xcc, 0x00)
    }
}

/// `paintAudioMeters`: sized from the frame, bottom right. `None` when the
/// frame is too small to hold them.
pub fn meter_layout(frame: Rect, channels: usize) -> Option<MeterLayout> {
    if channels == 0 {
        return None;
    }
    let frame_w = f64::from(frame.width());
    let frame_h = f64::from(frame.height());
    let bar_width = q_bound(3.0, frame_w * 0.012, 9.0);
    let gap = (bar_width * 0.35).max(1.0);
    let inset = (bar_width * 0.8).max(4.0);
    let total_width = channels as f64 * bar_width + (channels as f64 - 1.0) * gap;
    let height = (frame_h * 0.42).max(24.0);

    let left = f64::from(frame.right()) - inset - total_width;
    let bottom = f64::from(frame.bottom()) - inset;
    let top = bottom - height;
    if left < f64::from(frame.left()) || top < f64::from(frame.top()) {
        return None;
    }
    let backing = Rect::from_min_size(
        Pos2::new((left - gap) as f32, (top - gap) as f32),
        Vec2::new(
            (total_width + gap * 2.0) as f32,
            (height + gap * 2.0) as f32,
        ),
    );
    Some(MeterLayout {
        backing,
        bar_width: bar_width as f32,
        gap: gap as f32,
        left: left as f32,
        top: top as f32,
        bottom: bottom as f32,
        height: height as f32,
    })
}

#[derive(Default)]
/// What the Preview panel shows: a picture or a placeholder, with audio meters.
pub struct PreviewContent {
    image: Option<Arc<Frame>>,
    texture: Option<TextureHandle>,
    texture_stale: bool,
    audio_levels: Vec<f64>,
    placeholder: String,
    zoomed: bool,
    pan: Vec2,
}

impl PreviewContent {
    /// Nothing shown.
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows `image`.
    pub fn set_image(&mut self, image: Arc<Frame>) {
        self.image = Some(image);
        self.texture_stale = true;
    }

    /// Clears the picture and the zoom.
    pub fn clear_content(&mut self) {
        self.image = None;
        self.texture = None;
        self.zoomed = false;
        self.pan = Vec2::ZERO;
    }

    /// The picture shown.
    pub fn image(&self) -> Option<&Arc<Frame>> {
        self.image.as_ref()
    }

    /// Whether the picture is zoomed to fill.
    pub fn is_zoomed(&self) -> bool {
        self.zoomed
    }

    /// One bar per channel, in dBFS.
    pub fn set_audio_levels(&mut self, dbfs: &[f64]) {
        if self.audio_levels != dbfs {
            self.audio_levels = dbfs.to_vec();
        }
    }

    /// Removes the meters.
    pub fn clear_audio_levels(&mut self) {
        self.audio_levels.clear();
    }

    /// The meters' levels in dBFS.
    pub fn audio_levels(&self) -> &[f64] {
        &self.audio_levels
    }

    /// Sets the text shown when there is no picture.
    pub fn set_placeholder(&mut self, text: &str) {
        if self.placeholder != text {
            self.placeholder = text.to_string();
        }
    }

    /// The text shown when there is no picture.
    pub fn placeholder(&self) -> &str {
        &self.placeholder
    }

    /// `mouseDoubleClickEvent`.
    pub fn toggle_zoom(&mut self) {
        self.zoomed = !self.zoomed;
        self.pan = Vec2::ZERO;
    }

    /// Draw into everything `ui` has left. True when it was double-clicked.
    pub fn ui(&mut self, ui: &mut Ui) -> bool {
        let size = ui.available_size().max(Vec2::splat(1.0));
        // Not a Tab stop, as the original's picture was not.
        let (rect, response) = ui.allocate_exact_size(size, Sense::CLICK | Sense::DRAG);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, "Preview picture")
        });

        let double_clicked = response.double_clicked();
        if double_clicked {
            self.toggle_zoom();
        }
        if self.zoomed {
            if response.dragged_by(egui::PointerButton::Primary) {
                self.pan += response.drag_delta();
                caspar_common::cursor::QtCursor::ClosedHand.set(ui.ctx());
            } else if response.hovered() {
                caspar_common::cursor::QtCursor::OpenHand.set(ui.ctx());
            }
        }
        if !ui.is_rect_visible(rect) {
            return double_clicked;
        }

        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(rect, 0.0, Color32::BLACK);

        let Some(image) = self.image.clone() else {
            if !self.placeholder.is_empty() {
                let mut job = egui::text::LayoutJob::simple(
                    self.placeholder.clone(),
                    FontId::proportional(11.0),
                    rgb(150, 150, 150),
                    (rect.width() - 24.0).max(1.0),
                );
                job.halign = egui::Align::Center;
                let galley = painter.layout_job(job);
                let pos = Pos2::new(rect.center().x, rect.center().y - galley.size().y / 2.0);
                painter.galley(pos, galley, rgb(150, 150, 150));
            }
            return double_clicked;
        };
        if image.width == 0 || image.height == 0 {
            return double_clicked;
        }

        if self.texture.is_none() || self.texture_stale {
            let colour_image = image.to_color_image();
            match &mut self.texture {
                Some(texture) => texture.set(colour_image, egui::TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ui.ctx().load_texture(
                        "caspar-preview-content",
                        colour_image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
            self.texture_stale = false;
        }

        let target = image_rect(
            rect.size(),
            Vec2::new(image.width as f32, image.height as f32),
            self.zoomed,
            self.pan,
        )
        .translate(rect.min.to_vec2());
        if let Some(texture) = &self.texture {
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            painter.image(texture.id(), target, uv, Color32::WHITE);
        }

        // Clipped to the widget, because a zoomed picture reaches past its
        // edges and the meters belong to the panel, not to the picture.
        if let Some(layout) = meter_layout(target.intersect(rect), self.audio_levels.len()) {
            painter.rect_filled(layout.backing, 2.0, rgba(0, 0, 0, 110));
            for (channel, db) in self.audio_levels.iter().enumerate() {
                painter.rect_filled(layout.track(channel), 0.0, rgba(255, 255, 255, 28));
                if let Some(lit) = layout.lit(channel, *db) {
                    painter.rect_filled(lit, 0.0, meter_colour(*db));
                }
            }
        }

        if self.zoomed {
            let tint = rgba(80, 160, 255, 180);
            painter.rect_stroke(
                rect.shrink(1.0),
                0.0,
                Stroke::new(2.0, tint),
                StrokeKind::Middle,
            );

            let font = FontId::proportional(11.0);
            let galley = painter.layout_no_wrap("150%".to_string(), font, rgb(80, 160, 255));
            let badge_size = Vec2::new(galley.size().x + 8.0, galley.size().y + 4.0);
            let badge = Rect::from_min_size(
                Pos2::new(rect.right() - badge_size.x - 4.0, rect.top() + 4.0),
                badge_size,
            );
            painter.rect_filled(badge, 3.0, rgba(0, 0, 0, 160));
            painter.text(
                badge.center(),
                Align2::CENTER_CENTER,
                "150%",
                FontId::proportional(11.0),
                rgb(80, 160, 255),
            );
        }
        double_clicked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_fitted_whole_and_centred() {
        let rect = image_rect(
            Vec2::new(400.0, 300.0),
            Vec2::new(1920.0, 1080.0),
            false,
            Vec2::ZERO,
        );
        assert_eq!(rect.width(), 400.0);
        assert_eq!(rect.height(), 225.0);
        assert_eq!(rect.left(), 0.0);
        assert_eq!(rect.top(), 37.5);

        // Pan is ignored when not zoomed.
        assert_eq!(
            image_rect(
                Vec2::new(400.0, 300.0),
                Vec2::new(1920.0, 1080.0),
                false,
                Vec2::new(50.0, 50.0)
            ),
            rect
        );
    }

    #[test]
    fn zoom_is_150_percent_and_panning_is_clamped() {
        let widget = Vec2::new(400.0, 225.0);
        let image = Vec2::new(1920.0, 1080.0);
        let zoomed = image_rect(widget, image, true, Vec2::ZERO);
        assert_eq!(zoomed.width(), 600.0);
        assert_eq!(zoomed.left(), -100.0);

        // overflow 200, so x is held within -100 - 150 .. 100 + 150.
        let far = image_rect(widget, image, true, Vec2::new(10_000.0, -10_000.0));
        assert_eq!(far.left(), 250.0);
        assert_eq!(far.top(), -(112.5 / 2.0) - 337.5 / 4.0);
    }

    #[test]
    fn meters_sit_bottom_right_and_scale_with_the_frame() {
        let frame = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 225.0));
        let layout = meter_layout(frame, 2).unwrap();
        assert!((layout.bar_width - 4.8).abs() < 1e-4);
        assert!((layout.gap - 1.68).abs() < 1e-4);
        assert!((layout.height - 94.5).abs() < 1e-4);
        assert!((layout.bottom - 221.0).abs() < 1e-4);
        assert!((layout.left - (400.0 - 4.0 - (2.0 * 4.8 + 1.68))).abs() < 1e-3);

        // Clamped bar widths at both ends.
        assert_eq!(
            meter_layout(Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 100.0)), 1)
                .unwrap()
                .bar_width,
            3.0
        );
        assert_eq!(
            meter_layout(
                Rect::from_min_size(Pos2::ZERO, Vec2::new(2000.0, 1000.0)),
                1
            )
            .unwrap()
            .bar_width,
            9.0
        );

        // Too small to hold them: nothing drawn.
        assert!(meter_layout(Rect::from_min_size(Pos2::ZERO, Vec2::new(30.0, 20.0)), 8).is_none());
        assert!(meter_layout(frame, 0).is_none());
    }

    #[test]
    fn meter_bars_use_the_server_meters_floor_and_thresholds() {
        assert_eq!(meter_fraction(-61.0), 0.0);
        assert_eq!(meter_fraction(0.0), 1.0);
        assert_eq!(meter_fraction(6.0), 1.0);
        assert!((meter_fraction(-30.5) - 0.5).abs() < 1e-12);
        assert_eq!(meter_colour(-20.0), rgb(0x00, 0xcc, 0x00));
        assert_eq!(meter_colour(-12.0), rgb(0x00, 0xcc, 0x00));
        assert_eq!(meter_colour(-11.9), rgb(0xdd, 0x99, 0x00));
        assert_eq!(meter_colour(-3.0), rgb(0xdd, 0x99, 0x00));
        assert_eq!(meter_colour(-2.9), rgb(0xee, 0x00, 0x00));

        let layout =
            meter_layout(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 225.0)), 2).unwrap();
        assert!(layout.lit(0, -61.0).is_none());
        let half = layout.lit(1, -30.5).unwrap();
        assert!((half.height() - layout.height / 2.0).abs() < 1e-3);
        assert_eq!(half.bottom(), layout.bottom);
    }

    #[test]
    fn clearing_the_content_drops_the_zoom() {
        let mut content = PreviewContent::new();
        content.set_image(Arc::new(Frame {
            width: 2,
            height: 2,
            rgba: vec![0; 16],
        }));
        content.toggle_zoom();
        assert!(content.is_zoomed());
        content.clear_content();
        assert!(!content.is_zoomed());
        assert!(content.image().is_none());
    }
}
