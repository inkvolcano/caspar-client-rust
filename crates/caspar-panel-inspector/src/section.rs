//! What every Inspector section shares: the selection it reads, the events it
//! receives and sends, and the small input helpers that report to undo.

use crate::host::{InspectorEvent, InspectorHost, ItemId, ItemKind, LibraryItem, Value};
use crate::undo::probe;
use caspar_common::tool_tip::QtToolTip;

/// The rundown selection the Inspector shows (`RundownItemSelectedEvent`).
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    /// `getCommand()`.
    pub item: ItemId,
    /// Its kind.
    pub kind: ItemKind,
    /// `getLibraryModel()`.
    pub library: LibraryItem,
    /// `getAllCommands()`: every selected item, the shown one included. One
    /// entry for a single selection.
    pub all: Vec<ItemId>,
}

impl Selection {
    /// `InspectorSelection::selected()`: every selected item when more than one
    /// is selected, else nothing.
    pub fn multi(&self) -> &[ItemId] {
        if self.all.len() > 1 {
            &self.all
        } else {
            &[]
        }
    }
}

/// What a section can reach while it handles an event or draws.
pub struct Ctx<'a> {
    /// The rest of the client.
    pub host: &'a mut dyn InspectorHost,
    /// The rundown selection.
    pub selection: Option<&'a Selection>,
    /// Events this section fires. The panel delivers them to every section,
    /// then to the host.
    pub out: &'a mut Vec<InspectorEvent>,
}

impl Ctx<'_> {
    /// Fires `event`.
    pub fn fire(&mut self, event: InspectorEvent) {
        self.out.push(event);
    }

    /// Fires a preview event.
    pub fn preview(&mut self) {
        self.fire(InspectorEvent::Preview);
    }

    /// `item` if it still exists.
    pub fn alive(&self, item: Option<ItemId>) -> Option<ItemId> {
        item.filter(|id| self.host.kind(*id).is_some())
    }

    /// The value of `property` on `item`.
    pub fn get(&self, item: ItemId, property: &str) -> Value {
        self.host.get(item, property)
    }

    /// Sets `property` on `item` only.
    pub fn set(&mut self, item: ItemId, property: &str, value: Value) {
        self.host.set(item, property, value);
    }

    /// `InspectorSelection::apply`: the change to the shown item, then to every
    /// other selected item of the same kind.
    ///
    /// The C++ picks the others with `dynamic_cast<T*>`, which also matches
    /// subclasses. Comparing `ItemKind`s is the same only because every command
    /// class derives straight from `AbstractCommand`. If a command type ever
    /// derives from another, this has to match on the family instead.
    pub fn apply(&mut self, item: ItemId, property: &str, value: Value) {
        self.host.set(item, property, value.clone());
        let Some(kind) = self.host.kind(item) else {
            return;
        };
        let others: Vec<ItemId> = self
            .selection
            .map(|s| s.multi().to_vec())
            .unwrap_or_default();
        for other in others {
            if other != item && self.host.kind(other) == Some(kind) {
                self.host.set(other, property, value.clone());
            }
        }
    }

    /// Whether setting `name` is `true`.
    pub fn config_is_true(&self, name: &str) -> bool {
        self.host.config(name) == "true"
    }

    /// `getDeviceByName(name).getChannelFormats().split(",")`, or `None` when the
    /// database has no such device.
    pub fn channel_formats(&self, device: &str) -> Option<Vec<String>> {
        self.host
            .device(device)
            .filter(|d| !d.name.is_empty())
            .map(|d| d.channel_formats.split(',').map(str::to_string).collect())
    }
}

/// One section of the Inspector. Every handler has a default that does nothing.
pub trait Section {
    /// A rundown item was selected.
    fn rundown_item_selected(&mut self, _cx: &mut Ctx) {}
    /// A Library item was selected.
    fn library_item_selected(&mut self, _cx: &mut Ctx, _library: &LibraryItem) {}
    /// The rundown has no items.
    fn empty_rundown(&mut self, _cx: &mut Ctx) {}
    /// The selected item's server changed.
    fn device_changed(&mut self, _cx: &mut Ctx, _device: &str) {}
    /// Its channel changed.
    fn channel_changed(&mut self, _cx: &mut Ctx, _channel: i32) {}
    /// Its target changed.
    fn target_changed(&mut self, _cx: &mut Ctx, _target: &str) {}
    /// Its label changed.
    fn label_changed(&mut self, _cx: &mut Ctx, _label: &str) {}
    /// The rundown is (or is no longer) a read-only repository rundown.
    fn repository_rundown(&mut self, _cx: &mut Ctx, _repository: bool) {}
    /// Media or templates on a server changed (`mediaChanged`, `templateChanged`).
    fn library_changed(&mut self, _cx: &mut Ctx) {}
    /// The OSC outputs changed.
    fn osc_output_changed(&mut self, _cx: &mut Ctx) {}
    /// A trigger bank assignment changed.
    fn bank_assignment_changed(&mut self, _cx: &mut Ctx) {}
    /// The Library filter changed.
    fn library_filter_changed(&mut self, _cx: &mut Ctx, _filter: &str) {}
    /// Draws the section.
    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx);
}

