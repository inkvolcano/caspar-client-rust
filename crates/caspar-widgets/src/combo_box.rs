//! `QComboBox` as the style sheets draw it: the frame, the 16 px drop-down
//! at the right with its line (Curve, Light) and the chevron image.

use egui::{
    InnerResponse, Key, Popup, PopupCloseBehavior, Rect, Response, Role, ScrollArea, Sense,
    TextStyle, Ui, Vec2, WidgetInfo, WidgetText,
};

use crate::combo_keys::{self, ComboKey, ComboModel, Outcome, Press, MAX_VISIBLE_ITEMS};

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
    wheel_needs_focus: bool,
    click_focus_only: bool,
}

impl ComboBox {
    /// A combo box whose popup is remembered under `id_salt`.
    pub fn from_id_salt(id_salt: impl egui::AsIdSalt) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            selected: WidgetText::default(),
            width: None,
            border: None,
            wheel_needs_focus: false,
            click_focus_only: false,
        }
    }

    /// The original's `WheelGuard` (Inspector, Simple Mode): the wheel
    /// changes the box only once it has the focus; before that it scrolls
    /// the page. Every other `QComboBox` takes the wheel on hover, and the
    /// wheel gives it the focus (`Qt::WheelFocus`).
    pub fn wheel_needs_focus(mut self, needs: bool) -> Self {
        self.wheel_needs_focus = needs;
        self
    }

    /// `Qt::ClickFocus` (Simple Mode's group choosers): only a click gives
    /// the box the focus; Tab and Shift+Tab pass it by. Once clicked, Tab
    /// leaves it as from any other control.
    pub fn click_focus_only(mut self, only: bool) -> Self {
        self.click_focus_only = only;
        self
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
    /// one, that behaves like `QComboBox` (see [`crate::combo_keys`]): the
    /// keys and type-ahead with the focus, the wheel on hover, and a list of
    /// its own that drops below the box (Windows, ten rows at most) or lies
    /// over it with the current entry on the box (Linux and macOS, Qt's
    /// Fusion and macOS styles). The response is changed when the current
    /// entry changes (`currentIndexChanged`): what the original sends to
    /// undo and the server.
    pub fn show_index<Text: Into<WidgetText>>(
        self,
        ui: &mut Ui,
        selected: &mut usize,
        len: usize,
        get: impl Fn(usize) -> Text,
    ) -> Response {
        self.show_index_activated(ui, selected, len, get).0
    }

    /// [`Self::show_index`], and the entry the user activated this frame
    /// (`QComboBox::activated`): a pick in the list, a step of the keys or
    /// the wheel, a type-ahead match. Unlike the change, it comes also when
    /// the pick is the current entry again; it never comes from the owner
    /// setting `selected`.
    pub fn show_index_activated<Text: Into<WidgetText>>(
        self,
        ui: &mut Ui,
        selected: &mut usize,
        len: usize,
        get: impl Fn(usize) -> Text,
    ) -> (Response, Option<usize>) {
        let texts: Vec<WidgetText> = (0..len).map(|i| get(i).into()).collect();
        // `selected` past the end is no current entry (`currentIndex() ==
        // -1`): the box shows `selected_text`.
        let shown = texts
            .get(*selected)
            .cloned()
            .unwrap_or_else(|| self.selected.clone());
        let guard = self.wheel_needs_focus;
        let id = ui.make_persistent_id(self.id_salt);
        let (rect, mut response) = self.allocate_box(ui, id, &shown);
        let enabled = ui.is_enabled();
        let model_id = id.with("model");
        let mut model: ComboModel = ui.data(|d| d.get_temp(model_id)).unwrap_or_default();
        let mut current = (*selected < len).then_some(*selected);
        let entry = |i: usize| texts[i].text().to_string();
        let now = ui.input(|i| i.time);
        let row_h = list_row_height(ui);
        let below = drops_below(ui.ctx());
        let screen = ui.ctx().content_rect();
        let visible = if below {
            len.min(MAX_VISIBLE_ITEMS)
        } else {
            len.min(((screen.height() - 2.0) / row_h).floor().max(1.0) as usize)
        };
        let mut outcome = Outcome::default();
        let mut add = |o: Outcome| {
            outcome.changed |= o.changed;
            outcome.activated = o.activated.or(outcome.activated);
        };
        if !enabled {
            model.close();
        }

        // ---- the mouse on the box: a press opens the list ----
        let pressed = ui.input(|i| i.pointer.primary_pressed());
        let press_pos = ui.input(|i| i.pointer.press_origin());
        let list_rect_before: Option<Rect> = ui.data(|d| d.get_temp(id.with("list rect")));
        if enabled && pressed {
            let in_list = model.open
                && list_rect_before
                    .zip(press_pos)
                    .is_some_and(|(r, p)| r.contains(p));
            if in_list {
                model.press_in_list();
            } else if model.open {
                // A press outside the open list closes it and is used up:
                // on the box itself it does not open it again.
                model.close();
            } else if response.is_pointer_button_down_on() {
                model.open(current, visible, now, true);
                response.request_focus();
                ui.data_mut(|d| d.insert_temp(id.with("press origin"), press_pos));
            }
        }

        // An assistive technology's press (AccessKit Click) opens it too, as
        // QAccessibleComboBox's press action does. egui reports Space and
        // Enter on the focused box as the same click: those go by the keys.
        let keyed = response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter));
        if enabled
            && !model.open
            && response.clicked()
            && !response.clicked_by(egui::PointerButton::Primary)
            && !keyed
        {
            model.open(current, visible, now, false);
            response.request_focus();
        }

        // ---- keys ----
        let focused = response.has_focus() || (model.open && ui.memory(|m| m.focused().is_none()));
        if focused && enabled {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    response.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: model.open,
                        tab: false,
                    },
                )
            });
            let events = ui.input(|i| i.events.clone());
            let mut used = vec![false; events.len()];
            for (n, event) in events.iter().enumerate() {
                let o = match event {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        let Some(k) = combo_key(*key) else { continue };
                        let press = Press {
                            key: k,
                            alt: modifiers.alt,
                            ctrl: modifiers.ctrl || modifiers.command,
                            text: "",
                        };
                        model.key(&press, &mut current, len, visible, now, &entry)
                    }
                    // Space comes as a key above (it opens the box).
                    egui::Event::Text(t) if t != " " => {
                        let press = Press {
                            key: ComboKey::Other,
                            alt: false,
                            ctrl: false,
                            text: t,
                        };
                        model.key(&press, &mut current, len, visible, now, &entry)
                    }
                    _ => continue,
                };
                used[n] = !o.ignored;
                add(o);
            }
            if used.iter().any(|u| *u) {
                ui.input_mut(|i| {
                    let mut n = 0;
                    i.events.retain(|_| {
                        n += 1;
                        !used.get(n - 1).copied().unwrap_or(false)
                    });
                });
            }
        } else if !model.open {
            model.search.reset();
        }

        // ---- the wheel over the closed box ----
        if enabled
            && wheel_steps_combos(ui.ctx())
            && response.contains_pointer()
            && (focused || !guard)
            && !model.open
        {
            crate::wheel::claim(ui.ctx(), rect);
            // One entry per notch (`QComboBox::wheelEvent`: one per event,
            // whatever the modifiers). A touchpad's pixel deltas add up to
            // notches first; notches the window already cut into pixels (the
            // box's first frame under the pointer) count as they came.
            let notch = crate::wheel::TOUCHPAD_POINTS_PER_NOTCH;
            let rest_id = id.with("wheel rest");
            let mut rest: f32 = ui.data(|d| d.get_temp(rest_id)).unwrap_or(0.0);
            let frame_notches = crate::wheel::frame_notches(ui.ctx());
            let deltas: Vec<f32> = if let Some(notches) = &frame_notches {
                notches.iter().map(|n| n.lines).collect()
            } else {
                ui.input(|i| {
                    let mut out = Vec::new();
                    for e in &i.events {
                        if let egui::Event::MouseWheel { delta, unit, .. } = e {
                            if delta.y == 0.0 {
                                continue;
                            }
                            if *unit == egui::MouseWheelUnit::Point {
                                rest += delta.y;
                                while rest.abs() >= notch - 0.01 {
                                    out.push(rest.signum());
                                    rest -= rest.signum() * notch;
                                }
                            } else {
                                out.push(delta.y);
                            }
                        }
                    }
                    out
                })
            };
            ui.data_mut(|d| d.insert_temp(rest_id, rest));
            if !deltas.is_empty() {
                if !guard {
                    response.request_focus();
                }
                for d in deltas {
                    add(model.wheel(d, &mut current, len));
                }
                // The box takes the wheel: nothing behind it scrolls.
                ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
            }
        }

        // ---- the open list ----
        if model.open {
            let list = list_rect(
                rect, screen, below, len, visible, row_h, current, &texts, ui,
            );
            ui.data_mut(|d| d.insert_temp(id.with("list rect"), list));
            let origin: Option<egui::Pos2> =
                ui.data(|d| d.get_temp(id.with("press origin"))).flatten();
            add(show_list(
                ui,
                id,
                list,
                &mut model,
                &mut current,
                &texts,
                visible,
                row_h,
                now,
                origin,
            ));
        }
        if !model.open {
            ui.data_mut(|d| d.remove::<Rect>(id.with("list rect")));
        }

        let open = model.open;
        ui.data_mut(|d| d.insert_temp(model_id, model));
        let shown = current
            .and_then(|c| texts.get(c))
            .cloned()
            .unwrap_or_else(|| self.selected.clone());
        paint_box(ui, rect, &response, open, shown, self.border);
        if outcome.changed {
            if let Some(c) = current {
                *selected = c;
            }
            response.mark_changed();
        }
        if outcome.changed || outcome.activated.is_some() || open {
            ui.ctx().request_repaint();
        }
        if open {
            // The window's shortcuts stand aside while a list is open, as
            // they do for egui's popups (`combo_list_open`).
            note_combo_list_open(ui.ctx());
        }
        (response, outcome.activated)
    }

    /// Draws the box; while it is open, `menu` draws the list. For lists of
    /// plain entries use [`Self::show_index`], which also takes the keys,
    /// type-ahead and the wheel as Qt does; this one only opens like Qt:
    /// on the press, with Space, F4 or Alt+Down, and never with Enter, which
    /// is the dialog's.
    pub fn show_ui<R>(
        self,
        ui: &mut Ui,
        menu: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        let id = ui.make_persistent_id(self.id_salt);
        let popup_id = id.with("popup");
        let (rect, response) = self.allocate_box(ui, id, &self.selected);
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let keyed = response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter));
        let accesskit_press =
            response.clicked() && !response.clicked_by(egui::PointerButton::Primary) && !keyed;
        let opens = ui.is_enabled()
            && !open
            && (accesskit_press
                || (response.is_pointer_button_down_on()
                    && ui.input(|i| i.pointer.primary_pressed()))
                || (response.has_focus()
                    && ui.input(|i| {
                        i.key_pressed(Key::Space)
                            || (i.key_pressed(Key::F4) && !i.modifiers.any())
                            || (i.key_pressed(Key::ArrowDown) && i.modifiers.alt)
                    })));
        if opens {
            response.request_focus();
        }
        paint_box(
            ui,
            rect,
            &response,
            open || opens,
            self.selected.clone(),
            self.border,
        );

        let max_height = ui.spacing().combo_height;
        let inner = Popup::from_response(&response)
            .id(popup_id)
            .open_memory(opens.then_some(egui::SetOpenCommand::Bool(true)))
            .kind(egui::PopupKind::Menu)
            .layout(egui::Layout::top_down_justified(egui::Align::Min))
            .gap(0.0)
            .width(rect.width())
            .close_behavior(PopupCloseBehavior::CloseOnClick)
            .show(|ui| {
                ui.set_min_width(ui.available_width());
                show_scroll_list(ui, ScrollArea::vertical().max_height(max_height), |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    menu(ui)
                })
            })
            .map(|r| r.inner);
        InnerResponse { inner, response }
    }

    /// The box's rect and response: as wide as asked, or as the spacing's
    /// `combo_width`, or wider to fit `shown`.
    fn allocate_box(&self, ui: &mut Ui, id: egui::Id, shown: &WidgetText) -> (Rect, Response) {
        let s = style(ui.ctx());
        let accessible = shown.text().to_string();
        let text_width = shown
            .clone()
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                TextStyle::Button,
            )
            .size()
            .x;
        let chrome = 2.0 + s.combo.padding_left + DROP_DOWN_WIDTH + 4.0;
        let width = self
            .width
            .unwrap_or_else(|| ui.spacing().combo_width.max(text_width.ceil() + chrome));
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(width, crate::FIELD_HEIGHT), Sense::hover());
        let rect = egui::emath::GuiRounding::round_to_pixels(rect, ui.pixels_per_point());
        // `click_focus_only`: focusable only while it has the focus or the
        // press that gives it the focus is on it, so Tab and Shift+Tab pass
        // it by (egui drops the focus of a widget that is not focusable).
        let focusable = !self.click_focus_only
            || ui.memory(|m| m.focused() == Some(id))
            || ui.input(|i| {
                i.pointer.primary_pressed()
                    && i.pointer.press_origin().is_some_and(|p| rect.contains(p))
            });
        let sense = if focusable {
            Sense::click()
        } else {
            Sense::CLICK
        };
        // A screen reader may focus it (QAccessibleWidget::state: every
        // policy but Qt::NoFocus is focusable, ClickFocus too).
        let focusable = focusable
            || (self.click_focus_only
                && ui
                    .input(|i| i.has_accesskit_action_request(id, egui::accesskit::Action::Focus)));
        let sense = if focusable {
            sense | Sense::FOCUSABLE
        } else {
            sense
        };
        let response = ui.interact(rect, id, sense);
        if self.click_focus_only && !response.has_focus() {
            if ui.input(|i| i.has_accesskit_action_request(id, egui::accesskit::Action::Focus)) {
                response.request_focus();
            }
            ui.ctx().accesskit_node_builder(id, |node| {
                node.add_action(egui::accesskit::Action::Focus);
            });
        }
        response.widget_info(|| {
            let mut info = WidgetInfo::new(Role::ComboBox);
            info.enabled = ui.is_enabled();
            info.current_text_value = Some(accessible.clone());
            info
        });
        (rect, response)
    }
}

