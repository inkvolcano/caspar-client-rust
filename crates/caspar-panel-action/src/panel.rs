//! `Widgets/Action/ActionWidget`: an "Actions" tab holding a wrapping list of
//! square tiles.
//!
//! The original's constructor only runs `setupUi`; its tiles were a
//! commented-out sample, so the list starts empty, and `MainWindow` hides the
//! whole widget at start ([`SHOWN_BY_DEFAULT`]). What a tile does when
//! picked was never written either: the list only selects (single
//! selection, no rubber band). The port keeps exactly that and reports the
//! selection back.

use caspar_common::qt_chrome::QtScrollArea as _;
use egui::{Color32, FontId, Key, Sense};

use crate::layout::{self, Move, Rect, Size};
use crate::style::{paint_fill, Theme};

/// The one tab's caption.
pub const TAB_TITLE: &str = "Actions";

/// `MainWindow` calls `widgetAction->setVisible(false)` at start and nothing
/// shows it again, so the shell should leave it out of every default layout.
pub const SHOWN_BY_DEFAULT: bool = false;

/// `minimumSize` of `widgetAction` in MainWindow.ui.
pub const MINIMUM_SIZE: (f32, f32) = (200.0, 200.0);

/// The original's font size (Shell/Main.cpp on Linux, FontSize 12).
pub const FONT_SIZE: f32 = 12.0;

/// What the panel reads.
pub trait ActionViewModel {
    /// The tiles' labels, in order. A label may hold `\n` for more lines.
    fn labels(&self) -> &[String];
    /// The theme in use.
    fn theme(&self) -> Theme;
}

/// What happened this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ActionResponse {
    /// The selected tile after this frame.
    pub current: Option<usize>,
    /// The selection changed this frame.
    pub changed: bool,
}

/// The Action panel over a view model.
pub struct ActionPanel<M: ActionViewModel> {
    /// The view model the tiles come from.
    pub model: M,
    current: Option<usize>,
}

impl<M: ActionViewModel> ActionPanel<M> {
    /// A panel over `model`, with nothing selected.
    pub fn new(model: M) -> Self {
        Self {
            model,
            current: None,
        }
    }

    /// The selected tile, if any (`currentRow()`).
    pub fn current(&self) -> Option<usize> {
        self.current.filter(|&c| c < self.model.labels().len())
    }

    /// `setCurrentRow`; an index past the end clears the selection.
    pub fn set_current(&mut self, row: Option<usize>) {
        self.current = row.filter(|&r| r < self.model.labels().len());
    }

    /// Measures every label with egui's fonts, as the delegate measures with
    /// Qt's, and lays the tiles out for a viewport `viewport_width` wide.
    pub fn layout(&self, ui: &egui::Ui, viewport_width: i32) -> layout::Layout {
        let style = self.model.theme().style();
        let sizes: Vec<Size> = self
            .model
            .labels()
            .iter()
            .map(|label| layout::item_size(text_size(ui, label)))
            .collect();
        layout::layout(&sizes, viewport_width, style.scrollbar_extent)
    }

    /// Draws the panel and handles clicks and cursor keys for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> ActionResponse {
        let before = self.current();
        let style = self.model.theme().style();

        // No egui item spacing: the list sits straight under the tab.
        ui.spacing_mut().item_spacing.y = 0.0;
        // The tab bar: one tab, always selected.
        let (tab_rect, _) = ui.allocate_exact_size(
            egui::vec2(style.tab_size.0 as f32, style.tab_size.1 as f32),
            Sense::hover(),
        );
        paint_fill(ui.painter(), tab_rect, style.tab_fill, 2);
        ui.painter().text(
            tab_rect.center(),
            egui::Align2::CENTER_CENTER,
            TAB_TITLE,
            FontId::proportional(FONT_SIZE),
            style.text,
        );

        // The list: a 1 px frame around the viewport, straight under the tab
        // (no egui item spacing: Qt has none there).
        let outer = egui::Rect::from_min_max(
            egui::pos2(ui.max_rect().left(), tab_rect.bottom()),
            ui.max_rect().right_bottom(),
        );
        ui.painter().rect_filled(outer, 0, style.list_background);
        ui.painter().rect_stroke(
            outer,
            0,
            egui::Stroke::new(1.0, style.frame),
            egui::StrokeKind::Inside,
        );
        let viewport_width = (outer.width() - 2.0).max(0.0) as i32;
        let laid = self.layout(ui, viewport_width);

        let mut clicked = None;
        let list_id = ui.scope_id().with("listWidgetAction");
        let output = egui::ScrollArea::both()
            .id_salt(list_id)
            .auto_shrink([false, false])
            .show_qt(ui, |ui| {
                let origin = ui.min_rect().min + egui::vec2(1.0, 1.0);
                let content = egui::vec2(laid.content.w as f32, laid.content.h as f32);
                let (_, area) = ui.allocate_exact_size(content, Sense::click());
                let painter = ui.painter();
                let current = self.current();
                for (i, (label, rect)) in self.model.labels().iter().zip(&laid.rects).enumerate() {
                    let r = to_egui(origin, rect);
                    let hovered = ui.rect_contains_pointer(r);
                    let fill = match (hovered, style.item_hover_fill) {
                        (true, Some(h)) => h,
                        _ => style.item_fill,
                    };
                    paint_fill(painter, r, fill, style.item_radius);
                    painter.rect_stroke(
                        r.shrink(0.5),
                        style.item_radius,
                        egui::Stroke::new(1.0, style.item_border),
                        egui::StrokeKind::Middle,
                    );
                    let colour: Color32 = if current == Some(i) {
                        style.selected_text
                    } else {
                        style.text
                    };
                    let galley = ui.painter().layout(
                        label.clone(),
                        FontId::proportional(FONT_SIZE),
                        colour,
                        f32::INFINITY,
                    );
                    let at = r.center() - galley.size() / 2.0;
                    painter.galley(at, galley, colour);
                    if area.clicked() && area.interact_pointer_pos().is_some_and(|p| r.contains(p))
                    {
                        clicked = Some(i);
                    }
                }
                area
            });
        let area = output.inner;
        if area.clicked() {
            area.request_focus();
        }
        if let Some(i) = clicked {
            self.current = Some(i);
        }
        if area.has_focus() {
            let keys = [
                (Key::ArrowLeft, Move::Left),
                (Key::ArrowRight, Move::Right),
                (Key::ArrowUp, Move::Up),
                (Key::ArrowDown, Move::Down),
                (Key::Home, Move::Home),
                (Key::End, Move::End),
            ];
            for (key, mv) in keys {
                if ui.input(|i| i.key_pressed(key)) {
                    self.current = layout::move_cursor(&laid.rects, self.current(), mv);
                }
            }
        }
        let after = self.current();
        ActionResponse {
            current: after,
            changed: after != before,
        }
    }
}

fn to_egui(origin: egui::Pos2, r: &Rect) -> egui::Rect {
    egui::Rect::from_min_size(
        origin + egui::vec2(r.x as f32, r.y as f32),
        egui::vec2(r.w as f32, r.h as f32),
    )
}

/// The widest line's width, rounded up, by the label's height.
pub fn text_size(ui: &egui::Ui, label: &str) -> Size {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(FONT_SIZE),
        Color32::WHITE,
    );
    let size = galley.size();
    Size::new(size.x.ceil() as i32, size.y.ceil() as i32)
}