/// The red border Qt draws with `border-color: firebrick`.
pub const FIREBRICK: egui::Color32 = egui::Color32::from_rgb(178, 34, 34);
/// Qt's `darkorange`.
pub const DARKORANGE: egui::Color32 = egui::Color32::from_rgb(255, 140, 0);
/// Dimmed text.
pub const DIM: egui::Color32 = egui::Color32::from_rgb(160, 160, 160);

/// The height of a field row: a `QSpinBox`, `QComboBox` or `QLineEdit` under
/// the client's stylesheets.
pub const FIELD_HEIGHT: f32 = 24.0;

/// The space the .ui files keep between the fields and the panel's right
/// edge.
const RIGHT_MARGIN: f32 = 6.0;

/// The field rows of a section as its .ui file lays them out: labels
/// right-aligned in a column as wide as the widest of them, and each field
/// stretched over the width that is left, less a column for units ("ms",
/// "frm") where the section has one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormLayout {
    /// The label column's width.
    pub label_w: f32,
    /// The field column's width.
    pub field_w: f32,
    /// The unit column's width and the gap before it: a row without a unit
    /// stretches over them too.
    pub unit_span: f32,
}

impl FormLayout {
    /// The columns for `labels` in the width `ui` has left, with a unit
    /// column `unit_w` wide (0 for none).
    pub fn new<'a>(ui: &egui::Ui, labels: impl IntoIterator<Item = &'a str>, unit_w: f32) -> Self {
        let label_w = labels
            .into_iter()
            .map(|l| text_width(ui, l))
            .fold(0.0, f32::max)
            .ceil();
        let gap = ui.spacing().item_spacing.x;
        let gaps = if unit_w > 0.0 { 2.0 } else { 1.0 };
        // The width the section was given, not what a row drawn too wide
        // has stretched it to.
        let right = ui
            .ctx()
            .data(|d| d.get_temp::<f32>(content_right_id()))
            .unwrap_or_else(|| ui.max_rect().right());
        let width = right - ui.cursor().left();
        let field_w = (width - label_w - unit_w - gap * gaps - RIGHT_MARGIN).max(60.0);
        let unit_span = if unit_w > 0.0 { unit_w + gap } else { 0.0 };
        FormLayout {
            label_w,
            field_w,
            unit_span,
        }
    }

    /// A field label, right-aligned in the label column.
    pub fn label(
        &self,
        ui: &mut egui::Ui,
        text: impl Into<egui::WidgetText>,
        enabled: bool,
    ) -> egui::Response {
        let size = egui::vec2(self.label_w, ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(
            size,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.set_min_size(size);
                ui.add_enabled(
                    enabled,
                    egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend),
                )
            },
        )
        .inner
    }

    /// A label beside a check box: as high as a check box row, so rows of
    /// them are [`caspar_widgets::CHECK_PITCH`] apart as in the .ui files.
    pub fn check_label(
        &self,
        ui: &mut egui::Ui,
        text: impl Into<egui::WidgetText>,
        enabled: bool,
    ) -> egui::Response {
        let height = check_row_height(ui);
        let size = egui::vec2(self.label_w, height);
        ui.allocate_ui_with_layout(
            size,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.set_min_size(size);
                ui.add_enabled(
                    enabled,
                    egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend),
                )
            },
        )
        .inner
    }

    /// A field on a row without a unit, over the unit column as well.
    pub fn wide<R>(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        field_of_width(ui, self.field_w + self.unit_span, add)
    }

    /// The field column: what `add` draws gets the whole width (spin boxes,
    /// combo boxes and line edits stretch to it).
    pub fn field<R>(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        field_of_width(ui, self.field_w, add)
    }
}