/// Draws the box: frame, drop-down, chevron and the current text.
fn paint_box(
    ui: &Ui,
    rect: Rect,
    response: &Response,
    open: bool,
    shown: WidgetText,
    border_colour: Option<egui::Color32>,
) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let s = style(ui.ctx());
    let galley = shown.into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        f32::INFINITY,
        TextStyle::Button,
    );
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
        border_colour.unwrap_or(s.combo.border),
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

fn combo_key(key: Key) -> Option<ComboKey> {
    Some(match key {
        Key::ArrowUp => ComboKey::Up,
        Key::ArrowDown => ComboKey::Down,
        Key::PageUp => ComboKey::PageUp,
        Key::PageDown => ComboKey::PageDown,
        Key::Home => ComboKey::Home,
        Key::End => ComboKey::End,
        Key::F4 => ComboKey::F4,
        Key::Space => ComboKey::Space,
        Key::Enter => ComboKey::Enter,
        Key::Escape => ComboKey::Escape,
        _ => return None,
    })
}

fn drops_below_id() -> egui::Id {
    egui::Id::NULL.with("caspar-widgets combo drops below")
}

/// Whether combo lists drop below the box (Qt's Windows style) or lie over
/// it with the current entry on the box (Fusion on Linux, the macOS style).
/// Follows the OS unless [`set_combo_lists_drop_below`] said otherwise.
pub fn drops_below(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(drops_below_id()))
        .unwrap_or(cfg!(target_os = "windows"))
}

