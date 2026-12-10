//! Drawing the NDI panel with egui: the ≡ menu, the 16:9 grid of viewers,
//! each viewer's overlay and context menu, and the notice shown when NDI is
//! off or missing.

use std::time::{Duration, Instant};

use caspar_ndi::{NdiSourceInfo, TransformationMode, VideoFrame};
use egui::{Color32, CornerRadius, FontId, Rect, RichText, Sense, TextureOptions, Ui, Vec2};

use caspar_common::panel_tabs::TabBar;

use crate::backend::NdiBackend;
use crate::config::{self, keys, ConfigStore, GRID_SPACING};
use crate::panel::{NdiPanel, Notice, PanelRequests, PANEL_ID};
use crate::viewer::{NdiViewer, NO_SOURCES_FOUND};

/// The style sheet's `rgba(r, g, b, a)`.
const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

/// `color: #ccc` in the notice.
const NOTICE_TEXT: Color32 = Color32::from_rgb(0xcc, 0xcc, 0xcc);
/// The link's `color: #6af`.
const NOTICE_LINK: Color32 = Color32::from_rgb(0x66, 0xaa, 0xff);
const OVERLAY_BG: Color32 = rgba(0, 0, 0, 160);
const OVERLAY_TEXT: Color32 = rgba(200, 200, 200, 255);
const OVERLAY_LOST_BG: Color32 = rgba(180, 0, 0, 200);
const OVERLAY_LOST_TEXT: Color32 = rgba(255, 255, 255, 255);
/// `setFixedHeight(18)`, `padding: 2px 6px`, `font-size: 10px`, 4 px from the corner.
const OVERLAY_HEIGHT: f32 = 18.0;
const OVERLAY_PAD_X: f32 = 6.0;
const OVERLAY_FONT: f32 = 10.0;
const OVERLAY_MARGIN: f32 = 4.0;

/// While a receiver runs, the panel redraws this often to pick up frames.
const FRAME_POLL: Duration = Duration::from_millis(15);

/// Something a menu asked for, applied after drawing.
enum Action {
    OutputCount(i32),
    Layout(i32, i32),
    MuteAll,
    UnmuteAll,
    Quality(&'static str, String),
    ToggleCollapsed,
    Connect(usize, NdiSourceInfo),
    Disconnect(usize),
    Mute(usize, bool),
}

/// The panel with what drawing it needs: one texture per viewer.
pub struct NdiPanelView {
    panel: NdiPanel,
    textures: Vec<Option<(u64, egui::TextureHandle, TransformationMode)>>,
    areas: Vec<(i32, i32)>,
}

impl NdiPanelView {
    /// See [`NdiPanel::new`].
    pub fn new(backend: Box<dyn NdiBackend>, safe_start: bool, config: &dyn ConfigStore) -> Self {
        Self {
            panel: NdiPanel::new(backend, safe_start, config),
            textures: Vec::new(),
            areas: Vec::new(),
        }
    }

    /// The panel's state.
    pub fn panel(&self) -> &NdiPanel {
        &self.panel
    }

    /// The panel's state, to change.
    pub fn panel_mut(&mut self) -> &mut NdiPanel {
        &mut self.panel
    }

    /// Draw the panel. The first call starts NDI (the C++ does on the first
    /// `showEvent`), so a panel the layout never shows never loads it.
    ///
    /// The ≡ menu starts with the Size Mode / Anchor / Move / Span entries
    /// every panel shares (`PanelHelper::addMoveActions`,
    /// [`caspar_common::panel_layout_menu`]) when the window provides them.
    pub fn ui(&mut self, ui: &mut Ui, config: &mut dyn ConfigStore) -> PanelRequests {
        let now = Instant::now();
        self.panel.start(config, now);
        self.panel.update(config, now, &self.areas);

        let mut actions = Vec::new();
        // `tabWidgetNdi` has no rule of its own: Default.css's tabs, the
        // selected one filled, a pixel shorter than the Live panel's.
        TabBar::new(&["NDI".to_string()], 0)
            .height(22.0)
            .show(ui, |ui| {
                caspar_common::panel_layout_menu::ui::entries(ui, PANEL_ID);
                self.panel_menu(ui, &*config, &mut actions);
            });

        if !self.panel.is_collapsed() {
            // The pane's box in Curve and Light (`QTabWidget::pane`).
            let page = caspar_common::panel_tabs::framed_page(ui);
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(page));
            if let Some(notice) = self.panel.notice() {
                draw_notice(ui, notice);
            } else {
                self.grid(ui, now, &mut actions);
            }
        }

