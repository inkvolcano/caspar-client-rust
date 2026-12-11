//! `QComboBox` as the style sheets draw it: the frame, the 16 px drop-down
//! at the right with its line (Curve, Light) and the chevron image.

use egui::{
    InnerResponse, Popup, PopupCloseBehavior, Rect, Response, Role, ScrollArea, Sense, TextStyle,
    Ui, Vec2, WidgetInfo, WidgetText,
};

use crate::images::Image;
use crate::style::{border, style};

/// The width of the drop-down.
pub const DROP_DOWN_WIDTH: f32 = 16.0;

/// A combo box with the original's look. A drop-in for the parts of
/// `egui::ComboBox` the panels use.
pub struct ComboBox {
    id_salt: egui::IdSalt,
    selected: WidgetText,
    width: Option<f32>,
    border: Option<egui::Color32>,
}

impl ComboBox {
    /// A combo box whose popup is remembered under `id_salt`.
    pub fn from_id_salt(id_salt: impl egui::AsIdSalt) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            selected: WidgetText::default(),
            width: None,
            border: None,
        }
    }

    /// The text shown in the box.
    pub fn selected_text(mut self, text: impl Into<WidgetText>) -> Self {
        self.selected = text.into();
        self
    }

    /// The whole width. Without it: `spacing.combo_width`, or wider to fit
    /// the text.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// A border colour of its own, such as the `firebrick` of a field that
    /// needs a value; `None` keeps the theme's.
    pub fn border(mut self, colour: Option<egui::Color32>) -> Self {
        self.border = colour;
        self
    }

    /// A box over `len` entries named by `get`, with `selected` the current
    /// one; the response is changed when another is picked.
    pub fn show_index<Text: Into<WidgetText>>(
        self,
        ui: &mut Ui,
        selected: &mut usize,
        len: usize,
        get: impl Fn(usize) -> Text,
    ) -> Response {
        let mut picked = None;
        let current = *selected;
        let mut response = self
            .selected_text(get(current))
            .show_ui(ui, |ui| {
                for i in 0..len {
                    if ui.selectable_label(i == current, get(i)).clicked() && i != current {
                        picked = Some(i);
                    }
                }
            })
            .response;
        if let Some(i) = picked {
            *selected = i;
            response.mark_changed();
        }
        response
    }

    /// Draws the box; while it is open, `menu` draws the list.
    pub fn show_ui<R>(
        self,
        ui: &mut Ui,
        menu: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        let s = style(ui.ctx());
        let id = ui.make_persistent_id(self.id_salt);
        let popup_id = id.with("popup");
        let accessible = self.selected.text().to_string();
        let galley = self.selected.into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            f32::INFINITY,
            TextStyle::Button,
        );
        let chrome = 2.0 + s.combo.padding_left + DROP_DOWN_WIDTH + 4.0;
        let width = self.width.unwrap_or_else(|| {
            ui.spacing()
                .combo_width
                .max(galley.size().x.ceil() + chrome)
        });
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, crate::FIELD_HEIGHT), Sense::click());
        let rect = egui::emath::GuiRounding::round_to_pixels(rect, ui.pixels_per_point());
        response.widget_info(|| {
            let mut info = WidgetInfo::new(Role::ComboBox);
            info.enabled = ui.is_enabled();
            info.current_text_value = Some(accessible.clone());
            info
        });
        let open = Popup::is_id_open(ui.ctx(), popup_id);

        if ui.is_rect_visible(rect) {
            let enabled = ui.is_enabled();
            let painter = &crate::style::qt_painter(ui);
            let inner = rect.shrink(1.0);
            let drop_down = Rect::from_min_max(
                egui::pos2(inner.right() - DROP_DOWN_WIDTH, inner.top()),
                inner.max,
            );
            let lit = enabled && (response.hovered() || open);
            let background = if !enabled {
                s.combo.disabled_background
            } else if lit {
                s.combo.hover_background.or(s.combo.background)
            } else {
                s.combo.background
            };
            if let Some(b) = background {
                b.paint(painter, rect, s.combo.radius);
            }
            let dd = &s.drop_down;
            let dd_brush = if lit {
                dd.hover_background.or(dd.background)
            } else {
                dd.background
            };
            if let (Some(b), true) = (dd_brush, enabled) {
                b.paint(painter, drop_down, 0.0);
            }
            if dd.left_line {
                painter.vline(
                    drop_down.left() + 0.5,
                    drop_down.y_range(),
                    egui::Stroke::new(1.0, dd.border),
                );
            }
            border(
                painter,
                rect,
                s.combo.radius,
                self.border.unwrap_or(s.combo.border),
            );
            let arrow = if enabled {
                Image::ArrowDown
            } else {
                Image::ArrowDownDisabled
            };
            arrow.paint_centred(painter, drop_down.center() + Vec2::new(0.5, 0.0), s.arrow);

            let text_left = inner.left() + s.combo.padding_left;
            let clip = Rect::from_min_max(
                egui::pos2(text_left, inner.top()),
                egui::pos2(drop_down.left() - 1.0, inner.bottom()),
            );
            let pos = egui::pos2(text_left, rect.center().y - galley.size().y / 2.0);
            painter.with_clip_rect(clip).galley(
                crate::style::snap(ui.pixels_per_point(), pos),
                galley,
                crate::style::text_colour(ui, &s),
            );
            if response.has_focus() {
                painter.rect_stroke(
                    rect,
                    0.0,
                    crate::style::focus_stroke(ui, &s),
                    egui::StrokeKind::Inside,
                );
            }
        }

        let max_height = ui.spacing().combo_height;
        let inner = Popup::menu(&response)
            .id(popup_id)
            .width(rect.width())
            .close_behavior(PopupCloseBehavior::CloseOnClick)
            .show(|ui| {
                ui.set_min_width(ui.available_width());
                show_list(ui, ScrollArea::vertical().max_height(max_height), |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    menu(ui)
                })
            })
            .map(|r| r.inner);
        InnerResponse { inner, response }
    }
}