/// The height of a row of check boxes in a grid: the pitch less the grid's
/// spacing. Pass it to `egui::Grid::min_row_height`.
pub fn check_row_height(ui: &egui::Ui) -> f32 {
    caspar_widgets::CHECK_PITCH - ui.spacing().item_spacing.y
}

/// A field `width` wide: spin boxes, combo boxes and line edits drawn in it
/// stretch to the width, as they do in a `QGridLayout`.
pub fn field_of_width<R>(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let size = egui::vec2(width, FIELD_HEIGHT);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(size);
            ui.spacing_mut().interact_size = size;
            add(ui)
        },
    )
    .inner
}

/// Where the panel's content ends on the right, for [`FormLayout`]: set by
/// the panel each frame, so a row drawn too wide cannot widen the rows
/// after it.
pub fn content_right_id() -> egui::Id {
    egui::Id::unique("caspar-inspector-content-right")
}

/// Where the panel keeps the style sheet's plain `QWidget` fill, for rows
/// that are a bare QWidget the style sheet paints (the reference picture's).
pub fn widget_fill_id() -> egui::Id {
    egui::Id::unique("caspar-inspector-widget-fill")
}

/// The style sheet's `QWidget` `background-color`, as the panel set it this
/// frame (Flat's rgb(45, 45, 45) outside a panel).
pub fn widget_fill(ctx: &egui::Context) -> egui::Color32 {
    ctx.data(|d| d.get_temp(widget_fill_id()))
        .unwrap_or(egui::Color32::from_rgb(45, 45, 45))
}

/// The width a stretched field has: set by [`field_of_width`], `None`
/// outside one (egui's own interact width is far narrower).
fn field_width(ui: &egui::Ui) -> Option<f32> {
    let w = ui.spacing().interact_size.x;
    (w > 60.0).then_some(w)
}

/// The width of `text` in the body font.
pub fn text_width(ui: &egui::Ui, text: &str) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_string(), font, egui::Color32::WHITE)
        .size()
        .x
}

/// A combo box over `items` whose current index is `index` (-1: none, shown
/// empty). Returns the newly picked index.
pub fn combo(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    items: &[String],
    index: &mut i32,
    enabled: bool,
) -> Option<i32> {
    combo_with_border(ui, id, items, index, enabled, None)
}

/// [`combo`] with a border colour of its own (`warn`: the firebrick of a
/// field that needs a value).
pub fn combo_with_border(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    items: &[String],
    index: &mut i32,
    enabled: bool,
    warn: Option<egui::Color32>,
) -> Option<i32> {
    let selected = usize::try_from(*index)
        .ok()
        .and_then(|i| items.get(i))
        .cloned()
        .unwrap_or_default();
    let mut picked = None;
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            caspar_widgets::ComboBox::from_id_salt(id)
                .border(warn)
                .selected_text(selected)
                .width(field_width(ui).unwrap_or(ui.available_width().max(80.0)))
                .show_ui(ui, |ui| {
                    for (i, item) in items.iter().enumerate() {
                        if ui.selectable_label(*index == i as i32, item).clicked()
                            && *index != i as i32
                        {
                            picked = Some(i as i32);
                        }
                    }
                })
        })
        .inner;
    probe(ui, &response.response);
    if picked.is_none() && enabled {
        picked = combo_keys(ui, &response.response, items.len(), *index);
    }
    if let Some(i) = picked {
        *index = i;
    }
    picked
}

/// `QComboBox::keyPressEvent` on the closed, focused box: Up and Down pick
/// the item before or after the current one (no wrap), Home and End the
/// first and last; the list stays closed. egui's combo box only opens its
/// list, and its arrows move the focus to the next field, so the Inspector's
/// Server, Transition and the other lists needed the mouse (found by the
/// keyboard-only show, work item 358).
pub fn combo_keys(ui: &egui::Ui, button: &egui::Response, count: usize, index: i32) -> Option<i32> {
    if count == 0 || !button.has_focus() || egui::Popup::is_any_open(ui.ctx()) {
        return None;
    }
    let (up, down, home, end) = ui.input(|i| {
        let plain = !i.modifiers.any();
        (
            plain && i.key_pressed(egui::Key::ArrowUp),
            plain && i.key_pressed(egui::Key::ArrowDown),
            plain && i.key_pressed(egui::Key::Home),
            plain && i.key_pressed(egui::Key::End),
        )
    });
    if !(up || down || home || end) {
        return None;
    }
    // The arrows are the box's, not a move to the next field.
    ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
    let last = count as i32 - 1;
    let next = if home {
        0
    } else if end {
        last
    } else if index < 0 {
        // No current item: Qt's first press takes the first one.
        0
    } else if down {
        (index + 1).min(last)
    } else {
        (index - 1).max(0)
    };
    (next != index).then_some(next)
}