        let mut requests = PanelRequests::default();
        for action in actions {
            match action {
                Action::OutputCount(n) => self.panel.set_output_count(n, config, now),
                Action::Layout(c, r) => self.panel.select_layout(c, r, config),
                Action::MuteAll => self.panel.mute_all(config),
                Action::UnmuteAll => self.panel.unmute_all(config),
                Action::Quality(key, value) => self.panel.set_quality(key, &value, config, now),
                Action::ToggleCollapsed => {
                    let r = self.panel.toggle_collapsed(config);
                    requests.rebuild_layout |= r.rebuild_layout;
                }
                Action::Connect(i, source) => self.panel.connect_viewer(i, source, config, now),
                Action::Disconnect(i) => self.panel.disconnect_viewer(i, config, now),
                Action::Mute(i, m) => self.panel.set_viewer_muted(i, m),
            }
        }

        let ctx = ui.ctx();
        if self.panel.viewers().iter().any(NdiViewer::has_receiver) {
            ctx.request_repaint_after(FRAME_POLL);
        }
        if let Some(deadline) = self
            .panel
            .viewers()
            .iter()
            .filter_map(NdiViewer::next_deadline)
            .min()
        {
            ctx.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
        }
        if self.panel.is_available() && !self.panel.pending().is_empty() {
            // Discovery may fill a waiting tile at any time.
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        requests
    }

    fn panel_menu(&self, ui: &mut Ui, config: &dyn ConfigStore, actions: &mut Vec<Action>) {
        let panel = &self.panel;
        caspar_common::menu::menu_button(ui, "Outputs", |ui| {
            for i in 1..=9 {
                if caspar_common::menu::radio_entry(ui, panel.output_count() == i, i.to_string())
                    .clicked()
                {
                    actions.push(Action::OutputCount(i));
                    ui.close();
                }
            }
        });
        caspar_common::menu::menu_button(ui, "Layout", |ui| {
            for (c, r, checked) in panel.layout_menu() {
                if caspar_common::menu::radio_entry(ui, checked, config::layout_label(c, r))
                    .clicked()
                {
                    actions.push(Action::Layout(c, r));
                    ui.close();
                }
            }
        });
        caspar_common::menu::separator(ui);
        if caspar_common::menu::entry(ui, "Mute All").clicked() {
            actions.push(Action::MuteAll);
            ui.close();
        }
        if caspar_common::menu::entry(ui, "Unmute All").clicked() {
            actions.push(Action::UnmuteAll);
            ui.close();
        }
        caspar_common::menu::separator(ui);
        caspar_common::menu::menu_button(ui, "Quality", |ui| {
            for (title, key, choices) in [
                (
                    "Bandwidth",
                    keys::BANDWIDTH,
                    config::bandwidth_choices(config),
                ),
                (
                    "Frame Rate Limit",
                    keys::FPS_LIMIT,
                    config::fps_choices(config),
                ),
                (
                    "Scaling",
                    keys::SCALING_QUALITY,
                    config::scaling_choices(config),
                ),
            ] {
                caspar_common::menu::menu_button(ui, title, |ui| {
                    for choice in choices {
                        if caspar_common::menu::radio_entry(ui, choice.checked, choice.label)
                            .clicked()
                        {
                            actions.push(Action::Quality(key, choice.value));
                            ui.close();
                        }
                    }
                });
            }
        });
        caspar_common::menu::separator(ui);
        if caspar_common::menu::entry(ui, panel.collapse_label()).clicked() {
            actions.push(Action::ToggleCollapsed);
            ui.close();
        }
    }

    fn grid(&mut self, ui: &mut Ui, now: Instant, actions: &mut Vec<Action>) {
        let avail = ui.available_rect_before_wrap();
        ui.allocate_rect(avail, Sense::hover());
        let (cols, rows) = self.panel.grid();
        let viewers = self.panel.viewers().len();
        self.areas.resize(viewers, (0, 0));
        self.textures.resize_with(viewers, || None);

        let Some((w, h)) =
            config::grid_size(avail.width() as i32, avail.height() as i32, cols, rows)
        else {
            return;
        };
        let grid = Rect::from_center_size(avail.center(), Vec2::new(w as f32, h as f32));
        let spacing = GRID_SPACING as f32;
        let cell = Vec2::new(
            (grid.width() - spacing * (cols - 1) as f32) / cols as f32,
            (grid.height() - spacing * (rows - 1) as f32) / rows as f32,
        );
        let sources = self.panel.backend().sources();
        for (index, r, c) in self.panel.placements() {
            let min =
                grid.min + Vec2::new(c as f32 * (cell.x + spacing), r as f32 * (cell.y + spacing));
            let rect = Rect::from_min_size(min, cell);
            self.areas[index] = (rect.width() as i32, rect.height() as i32);
            self.viewer(ui, index, rect, &sources, now, actions);
        }
    }