/// What an [`editable_combo`] returns.
pub struct EditableCombo<R> {
    /// The line edit.
    pub edit: Response,
    /// The drop-down button.
    pub button: Response,
    /// What the list returned, while it is open.
    pub inner: Option<R>,
}

/// An editable `QComboBox`: a line edit for `text` and the drop-down at its
/// right, in one frame `width` wide. `menu` draws the list. `border` is a
/// border colour of its own (`None`: the theme's).
pub fn editable_combo<R>(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    text: &mut String,
    width: f32,
    border_colour: Option<egui::Color32>,
    menu: impl FnOnce(&mut Ui) -> R,
) -> EditableCombo<R> {
    let s = style(ui.ctx());
    let id = ui.make_persistent_id(egui::IdSalt::new(id_salt));
    let popup_id = id.with("popup");
    let (rect, frame) =
        ui.allocate_exact_size(Vec2::new(width, crate::FIELD_HEIGHT), Sense::hover());
    let rect = egui::emath::GuiRounding::round_to_pixels(rect, ui.pixels_per_point());
    let inner_rect = rect.shrink(1.0);
    let drop_down = Rect::from_min_max(
        egui::pos2(inner_rect.right() - DROP_DOWN_WIDTH, inner_rect.top()),
        inner_rect.max,
    );
    let enabled = ui.is_enabled();
    let button = ui.interact(drop_down, id.with("button"), Sense::CLICK);
    button.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, ""));
    let open = Popup::is_id_open(ui.ctx(), popup_id);
    if ui.is_rect_visible(rect) {
        let painter = &crate::style::qt_painter(ui);
        let background = if enabled {
            s.spin.background
        } else {
            s.combo.disabled_background
        };
        if let Some(b) = background {
            b.paint(painter, rect, s.combo.radius);
        }
        let dd = &s.drop_down;
        let lit = enabled && (button.hovered() || open);
        let dd_brush = if lit {
            dd.hover_background.or(dd.background)
        } else {
            dd.background
        };
        if let (Some(b), true) = (dd_brush, enabled) {
            b.paint(painter, drop_down, 0.0);
        }
        if dd.left_line {
            painter.vline(
                drop_down.left() + 0.5,
                drop_down.y_range(),
                egui::Stroke::new(1.0, dd.border),
            );
        }
        border(
            painter,
            rect,
            s.combo.radius,
            border_colour.unwrap_or(s.combo.border),
        );
        let arrow = if enabled {
            Image::ArrowDown
        } else {
            Image::ArrowDownDisabled
        };
        arrow.paint_centred(painter, drop_down.center() + Vec2::new(0.5, 0.0), s.arrow);
    }
    // The edit covers all left of the drop-down; its margin is the padding.
    let pad = s.combo.padding_left.max(3.0);
    let text_rect = Rect::from_min_max(
        inner_rect.min,
        egui::pos2(drop_down.left() - 1.0, inner_rect.bottom()),
    );
    let edit = crate::spin_box::put_edit(
        ui,
        text_rect,
        egui::TextEdit::singleline(text)
            .id(id.with("edit"))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin {
                left: pad as i8,
                ..egui::Margin::ZERO
            })
            .desired_width(text_rect.width() - pad)
            .align(egui::Align2::LEFT_CENTER),
    );
    let anchor = frame.union(button.clone());
    let max_height = ui.spacing().combo_height;
    let inner = Popup::from_response(&anchor)
        .id(popup_id)
        .open_memory(button.clicked().then_some(egui::SetOpenCommand::Toggle))
        .kind(egui::PopupKind::Menu)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .gap(0.0)
        .width(rect.width())
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.set_min_width(ui.available_width());
            show_list(ui, ScrollArea::vertical().max_height(max_height), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                menu(ui)
            })
        })
        .map(|r| r.inner);
    if inner.is_some() {
        // A QComboBox's list: screen readers hear a list box, not a menu.
        ui.ctx()
            .accesskit_node_builder(popup_id, |node| node.set_role(Role::ListBox));
    }
    EditableCombo {
        edit,
        button,
        inner,
    }
}