/// A spin box. Returns true when the value changed.
pub fn spin(
    ui: &mut egui::Ui,
    value: &mut i32,
    min: i32,
    max: i32,
    suffix: &str,
    enabled: bool,
) -> bool {
    let response = ui.add_enabled(
        enabled,
        caspar_widgets::SpinBox::new(value)
            .wheel_needs_focus(true)
            .range(min..=max)
            .suffix(suffix),
    );
    probe(ui, &response);
    // The SpinBox puts Step up / Step down in its field's context menu.
    response.changed()
}

/// A spin box with an accessible name, for one with no label of its own
/// beside it (two spin boxes after one label).
pub fn spin_named(
    ui: &mut egui::Ui,
    value: &mut i32,
    min: i32,
    max: i32,
    enabled: bool,
    name: &str,
) -> bool {
    let response = ui
        .add_enabled(
            enabled,
            caspar_widgets::SpinBox::new(value)
                .wheel_needs_focus(true)
                .range(min..=max),
        )
        .accessible_name(name);
    probe(ui, &response);
    // The SpinBox puts Step up / Step down in its field's context menu.
    response.changed()
}

/// A spin box with a `setPrefix` text before the number.
pub fn spin_prefixed(
    ui: &mut egui::Ui,
    value: &mut i32,
    min: i32,
    max: i32,
    prefix: &str,
    enabled: bool,
) -> bool {
    let response = ui.add_enabled(
        enabled,
        caspar_widgets::SpinBox::new(value)
            .wheel_needs_focus(true)
            .range(min..=max)
            .prefix(prefix),
    );
    probe(ui, &response);
    // The SpinBox puts Step up / Step down in its field's context menu.
    response.changed()
}

/// A double spin box with Qt's rounding to `decimals`.
pub fn double_spin(
    ui: &mut egui::Ui,
    value: &mut f64,
    min: f64,
    max: f64,
    decimals: usize,
    step: f64,
    suffix: &str,
) -> bool {
    let response = ui.add(
        caspar_widgets::SpinBox::new(value)
            .wheel_needs_focus(true)
            .range(min..=max)
            .step(step)
            .decimals(decimals)
            .suffix(suffix),
    );
    // `QDoubleSpinBox`'s menu steps by `singleStep` too (work item 423):
    // the SpinBox's field menu does.
    probe(ui, &response);
    if response.changed() {
        *value = crate::widget_values::round_decimals(*value, decimals);
    }
    response.changed()
}

/// A slider without its own number (the spin box beside it shows that):
/// a `QSlider` under the Inspector's `WheelGuard`. Returns whether the value
/// changed (`valueChanged`).
pub fn slider(ui: &mut egui::Ui, value: &mut i32, min: i32, max: i32, enabled: bool) -> bool {
    slider_moved(ui, value, min, max, enabled).0
}

/// [`slider`] with the .ui file's own `singleStep` and `pageStep`.
pub fn slider_steps(
    ui: &mut egui::Ui,
    value: &mut i32,
    (min, max): (i32, i32),
    (single, page): (i32, i32),
) -> bool {
    let out = caspar_widgets::Slider::new(value, min, max)
        .single_step(single)
        .page_step(page)
        .wheel_needs_focus(true)
        .show(ui);
    probe(ui, &out.response);
    out.changed
}

/// [`slider`], also telling whether the handle was dragged (`sliderMoved`):
/// a click on the groove, the keys and the wheel move a slider without it.
pub fn slider_moved(
    ui: &mut egui::Ui,
    value: &mut i32,
    min: i32,
    max: i32,
    enabled: bool,
) -> (bool, bool) {
    let out = caspar_widgets::Slider::new(value, min, max)
        .enabled(enabled)
        .wheel_needs_focus(true)
        .show(ui);
    probe(ui, &out.response);
    (out.changed, out.moved)
}

/// A tick box that takes part in undo; returns whether it changed.
pub fn check(ui: &mut egui::Ui, value: &mut bool, text: &str, enabled: bool) -> bool {
    let response = ui.add_enabled(enabled, caspar_widgets::CheckBox::new(value, text));
    probe(ui, &response);
    response.changed()
}