    fn viewer(
        &mut self,
        ui: &mut Ui,
        index: usize,
        rect: Rect,
        sources: &[NdiSourceInfo],
        _now: Instant,
        actions: &mut Vec<Action>,
    ) {
        let viewer = &self.panel.viewers()[index];
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::BLACK);

        if let Some((frame, serial)) = viewer.frame() {
            let scaling = viewer.scaling();
            let texture = upload(
                ui.ctx(),
                &mut self.textures[index],
                index,
                frame,
                serial,
                scaling,
            );
            let size = fitted(frame.width as f32, frame.height as f32, rect.size());
            let image = Rect::from_center_size(rect.center(), size);
            painter.image(
                texture.id(),
                image,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            self.textures[index] = None;
        }

        let overlay = viewer.overlay();
        if overlay.visible {
            let (bg, fg) = if overlay.signal_lost {
                (OVERLAY_LOST_BG, OVERLAY_LOST_TEXT)
            } else {
                (OVERLAY_BG, OVERLAY_TEXT)
            };
            let galley = painter.layout_no_wrap(
                overlay.text.clone(),
                FontId::proportional(OVERLAY_FONT),
                fg,
            );
            let width = galley.size().x + 2.0 * OVERLAY_PAD_X;
            let top = (rect.bottom() - OVERLAY_HEIGHT - OVERLAY_MARGIN).max(rect.top());
            let label = Rect::from_min_size(
                egui::pos2(rect.left() + OVERLAY_MARGIN, top),
                Vec2::new(width, OVERLAY_HEIGHT),
            );
            painter.rect_filled(label, CornerRadius::same(2), bg);
            painter.galley(
                egui::pos2(
                    label.left() + OVERLAY_PAD_X,
                    label.center().y - galley.size().y / 2.0,
                ),
                galley,
                fg,
            );
        }

        let response = ui.interact(
            rect,
            ui.scope_id().with(("ndi-viewer", index)),
            Sense::click(),
        );
        let muted = viewer.is_muted();
        let entries = viewer.source_menu(sources);
        caspar_common::menu::context_menu(&response, |ui| {
            caspar_common::menu::menu_button(ui, "Set Source", |ui| {
                if entries.is_empty() {
                    caspar_common::menu::Item::new(NO_SOURCES_FOUND)
                        .enabled(false)
                        .ui(ui);
                }
                for entry in &entries {
                    // Only the connected source is checkable (and checked):
                    // with none connected Qt has no checkable action here and
                    // no check column.
                    let name = &entry.source.name;
                    let clicked = if entry.checked {
                        caspar_common::menu::check_entry(ui, true, true, name)
                    } else {
                        caspar_common::menu::entry(ui, name)
                    }
                    .clicked();
                    if clicked {
                        actions.push(Action::Connect(index, entry.source.clone()));
                        ui.close();
                    }
                }
            });
            if caspar_common::menu::entry_in_checked_menu(ui, true, "Disconnect").clicked() {
                actions.push(Action::Disconnect(index));
                ui.close();
            }
            caspar_common::menu::separator(ui);
            if caspar_common::menu::check_entry(ui, true, muted, "Mute").clicked() {
                actions.push(Action::Mute(index, !muted));
                ui.close();
            }
        });
    }
}

/// The frame's size inside `area`, aspect kept (`QSize::scaled(..., KeepAspectRatio)`).
fn fitted(w: f32, h: f32, area: Vec2) -> Vec2 {
    if w <= 0.0 || h <= 0.0 {
        return Vec2::ZERO;
    }
    let scale = (area.x / w).min(area.y / h);
    Vec2::new(w * scale, h * scale)
}

/// The viewer's texture, uploaded again when the frame or the filter changed.
fn upload<'a>(
    ctx: &egui::Context,
    slot: &'a mut Option<(u64, egui::TextureHandle, TransformationMode)>,
    index: usize,
    frame: &VideoFrame,
    serial: u64,
    scaling: TransformationMode,
) -> &'a egui::TextureHandle {
    let fresh = !matches!(slot, Some((s, _, m)) if *s == serial && *m == scaling);
    if fresh {
        let image = color_image(frame);
        let options = texture_options(scaling);
        match slot {
            Some((s, handle, m)) => {
                handle.set(image, options);
                *s = serial;
                *m = scaling;
            }
            None => {
                let handle = ctx.load_texture(format!("ndi-viewer-{index}"), image, options);
                *slot = Some((serial, handle, scaling));
            }
        }
    }
    &slot.as_ref().expect("just filled").1
}