/// Paints Qt's scroll bars over a list's scroll area. caspar-common's
/// `qt_chrome::install` sets it (this crate sits below caspar-common, so it
/// cannot call `show_qt` itself); without it the lists keep egui's bars.
pub type ScrollBars = fn(&mut Ui, &mut egui::scroll_area::ScrollAreaOutput<()>);

fn scroll_bars_id() -> egui::Id {
    egui::Id::unique("caspar_widgets::combo_box::scroll_bars")
}

/// Has every combo box list draw its scroll bars with `bars`.
pub fn install_scroll_bars(ctx: &egui::Context, bars: ScrollBars) {
    ctx.data_mut(|d| d.insert_temp(scroll_bars_id(), bars));
}

/// A combo box list's scroll area, with Qt's bars once installed.
fn show_list<R>(ui: &mut Ui, area: ScrollArea, add: impl FnOnce(&mut Ui) -> R) -> R {
    let bars = ui
        .ctx()
        .data(|d| d.get_temp::<ScrollBars>(scroll_bars_id()));
    let Some(bars) = bars else {
        return area.show(ui, add).inner;
    };
    let mut inner = None;
    let mut out = area
        .scroll_source(egui::scroll_area::ScrollSource {
            scroll_bar: false,
            ..Default::default()
        })
        .show(ui, |ui| inner = Some(add(ui)));
    bars(ui, &mut out);
    inner.expect("the list's contents were added")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_a_field_high_and_as_wide_as_asked() {
        let ctx = egui::Context::default();
        crate::test_frame(&ctx, egui::RawInput::default(), |ui| {
            let r = ComboBox::from_id_salt("c")
                .selected_text("Flat")
                .width(200.0)
                .show_ui(ui, |ui| ui.label("Flat"));
            assert_eq!(
                r.response.rect.size(),
                Vec2::new(200.0, crate::FIELD_HEIGHT)
            );
            assert!(r.inner.is_none(), "closed");
        });
    }

    #[test]
    fn long_text_widens_a_box_without_a_width() {
        let ctx = egui::Context::default();
        crate::test_frame(&ctx, egui::RawInput::default(), |ui| {
            let short = ComboBox::from_id_salt("a")
                .selected_text("x")
                .show_ui(ui, |_| ());
            let long = ComboBox::from_id_salt("b")
                .selected_text("a very long entry that does not fit the default width")
                .show_ui(ui, |_| ());
            assert!(long.response.rect.width() > short.response.rect.width());
        });
    }
}