/// Lays out `add` in the width left on the row after `room` points, so a
/// full-width field leaves space for the buttons that follow it in a
/// horizontal row. Filled to the end instead, the buttons are pushed past the
/// panel's edge, out of reach, and the panel grows wider every frame.
pub fn leaving<R>(ui: &mut egui::Ui, room: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let width = (ui.available_width() - room).max(40.0);
    ui.allocate_ui(egui::vec2(width, ui.spacing().interact_size.y), add)
        .inner
}

/// The space between a line edit's box and its text, sideways (border
/// included).
const LINE_EDIT_MARGIN_X: f32 = 4.0;
/// The same above and below: QLineEdit's 1 px vertical margin and the 1 px
/// border. One line of the client's font plus these is under 22, so the
/// style sheet's `min-height: 20px` (22 px with the border) decides, at every
/// scale, as for the spin and combo boxes.
const LINE_EDIT_MARGIN_Y: f32 = 2.0;

/// A line edit; `warn` draws the firebrick border.
pub fn line_edit(
    ui: &mut egui::Ui,
    text: &mut String,
    enabled: bool,
    warn: Option<egui::Color32>,
    hint: &str,
) -> egui::Response {
    let response = unprobed_line_edit(ui, text, enabled, warn, hint);
    probe(ui, &response);
    response
}

/// The line edit of an editable list (a `QComboBox` with `setEditable`):
/// a press in it is the line edit's undo field, the keys typed in it go to
/// the list's field `box_id`, which its drop-down button reports too
/// ([`crate::undo::probe_as`]).
pub fn combo_line_edit(
    ui: &mut egui::Ui,
    text: &mut String,
    enabled: bool,
    hint: &str,
    box_id: egui::Id,
) -> egui::Response {
    let response = unprobed_line_edit(ui, text, enabled, None, hint);
    crate::undo::probe_line_edit(ui, &response, box_id);
    response
}

fn unprobed_line_edit(
    ui: &mut egui::Ui,
    text: &mut String,
    enabled: bool,
    warn: Option<egui::Color32>,
    hint: &str,
) -> egui::Response {
    // A QLineEdit under the style sheets: `min-height: 20px` inside a 1 px
    // border, 22 px in all, with the text 4 px in from the box's edge (the
    // border, then QLineEdit's own 3 px). Without a margin egui would pad it
    // as a button (10 x 3), 24 px high with the text 10 px in.
    // `desired_width` is the whole box's width, margins included.
    let width = field_width(ui).unwrap_or(f32::INFINITY);
    let mut edit = caspar_common::text_field::TextField::singleline(text)
        .desired_width(width)
        .margin(egui::Margin::symmetric(
            LINE_EDIT_MARGIN_X as i8,
            LINE_EDIT_MARGIN_Y as i8,
        ))
        .min_size(egui::vec2(0.0, caspar_widgets::FIELD_HEIGHT));
    if !hint.is_empty() {
        edit = edit.hint_text(hint);
    }
    ui.scope(|ui| {
        // egui keeps a single line edit at least `interact_size.y` high,
        // which a form row sets to its own 24 px.
        ui.spacing_mut().interact_size.y = caspar_widgets::FIELD_HEIGHT;
        if let Some(colour) = warn {
            ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, colour);
            ui.visuals_mut().widgets.hovered.bg_stroke = egui::Stroke::new(1.0, colour);
        }
        ui.add_enabled(enabled, edit)
    })
    .inner
}

/// A button that takes part in undo; returns whether it was clicked.
pub fn button(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    let response = ui.add_enabled(enabled, egui::Button::new(text));
    probe(ui, &response);
    response.clicked()
}

/// A button with a tooltip (shown while disabled too).
pub fn button_tip(ui: &mut egui::Ui, text: &str, tip: &str, enabled: bool) -> bool {
    let response = ui
        .add_enabled(enabled, egui::Button::new(text))
        .qt_tooltip(tip);
    probe(ui, &response);
    response.clicked()
}