/// A B, G, R, A frame as egui's R, G, B, A (`QImage::Format_ARGB32`, not
/// premultiplied).
pub fn color_image(frame: &VideoFrame) -> egui::ColorImage {
    let mut rgba = Vec::with_capacity(frame.data.len());
    for px in frame.data.as_chunks::<4>().0 {
        rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    egui::ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &rgba)
}

/// The notice in place of the grid (`errorLabel`): rich text in `#ccc`, the
/// title bold, a blank line, the body and the `#6af` link, centred both ways
/// in the space under the tab bar, `padding: 20px`.
fn draw_notice(ui: &mut Ui, notice: Notice) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let id = ui.scope_id().with("ndi_notice_height");
    // Its height from the last frame, to centre it.
    let height: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let top = area.top() + ((area.height() - height) / 2.0).max(0.0);
    let inner = Rect::from_min_max(
        egui::pos2(area.left() + 20.0, top),
        egui::pos2(area.right() - 20.0, area.bottom()),
    );
    let shown = ui
        .scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.vertical_centered(|ui| {
                let body = egui::TextStyle::Body.resolve(ui.style());
                let bold = caspar_common::panel_tabs::bold_font(ui, body.size);
                ui.label(RichText::new(notice.title()).font(bold).color(NOTICE_TEXT));
                ui.add_space(ui.text_style_height(&egui::TextStyle::Body));
                ui.label(RichText::new(notice.body()).color(NOTICE_TEXT));
                if let Some((text, url)) = notice.link() {
                    ui.hyperlink_to(RichText::new(text).color(NOTICE_LINK).underline(), url);
                }
            })
            .response
        })
        .inner;
    let measured = shown.rect.height();
    if (measured - height).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, measured));
        ui.ctx().request_repaint();
    }
}

/// How a frame's texture is sampled when drawn at the tile's size: the
/// C++'s `QPixmap::scaled` scaling mode, Smooth linear and Fast nearest.
fn texture_options(scaling: TransformationMode) -> TextureOptions {
    match scaling {
        TransformationMode::Fast => TextureOptions::NEAREST,
        TransformationMode::Smooth => TextureOptions::LINEAR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: panel-ndi/frames-flight-while-tile-resized
    #[test]
    fn frames_in_flight_sample_by_the_scaling_mode() {
        assert_eq!(
            texture_options(TransformationMode::Smooth),
            TextureOptions::LINEAR
        );
        assert_eq!(
            texture_options(TransformationMode::Fast),
            TextureOptions::NEAREST
        );
    }

    // difference: panel-ndi/frames-flight-while-tile-resized
    #[test]
    fn frames_fit_keeping_their_aspect() {
        assert_eq!(
            fitted(1920.0, 1080.0, Vec2::new(320.0, 320.0)),
            Vec2::new(320.0, 180.0)
        );
        assert_eq!(
            fitted(1080.0, 1920.0, Vec2::new(320.0, 180.0)),
            Vec2::new(101.25, 180.0)
        );
        assert_eq!(fitted(0.0, 1.0, Vec2::new(10.0, 10.0)), Vec2::ZERO);
    }

    #[test]
    fn bgra_becomes_rgba() {
        let frame = VideoFrame {
            width: 2,
            height: 1,
            data: vec![1, 2, 3, 255, 10, 20, 30, 128],
        };
        let image = color_image(&frame);
        assert_eq!(image.resolution(), [2, 1]);
        assert_eq!(
            image.pixels()[0],
            Color32::from_rgba_unmultiplied(3, 2, 1, 255)
        );
        assert_eq!(
            image.pixels()[1],
            Color32::from_rgba_unmultiplied(30, 20, 10, 128)
        );
    }
}