fn wheel_steps_id() -> egui::Id {
    egui::Id::NULL.with("caspar-widgets combo wheel")
}

/// Whether the wheel over a closed combo box steps its entry:
/// `SH_ComboBox_AllowWheelScrolling`, which Qt's macOS style turns off
/// (the Windows and Fusion styles allow it). Follows the OS unless
/// [`set_combo_wheel_steps`] said otherwise.
pub fn wheel_steps_combos(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(wheel_steps_id()))
        .unwrap_or(!cfg!(target_os = "macos"))
}

/// Lets the wheel step closed combo boxes (`true`) or not (`false`, Qt's
/// macOS style): for tests, and for a shell that follows another style.
pub fn set_combo_wheel_steps(ctx: &egui::Context, steps: bool) {
    ctx.data_mut(|d| d.insert_temp(wheel_steps_id(), steps));
}

fn list_open_id() -> egui::Id {
    egui::Id::NULL.with("caspar-widgets combo list open")
}

/// Marks a combo list open in this pass ([`combo_list_open`]); the box does
/// it itself, a window test can do it without drawing one.
pub fn note_combo_list_open(ctx: &egui::Context) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(list_open_id(), pass));
}

/// Whether a [`ComboBox::show_index`] list was open in the last pass. Its
/// list is not an egui popup, so a window that lets keys through only when
/// no popup is open (`egui::Popup::is_any_open`) asks this too: Esc and the
/// arrows are the list's while it is open, as in Qt, where the open
/// `QComboBoxPrivateContainer` has the keyboard.
pub fn combo_list_open(ctx: &egui::Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(list_open_id()))
        .is_some_and(|at| at + 1 >= pass)
}