/// A 33x22 `QToolButton` that the application style sheet gives an
/// `image: url(...)` and a `:hover` image (the Add/Remove device buttons),
/// in the theme's button colours. Its tip is also its accessible name.
pub fn image_button(ui: &mut egui::Ui, image: &str, hover_image: &str, tip: &str) -> bool {
    let look = caspar_common::images::ToolButtonLook::from_visuals(ui.visuals());
    let response = caspar_common::images::tool_button(
        ui,
        true,
        egui::vec2(33.0, 22.0),
        image,
        hover_image,
        tip,
        look,
    );
    probe(ui, &response);
    response.clicked()
}

/// A 40x20 `QToolButton` on the dark box its own style sheet sets
/// (`rgba(50, 50, 50, 200)`, 1 px `rgba(70, 70, 70, 200)` border, 3 px
/// corners, lighter on hover), with the original's picture and its hover
/// picture: the invoke rows', Simple Inspector's and template data's
/// Add/Remove buttons.
pub fn dark_image_button(ui: &mut egui::Ui, image: &str, hover_image: &str, tip: &str) -> bool {
    let look = caspar_common::images::ToolButtonLook {
        fill: egui::Color32::from_rgba_unmultiplied(50, 50, 50, 200),
        hover_fill: egui::Color32::from_rgba_unmultiplied(70, 70, 70, 200),
        border: egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(70, 70, 70, 200)),
        rounding: 3.0,
    };
    let response = caspar_common::images::tool_button(
        ui,
        true,
        egui::vec2(40.0, 20.0),
        image,
        hover_image,
        tip,
        look,
    );
    probe(ui, &response);
    response.clicked()
}

/// A right-aligned field label, as the .ui files lay them out.
pub fn label(ui: &mut egui::Ui, text: &str, enabled: bool) {
    ui.add_enabled(enabled, egui::Label::new(text));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line edit is a QLineEdit box: one line and 2 px above and below,
    /// never under 22 (exactly 22 with the client's 12 px Open Sans, as the
    /// combo and spin boxes beside it, at every scale), and not egui's button
    /// padding.
    #[test]
    fn line_edits_are_as_high_as_the_style_sheets_say() {
        for size in [8.0, 12.0, 20.0] {
            let ctx = egui::Context::default();
            ctx.global_style_mut(|style| {
                for font in style.text_styles.values_mut() {
                    font.size = size;
                }
            });
            let mut rect = egui::Rect::NOTHING;
            let mut row = 0.0;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                row = ui.text_style_height(&egui::TextStyle::Body);
                let mut text = String::from("AMB");
                rect =
                    field_of_width(ui, 300.0, |ui| line_edit(ui, &mut text, true, None, "")).rect;
            });
            output.textures_delta.clear();
            let want = (row + 2.0 * LINE_EDIT_MARGIN_Y).max(caspar_widgets::FIELD_HEIGHT);
            assert_eq!(rect.height(), want.round(), "{size} px text");
            assert_eq!(rect.width(), 300.0);
        }
    }

    /// Draws a combo over `items` at `index` with the keyboard on it and
    /// `key` pressed; returns the index after.
    fn press(items: &[&str], index: i32, key: egui::Key) -> i32 {
        let ctx = egui::Context::default();
        let items: Vec<String> = items.iter().map(|s| s.to_string()).collect();
        let mut index = index;
        let mut button = None;
        let event = |key| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        for frame in 0..4 {
            let events = match frame {
                // Tab: the combo's button is the only Tab stop.
                1 => vec![event(egui::Key::Tab)],
                3 => vec![event(key)],
                _ => vec![],
            };
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                combo(ui, "server", &items, &mut index, true);
                if frame == 2 {
                    button = ui.ctx().memory(|m| m.focused());
                }
            });
            out.textures_delta.clear();
        }
        assert!(button.is_some(), "the combo had the keyboard");
        index
    }

    #[test]
    fn arrows_pick_the_next_item_of_a_closed_combo_like_qcombobox() {
        // Work item 358: the Inspector's Server list needed the mouse.
        let items = ["", "Venue", "Backup"];
        assert_eq!(press(&items, 0, egui::Key::ArrowDown), 1);
        assert_eq!(press(&items, 1, egui::Key::ArrowUp), 0);
        assert_eq!(press(&items, 2, egui::Key::ArrowDown), 2, "no wrap");
        assert_eq!(press(&items, 0, egui::Key::ArrowUp), 0, "no wrap");
        assert_eq!(press(&items, 0, egui::Key::End), 2);
        assert_eq!(press(&items, 2, egui::Key::Home), 0);
        assert_eq!(
            press(&items, -1, egui::Key::ArrowDown),
            0,
            "none current: the first"
        );
    }
}
