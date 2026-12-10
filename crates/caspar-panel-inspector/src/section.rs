//! What every Inspector section shares: the selection it reads, the events it
//! receives and sends, and the small input helpers that report to undo.

use crate::deps::{InspectorEvent, InspectorHost, ItemId, ItemKind, LibraryItem, Value};
use crate::undo::probe;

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

/// A combo box over `items` whose current index is `index` (-1: none, shown
/// empty). Returns the newly picked index.
pub fn combo(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    items: &[String],
    index: &mut i32,
    enabled: bool,
) -> Option<i32> {
    let selected = usize::try_from(*index)
        .ok()
        .and_then(|i| items.get(i))
        .cloned()
        .unwrap_or_default();
    let mut picked = None;
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            egui::ComboBox::from_id_salt(id)
                .selected_text(selected)
                .width(ui.available_width().max(80.0))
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
    if let Some(i) = picked {
        *index = i;
    }
    picked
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
        egui::DragValue::new(value)
            .range(min..=max)
            .suffix(suffix.to_string()),
    );
    probe(ui, &response);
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
        .add_enabled(enabled, egui::DragValue::new(value).range(min..=max))
        .accessible_name(name);
    probe(ui, &response);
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
        egui::DragValue::new(value)
            .range(min..=max)
            .prefix(prefix.to_string()),
    );
    probe(ui, &response);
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
        egui::DragValue::new(value)
            .range(min..=max)
            .speed(step)
            .fixed_decimals(decimals)
            .suffix(suffix.to_string()),
    );
    probe(ui, &response);
    if response.changed() {
        *value = crate::qt::round_decimals(*value, decimals);
    }
    response.changed()
}

/// A slider without its own number (the spin box beside it shows that).
pub fn slider(ui: &mut egui::Ui, value: &mut i32, min: i32, max: i32, enabled: bool) -> bool {
    let response = ui.add_enabled(
        enabled,
        egui::Slider::new(value, min..=max.max(min)).show_value(false),
    );
    probe(ui, &response);
    response.changed()
}

/// A tick box that takes part in undo; returns whether it changed.
pub fn check(ui: &mut egui::Ui, value: &mut bool, text: &str, enabled: bool) -> bool {
    let response = ui.add_enabled(enabled, egui::Checkbox::new(value, text));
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

/// A line edit; `warn` draws the firebrick border.
pub fn line_edit(
    ui: &mut egui::Ui,
    text: &mut String,
    enabled: bool,
    warn: Option<egui::Color32>,
    hint: &str,
) -> egui::Response {
    let mut edit = egui::TextEdit::singleline(text).desired_width(f32::INFINITY);
    if !hint.is_empty() {
        edit = edit.hint_text(hint);
    }
    let response = ui
        .scope(|ui| {
            if let Some(colour) = warn {
                ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, colour);
                ui.visuals_mut().widgets.hovered.bg_stroke = egui::Stroke::new(1.0, colour);
            }
            ui.add_enabled(enabled, edit)
        })
        .inner;
    probe(ui, &response);
    response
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
        .on_hover_text(tip)
        .on_disabled_hover_text(tip);
    probe(ui, &response);
    response.clicked()
}

/// A right-aligned field label, as the .ui files lay them out.
pub fn label(ui: &mut egui::Ui, text: &str, enabled: bool) {
    ui.add_enabled(enabled, egui::Label::new(text));
}