/// Makes combo lists drop below the box (`true`, Windows) or lie over it
/// (`false`): for tests, and for a shell that follows another style.
pub fn set_combo_lists_drop_below(ctx: &egui::Context, below: bool) {
    ctx.data_mut(|d| d.insert_temp(drops_below_id(), below));
}

/// One row of the list: the text and a pixel above and below
/// (`QStyledItemDelegate` in the Windows style).
fn list_row_height(ui: &Ui) -> f32 {
    (ui.text_style_height(&TextStyle::Button) + 2.0).round()
}

/// Where the open list goes (`QComboBox::showPopup`).
#[allow(clippy::too_many_arguments)]
fn list_rect(
    rect: Rect,
    screen: Rect,
    below: bool,
    len: usize,
    visible: usize,
    row_h: f32,
    current: Option<usize>,
    texts: &[WidgetText],
    ui: &Ui,
) -> Rect {
    let height = visible as f32 * row_h + 2.0;
    if below {
        // Below if it fits, else above if that fits, else the larger side.
        let space_below = screen.bottom() - rect.bottom();
        let space_above = rect.top() - screen.top();
        let (top, height) = if height <= space_below {
            (rect.bottom(), height)
        } else if height <= space_above {
            (rect.top() - height, height)
        } else if space_below >= space_above {
            (rect.bottom(), space_below)
        } else {
            (screen.top(), space_above)
        };
        return Rect::from_min_size(
            egui::pos2(rect.left(), top),
            Vec2::new(rect.width(), height),
        );
    }
    // Over the box, the current row on it, as wide as the widest entry.
    let widest = texts
        .iter()
        .map(|t| {
            t.clone()
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    TextStyle::Button,
                )
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let width = rect
        .width()
        .max(widest + 2.0 * LIST_TEXT_LEFT + 2.0)
        .min(screen.width());
    let first = combo_keys::ensure_visible(0, current.unwrap_or(0), visible);
    let row_top = rect.center().y - row_h / 2.0;
    let top = row_top - 1.0 - (current.unwrap_or(0).saturating_sub(first)) as f32 * row_h;
    let mut list = Rect::from_min_size(egui::pos2(rect.left(), top), Vec2::new(width, height));
    if list.top() < screen.top() {
        list = list.translate(Vec2::new(0.0, screen.top() - list.top()));
    }
    if list.bottom() > screen.bottom() {
        list = list.translate(Vec2::new(0.0, screen.bottom() - list.bottom()));
    }
    if list.right() > screen.right() {
        list = list.translate(Vec2::new(screen.right() - list.right(), 0.0));
    }
    let _ = len;
    list
}

/// From the list's left edge to an entry's text.
const LIST_TEXT_LEFT: f32 = 4.0;

/// Draws the open list and takes the mouse over it.
#[allow(clippy::too_many_arguments)]
fn show_list(
    ui: &Ui,
    id: egui::Id,
    list: Rect,
    model: &mut ComboModel,
    current: &mut Option<usize>,
    texts: &[WidgetText],
    visible: usize,
    row_h: f32,
    now: f64,
    origin: Option<egui::Pos2>,
) -> Outcome {
    let s = style(ui.ctx());
    let len = texts.len();
    let mut outcome = Outcome::default();
    let (pointer, moved, released, wheel) = ui.input(|i| {
        let wheel: f32 = i
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                _ => None,
            })
            .sum();
        (
            i.pointer.hover_pos(),
            i.pointer.delta() != Vec2::ZERO,
            i.pointer.primary_released(),
            wheel,
        )
    });
    if let (Some(p), Some(origin)) = (pointer, origin) {
        let d = p - origin;
        model.pointer_moved(d.x.abs() + d.y.abs());
    }
    let inner = list.shrink(1.0);
    let row_at = |first: usize, p: egui::Pos2| -> Option<usize> {
        if !inner.contains(p) {
            return None;
        }
        let row = first + ((p.y - inner.top()) / row_h).floor() as usize;
        (row < len).then_some(row)
    };
    if let Some(p) = pointer.filter(|p| list.contains(*p)) {
        crate::wheel::claim(ui.ctx(), list);
        // QListView scrolls three rows a notch.
        if wheel != 0.0 && len > visible {
            let step = if wheel > 0.0 { -3 } else { 3 };
            let max_first = len - visible;
            model.first = (model.first as i64 + step).clamp(0, max_first as i64) as usize;
            ui.ctx().input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
        if let Some(row) = row_at(model.first, p) {
            if moved {
                model.hover(row);
            }
            if released {
                let o = model.release_on(row, current, now);
                outcome = o;
            }
        }
    }
    if !model.open {
        return outcome;
    }
    let mut picked_by_accesskit = None;
    egui::Area::new(id.with("list"))
        .order(egui::Order::Foreground)
        .fixed_pos(list.min)
        .constrain(false)
        .interactable(true)
        .show(ui.ctx(), |ui| {
            let (rect, _) = ui.allocate_exact_size(list.size(), Sense::click());
            let painter = ui.painter();
            let bg = s
                .combo
                .background
                .map(|b| b.middle())
                .unwrap_or(ui.visuals().window_fill);
            painter.rect_filled(rect, 0.0, bg);
            border(painter, rect, 0.0, s.combo.border);
            let inner = rect.shrink(1.0);
            let scroll = len > visible;
            let bar_w = if scroll { 12.0 } else { 0.0 };
            for (n, row) in (model.first..len).take(visible).enumerate() {
                let r = Rect::from_min_size(
                    egui::pos2(inner.left(), inner.top() + n as f32 * row_h),
                    Vec2::new(inner.width() - bar_w, row_h),
                );
                // Each entry is a list option for screen readers; their
                // press picks it. The mouse goes by the model above.
                let option = ui.interact(r, id.with(("option", row)), Sense::click());
                let highlighted = model.highlight == Some(row);
                option.widget_info(|| {
                    WidgetInfo::selected(Role::ListBoxOption, true, highlighted, texts[row].text())
                });
                if option.clicked() && !option.clicked_by(egui::PointerButton::Primary) {
                    picked_by_accesskit = Some(row);
                }
                let painter = ui.painter();
                if highlighted {
                    painter.rect_filled(r, 0.0, ui.visuals().selection.bg_fill);
                }
                let galley = texts[row].clone().into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    r.width() - LIST_TEXT_LEFT,
                    TextStyle::Button,
                );
                let pos = egui::pos2(
                    r.left() + LIST_TEXT_LEFT,
                    r.center().y - galley.size().y / 2.0,
                );
                painter.with_clip_rect(r).galley(
                    crate::style::snap(ui.pixels_per_point(), pos),
                    galley,
                    ui.visuals().text_color(),
                );
            }
            if scroll {
                let track =
                    Rect::from_min_max(egui::pos2(inner.right() - bar_w, inner.top()), inner.max);
                painter.rect_filled(track, 0.0, ui.visuals().extreme_bg_color);
                let h = (track.height() * visible as f32 / len as f32).max(12.0);
                let y = track.top()
                    + (track.height() - h) * model.first as f32 / (len - visible) as f32;
                painter.rect_filled(
                    Rect::from_min_size(
                        egui::pos2(track.left() + 2.0, y),
                        Vec2::new(bar_w - 4.0, h),
                    ),
                    0.0,
                    ui.visuals().widgets.inactive.bg_fill,
                );
            }
        });
    if let Some(row) = picked_by_accesskit {
        model.hover(row);
        outcome = Outcome {
            changed: *current != Some(row),
            activated: Some(row),
            ignored: false,
        };
        *current = Some(row);
        model.close();
    }
    outcome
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
            show_scroll_list(ui, ScrollArea::vertical().max_height(max_height), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                menu(ui)
            })
        })
        .map(|r| r.inner);
    if inner.is_some() {
        // A combo box list, not a menu (read out as a list, no MenuPopup
        // sound), as caspar_common::attention::combo_list does.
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
fn show_scroll_list<R>(ui: &mut Ui, area: ScrollArea, add: impl FnOnce(&mut Ui) -> R) -> R {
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

    const FRUIT: [&str; 14] = [
        "Apple",
        "Banana",
        "Blueberry",
        "Cherry",
        "cherry pie",
        "Date",
        "Elderberry",
        "Fig",
        "Grape",
        "Kiwi",
        "Lemon",
        "Lime",
        "Mango",
        "Melon",
    ];

    struct Run {
        ctx: egui::Context,
        index: usize,
        time: f64,
        guard: bool,
        id: Option<egui::Id>,
    }

    impl Run {
        fn new(below: bool) -> Self {
            let ctx = egui::Context::default();
            set_combo_lists_drop_below(&ctx, below);
            // The Windows and Fusion styles; the macOS one has its own test.
            set_combo_wheel_steps(&ctx, true);
            let mut run = Run {
                ctx,
                index: 2,
                time: 0.0,
                guard: false,
                id: None,
            };
            run.frame(vec![]);
            run
        }

        /// One frame; returns the box's response, whether it changed, and
        /// the events nobody used.
        fn frame(&mut self, events: Vec<egui::Event>) -> (Response, Vec<egui::Event>) {
            self.time += 0.05;
            let input = egui::RawInput {
                time: Some(self.time),
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(400.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = None;
            let mut index = self.index;
            let guard = self.guard;
            crate::test_frame(&self.ctx, input, |ui| {
                ui.add_space(100.0);
                let r = ComboBox::from_id_salt("fruit")
                    .width(200.0)
                    .wheel_needs_focus(guard)
                    .show_index(ui, &mut index, FRUIT.len(), |i| FRUIT[i]);
                let left = ui.input(|i| i.events.clone());
                out = Some((r, left));
            });
            self.index = index;
            let out = out.unwrap();
            self.id = Some(out.0.id);
            out
        }

        fn key(&mut self, key: Key, modifiers: egui::Modifiers) -> (Response, Vec<egui::Event>) {
            let down = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            let mut events = vec![down];
            if key == Key::Space {
                events.push(egui::Event::Text(" ".into()));
            }
            self.frame(events)
        }

        fn focus(&mut self) {
            let (r, _) = self.frame(vec![]);
            self.ctx.memory_mut(|m| m.request_focus(r.id));
            self.frame(vec![]);
        }

        fn list(&self) -> Option<Rect> {
            // The list rect is kept only while the list is open.
            let id = self.id?;
            self.ctx.data(|d| d.get_temp::<Rect>(id.with("list rect")))
        }

        fn click(&mut self, at: egui::Pos2) {
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.frame(vec![egui::Event::PointerMoved(at), button(true)]);
            self.frame(vec![button(false)]);
        }
    }

    /// The golden file's wheel sessions (what real `QComboBox`es did,
    /// oracle/widget_behaviour), replayed through the widget itself: hover,
    /// focus, the guard and the open list, not only the model.
    #[test]
    fn the_wheel_sessions_qt_recorded_replay_through_the_widget() {
        let golden = include_str!("../tests/golden/behaviour.txt");
        let mut replayed = 0;
        let mut lines = golden.lines().peekable();
        while let Some(line) = lines.next() {
            let Some(rest) = line.strip_prefix("case wheel-") else {
                continue;
            };
            let guard = rest.contains("(guarded-combo,");
            let mut run = Run::new(rest.contains(", Windows)"));
            run.guard = guard;
            let at = run.frame(vec![]).0.rect.center();
            run.frame(vec![egui::Event::PointerMoved(at)]);
            while let Some(step) = lines.peek().and_then(|l| l.strip_prefix("  ")) {
                lines.next();
                let (op, want) = step.split_once(" -> ").expect("op -> state");
                match op {
                    "focus" => run.focus(),
                    "click" => run.click(at),
                    "home" => drop(run.key(Key::Home, egui::Modifiers::NONE)),
                    "end" => drop(run.key(Key::End, egui::Modifiers::NONE)),
                    "esc" => drop(run.key(Key::Escape, egui::Modifiers::NONE)),
                    _ => {
                        let angle: f32 = op
                            .strip_prefix("w:")
                            .and_then(|a| a.parse().ok())
                            .unwrap_or_else(|| panic!("unknown step {op}"));
                        run.frame(vec![egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Line,
                            delta: Vec2::new(0.0, angle / 120.0),
                            modifiers: egui::Modifiers::NONE,
                            phase: egui::TouchPhase::Move,
                            source: egui::MouseWheelSource::Unknown,
                        }]);
                    }
                }
                let focused = run.frame(vec![]).0.has_focus();
                let field = |name: &str| {
                    want.split(' ')
                        .find_map(|w| w.strip_prefix(name))
                        .expect(name)
                };
                let context = format!("wheel-{rest}: {step}");
                assert_eq!(run.index.to_string(), field("idx="), "{context}");
                assert_eq!(run.list().is_some(), field("open=") == "1", "{context}");
                assert_eq!(focused, field("focus=") == "1", "{context}");
                replayed += 1;
            }
        }
        assert!(replayed >= 15, "{replayed} steps");
    }

    fn wheel_event(unit: egui::MouseWheelUnit, y: f32) -> egui::Event {
        egui::Event::MouseWheel {
            unit,
            delta: Vec2::new(0.0, y),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        }
    }

    /// The first pass under the pointer: the window has already cut the
    /// notch into pixels (no claim yet). It is still one entry.
    #[test]
    fn a_notch_cut_into_pixels_is_one_entry() {
        let mut run = Run::new(true);
        let at = run.frame(vec![]).0.rect.center();
        // A Shift notch the window made a page of pixels (and took Shift
        // off): still one entry, as QComboBox::wheelEvent moves one per
        // event whatever the modifiers.
        crate::set_frame_notches(
            &run.ctx,
            &[crate::Notch {
                lines: -1.0,
                ctrl: false,
            }],
        );
        let mut events = vec![egui::Event::PointerMoved(at)];
        events.extend((0..140).map(|_| wheel_event(egui::MouseWheelUnit::Point, -7.0)));
        run.frame(events);
        assert_eq!(run.index, 3, "one notch down, one entry");
        crate::set_frame_notches(&run.ctx, &[]);
        // A touchpad's half notches add up, 60 points a notch as Qt's
        // Cocoa plugin counts them.
        run.frame(vec![wheel_event(egui::MouseWheelUnit::Point, -30.0)]);
        assert_eq!(run.index, 3);
        run.frame(vec![wheel_event(egui::MouseWheelUnit::Point, -30.0)]);
        assert_eq!(run.index, 4);
    }

    /// Qt's macOS style (`SH_ComboBox_AllowWheelScrolling` false): the
    /// wheel leaves the box alone and does not take it from the page.
    #[test]
    fn in_the_macos_style_the_wheel_passes_the_box_by() {
        let mut run = Run::new(false);
        set_combo_wheel_steps(&run.ctx, false);
        let at = run.frame(vec![]).0.rect.center();
        run.frame(vec![egui::Event::PointerMoved(at)]);
        let (r, left) = run.frame(vec![wheel_event(egui::MouseWheelUnit::Line, -1.0)]);
        assert_eq!(run.index, 2);
        assert!(!r.changed());
        assert!(!r.has_focus());
        assert!(left
            .iter()
            .any(|e| matches!(e, egui::Event::MouseWheel { .. })));
        assert!(
            !crate::take_wheel_claim(&run.ctx, Some(at)),
            "the window scrolls the page"
        );
    }

    /// `Qt::ClickFocus` is focusable to a screen reader
    /// (`QAccessibleWidget::state`), though Tab passes it by.
    #[test]
    fn a_click_focus_box_is_focusable_for_screen_readers() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut i = 0;
            ComboBox::from_id_salt("chooser")
                .click_focus_only(true)
                .show_index(ui, &mut i, 3, |i| ["x", "y", "z"][i]);
        });
        output.textures_delta.clear();
        let update = output.platform_output.accesskit_update.expect("a tree");
        let node = update
            .nodes
            .iter()
            .map(|(_, n)| n)
            .find(|n| n.role() == egui::accesskit::Role::ComboBox)
            .expect("the chooser");
        assert!(node.supports_action(egui::accesskit::Action::Focus));
    }

    /// `Qt::ClickFocus`: Tab passes the box by; a click focuses it, and
    /// from there Tab moves on.
    #[test]
    fn a_click_focus_box_is_not_a_tab_stop() {
        let ctx = egui::Context::default();
        // The list over the box, which the late release closes.
        set_combo_lists_drop_below(&ctx, false);
        let mut time = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.5;
            let input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(400.0, 400.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = None;
            crate::test_frame(&ctx, input, |ui| {
                let a = ui.button("before");
                let mut i = 0;
                let b = ComboBox::from_id_salt("chooser")
                    .click_focus_only(true)
                    .show_index(ui, &mut i, 3, |i| ["x", "y", "z"][i]);
                let c = ui.button("after");
                out = Some((a.has_focus(), b.has_focus(), c.has_focus(), b.rect));
            });
            out.unwrap()
        };
        let tab = |shift: bool| egui::Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: if shift {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            },
        };
        let (_, _, _, rect) = frame(vec![]);
        frame(vec![tab(false)]);
        assert!(frame(vec![]).0, "Tab: the first button");
        frame(vec![tab(false)]);
        let (a, b, c, _) = frame(vec![]);
        assert!(!a && !b && c, "Tab passed the box by");
        frame(vec![tab(true)]);
        let (a, b, _, _) = frame(vec![]);
        assert!(a && !b, "Shift+Tab passed it by too");
        let press = |pressed| egui::Event::PointerButton {
            pos: rect.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(rect.center()), press(true)]);
        frame(vec![press(false)]);
        frame(vec![]);
        let (_, b, _, _) = frame(vec![]);
        assert!(b, "a click gave it the focus");
        // The release came 0.5 s after the press, on the box: the list is
        // closed again. Tab moves on.
        frame(vec![tab(false)]);
        let (a, b, c, _) = frame(vec![]);
        assert!(!b && c, "Tab moves on from the clicked box: {a} {b} {c}");
    }

    #[test]
    fn enter_on_a_closed_box_is_left_for_the_dialog() {
        let mut run = Run::new(true);
        run.focus();
        let (_, left) = run.key(Key::Enter, egui::Modifiers::NONE);
        assert!(run.list().is_none(), "Enter does not open the list");
        assert!(left.iter().any(|e| matches!(
            e,
            egui::Event::Key {
                key: Key::Enter,
                ..
            }
        )));
        assert_eq!(run.index, 2);
    }

    #[test]
    fn keys_move_the_closed_box_and_count_as_changes() {
        let mut run = Run::new(true);
        run.focus();
        let (r, left) = run.key(Key::ArrowDown, egui::Modifiers::NONE);
        assert!(r.changed());
        assert_eq!(run.index, 3);
        assert!(left.is_empty(), "the box used the key");
        run.key(Key::PageDown, egui::Modifiers::NONE);
        assert_eq!(run.index, 4, "Page Down moves one entry");
        run.key(Key::End, egui::Modifiers::NONE);
        assert_eq!(run.index, 13);
        let (r, _) = run.key(Key::End, egui::Modifiers::NONE);
        assert!(!r.changed());
    }

    #[test]
    fn space_opens_the_list_and_enter_picks_the_highlight() {
        let mut run = Run::new(true);
        run.focus();
        run.key(Key::Space, egui::Modifiers::NONE);
        let list = run.list().expect("open");
        assert!(
            list.top() >= 100.0 + crate::FIELD_HEIGHT - 0.5,
            "below the box: {list:?}"
        );
        run.key(Key::ArrowDown, egui::Modifiers::NONE);
        run.key(Key::ArrowDown, egui::Modifiers::NONE);
        assert_eq!(run.index, 2, "moving the highlight changes nothing yet");
        let (r, left) = run.key(Key::Enter, egui::Modifiers::NONE);
        assert!(r.changed());
        assert_eq!(run.index, 4);
        assert!(run.list().is_none());
        assert!(
            left.is_empty(),
            "the list used Enter: the dialog does not see it"
        );
    }

    #[test]
    fn esc_closes_the_list_without_picking_and_keeps_the_focus() {
        let mut run = Run::new(true);
        run.focus();
        run.key(Key::F4, egui::Modifiers::NONE);
        assert!(run.list().is_some());
        run.key(Key::ArrowDown, egui::Modifiers::NONE);
        let (r, left) = run.key(Key::Escape, egui::Modifiers::NONE);
        assert!(run.list().is_none());
        assert_eq!(run.index, 2);
        assert!(r.has_focus() || run.frame(vec![]).0.has_focus());
        assert!(left.is_empty());
    }

    #[test]
    fn typing_selects_by_the_first_letters() {
        let mut run = Run::new(true);
        run.focus();
        let (r, _) = run.frame(vec![egui::Event::Text("m".into())]);
        assert!(r.changed());
        assert_eq!(run.index, 12);
        run.frame(vec![egui::Event::Text("e".into())]);
        assert_eq!(run.index, 13, "Me: Melon");
    }

    #[test]
    fn the_wheel_moves_an_unfocused_box_and_focuses_it() {
        let mut run = Run::new(true);
        let (r, _) = run.frame(vec![]);
        let at = r.rect.center();
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0.0, -1.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        };
        run.frame(vec![egui::Event::PointerMoved(at)]);
        let (r, _) = run.frame(vec![wheel.clone()]);
        assert!(r.changed());
        assert_eq!(run.index, 3);
        assert!(run.frame(vec![]).0.has_focus(), "Qt::WheelFocus");

        let mut guarded = Run::new(true);
        guarded.guard = true;
        guarded.frame(vec![egui::Event::PointerMoved(at)]);
        guarded.frame(vec![wheel]);
        assert_eq!(guarded.index, 2, "WheelGuard: no focus, no change");
    }

    #[test]
    fn a_press_opens_and_a_click_on_an_entry_picks_it() {
        let mut run = Run::new(true);
        let (r, _) = run.frame(vec![]);
        run.click(r.rect.center());
        let list = run.list().expect("the press opened the list");
        assert_eq!(
            run.index, 2,
            "the release right after opening picks nothing"
        );
        run.time += 0.5;
        let row_h = (list.height() - 2.0) / MAX_VISIBLE_ITEMS as f32;
        run.click(egui::pos2(list.center().x, list.top() + 1.0 + 5.5 * row_h));
        assert_eq!(run.index, 5);
        assert!(run.list().is_none());
    }

    #[test]
    fn over_the_box_the_current_entry_lies_on_it() {
        let mut run = Run::new(false);
        run.focus();
        let (r, _) = run.key(Key::Space, egui::Modifiers::NONE);
        let list = run.list().expect("open");
        let row_h = (list.height() - 2.0) / FRUIT.len() as f32;
        let current_row_centre = list.top() + 1.0 + 2.5 * row_h;
        assert!(
            (current_row_centre - r.rect.center().y).abs() < 1.0,
            "{list:?} {:?}",
            r.rect
        );
    }

    // difference: widgets/combo-boxes-do-not-change-their
    #[test]
    fn a_box_with_its_own_list_opens_on_space_but_takes_no_arrows() {
        let ctx = egui::Context::default();
        let id = std::cell::Cell::new(None);
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut inner = None;
            crate::test_frame(&ctx, input, |ui| {
                let r = ComboBox::from_id_salt("own")
                    .selected_text("Local")
                    .show_ui(ui, |ui| ui.label("UTC"));
                id.set(Some(r.response.id));
                inner = Some(r.inner.is_some());
            });
            inner.unwrap()
        };
        frame(vec![]);
        ctx.memory_mut(|m| m.request_focus(id.get().unwrap()));
        frame(vec![]);
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert!(
            !frame(vec![key(Key::ArrowDown)]),
            "no arrows: nothing to move to"
        );
        assert!(!frame(vec![key(Key::Enter)]), "Enter is the dialog's");
        frame(vec![key(Key::Space)]);
        assert!(frame(vec![]), "Space opened it");
    }

    // difference: widgets/combo-list-drawn-by-port
    #[test]
    fn list_rows_are_the_text_height_and_two_pixels() {
        let mut run = Run::new(true);
        run.focus();
        run.key(Key::Space, egui::Modifiers::NONE);
        let list = run.list().unwrap();
        let row_h = (list.height() - 2.0) / MAX_VISIBLE_ITEMS as f32;
        let text_h = run.ctx.global_style().text_styles[&TextStyle::Button].size;
        assert!(
            row_h >= text_h && row_h <= text_h + 6.0,
            "{row_h} for {text_h}"
        );
    }

    // difference: widgets/only-changes-reported
    #[test]
    fn picking_the_current_entry_again_is_no_change() {
        let mut run = Run::new(true);
        run.focus();
        run.key(Key::Space, egui::Modifiers::NONE);
        let (r, _) = run.key(Key::Enter, egui::Modifiers::NONE);
        assert!(run.list().is_none(), "picked: closed");
        assert!(!r.changed());
        assert_eq!(run.index, 2);
    }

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
