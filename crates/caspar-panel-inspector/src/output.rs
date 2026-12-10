//! `InspectorOutputWidget`: server, target, channel, layer, delay, duration,
//! GPI and remote triggering of the selected item. It is the one section shown
//! for every item, and the one whose edits go to every selected item at once.

use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
use std::collections::HashMap;

use crate::host::{InspectorEvent, ItemId, ItemKind, LibraryItem, ListKind, Value};
use crate::section::{self, Ctx, Section, DARKORANGE, FIREBRICK};
use qtcompat::color::q_round;
use qtcompat::q_bound as bound;

/// The channel a new item plays on.
pub const DEFAULT_CHANNEL: i32 = 1;
/// The video layer a new item plays on.
pub const DEFAULT_VIDEOLAYER: i32 = 10;
/// The default delay.
pub const DEFAULT_DELAY: i32 = 0;
/// The default duration.
pub const DEFAULT_DURATION: i32 = 0;
/// Delay and duration counted in frames.
pub const DELAY_IN_FRAMES: &str = "Frames";
/// Delay and duration counted in milliseconds.
pub const DELAY_IN_MILLISECONDS: &str = "Milliseconds";

/// The remote trigger id's tooltip.
pub const REMOTE_TRIGGER_TOOLTIP: &str =
    "OSC path: /control/UID/play (send integer 1 to trigger). Commands: play, playnow, stop, load, pause, next, update, invoke, preview, clear";

/// A delay or duration converted when its unit is toggled.
pub fn convert_unit(value: i32, to_frames: bool, fps: f64) -> i32 {
    if value <= 0 {
        return value;
    }
    if to_frames {
        q_round(value as f64 * fps / 1000.0)
    } else {
        q_round(value as f64 * 1000.0 / fps)
    }
}

/// Which fields an item type leaves live, and what the others show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutputRules {
    /// The server field is live.
    pub device: bool,
    /// The target field is live.
    pub target: bool,
    /// The channel field is live.
    pub channel: bool,
    /// The video layer field is live.
    pub videolayer: bool,
    /// The delay field is live.
    pub delay: bool,
    /// The duration field is live.
    pub duration: bool,
    /// The GPI fields are live.
    pub gpi: bool,
    /// The remote trigger fields are live.
    pub remote: bool,
    /// Delay and duration are always in milliseconds.
    pub force_milliseconds: bool,
    /// Fields shown at their default because they mean nothing for the type.
    pub reset_device: bool,
    /// The target shows its default.
    pub reset_target: bool,
    /// The channel shows its default.
    pub reset_channel: bool,
    /// The video layer shows its default.
    pub reset_videolayer: bool,
    /// The delay shows its default.
    pub reset_delay: bool,
    /// The duration shows its default.
    pub reset_duration: bool,
    /// The trigger fields show their defaults.
    pub reset_triggers: bool,
}

/// The type switch in `rundownItemSelected`.
pub fn output_rules(kind: ItemKind) -> OutputRules {
    use ItemKind as K;
    let all = OutputRules {
        device: true,
        target: true,
        channel: true,
        videolayer: true,
        delay: true,
        duration: true,
        gpi: true,
        remote: true,
        ..Default::default()
    };
    match kind {
        K::FileRecorder => OutputRules {
            target: false,
            videolayer: false,
            reset_target: true,
            reset_videolayer: true,
            ..all
        },
        K::Commit | K::Print => OutputRules {
            target: false,
            videolayer: false,
            duration: false,
            reset_target: true,
            reset_videolayer: true,
            reset_duration: true,
            ..all
        },
        K::Grid => OutputRules {
            target: false,
            videolayer: false,
            reset_videolayer: true,
            ..all
        },
        K::Group => OutputRules {
            device: false,
            target: false,
            channel: false,
            videolayer: false,
            delay: false,
            duration: false,
            force_milliseconds: true,
            reset_device: true,
            reset_target: true,
            reset_channel: true,
            reset_videolayer: true,
            reset_delay: true,
            ..all
        },
        K::GpiOutput | K::OscOutput | K::HttpGet | K::HttpPost | K::Playout => OutputRules {
            device: false,
            target: false,
            channel: false,
            videolayer: false,
            duration: false,
            force_milliseconds: true,
            reset_device: true,
            reset_target: true,
            reset_channel: true,
            reset_videolayer: true,
            reset_duration: true,
            ..all
        },
        K::Separator | K::Gateway => OutputRules {
            device: false,
            target: false,
            channel: false,
            videolayer: false,
            delay: false,
            duration: false,
            gpi: false,
            remote: false,
            reset_device: true,
            reset_target: true,
            reset_channel: true,
            reset_videolayer: true,
            reset_delay: true,
            reset_duration: true,
            reset_triggers: true,
            ..all
        },
        K::Custom => OutputRules {
            target: false,
            channel: false,
            videolayer: false,
            reset_target: true,
            reset_channel: true,
            reset_videolayer: true,
            ..all
        },
        K::ClearOutput | K::Reset => OutputRules {
            target: false,
            duration: false,
            reset_target: true,
            reset_duration: true,
            ..all
        },
        K::DeckLinkInput
        | K::NdiInput
        | K::BlendMode
        | K::Brightness
        | K::Contrast
        | K::Clip
        | K::Crop
        | K::Fill
        | K::Perspective
        | K::Rotation
        | K::Anchor
        | K::Keyer
        | K::Levels
        | K::Opacity
        | K::Saturation
        | K::Volume
        | K::SolidColor
        | K::FadeToBlack
        | K::Html
        | K::RouteChannel
        | K::RouteVideolayer
        | K::Chroma => OutputRules {
            target: false,
            reset_target: true,
            ..all
        },
        _ => all,
    }
}

/// The library kind an item type draws its target names from. An image
/// scroller offers stills; anything else offers nothing.
pub fn target_kind(item_type: &str) -> Option<&'static str> {
    use crate::host::rundown_type as R;
    match item_type {
        R::MOVIE => Some(R::MOVIE),
        R::AUDIO => Some(R::AUDIO),
        R::TEMPLATE => Some(R::TEMPLATE),
        R::STILL | R::IMAGESCROLLER => Some(R::STILL),
        _ => None,
    }
}

#[derive(Default)]
/// The Output section: server, channel, layer, delay, duration and triggers.
pub struct OutputSection {
    item: Option<ItemId>,
    model: Option<LibraryItem>,
    all: Vec<ItemId>,
    force_milliseconds: bool,
    library_filter: String,
    target_names: HashMap<String, Vec<String>>,
    devices: Vec<String>,

    device_index: i32,
    device_enabled: bool,
    targets: Vec<String>,
    target_text: String,
    target_previous: String,
    target_enabled: bool,
    channel: i32,
    channel_max: i32,
    channel_enabled: bool,
    videolayer: i32,
    videolayer_enabled: bool,
    delay: i32,
    delay_enabled: bool,
    duration: i32,
    duration_enabled: bool,
    allow_gpi: bool,
    gpi_enabled: bool,
    allow_remote: bool,
    remote_enabled: bool,
    remote_id: String,
    remote_id_enabled: bool,
    bank: String,
    delay_unit: String,
    duration_unit: String,
    delay_unit_enabled: bool,
    duration_unit_enabled: bool,
    units_visible: bool,
}

impl OutputSection {
    /// An empty section.
    pub fn new() -> Self {
        Self {
            channel: 1,
            channel_max: 99,
            videolayer: 0,
            delay_unit: "ms".into(),
            duration_unit: "ms".into(),
            device_index: -1,
            ..Default::default()
        }
    }

    /// The server list (`DeviceManager`'s non-shadow devices), refilled when a
    /// server is added or removed.
    pub fn devices_changed(&mut self, cx: &Ctx) {
        let current = self.device_text();
        self.devices = cx.host.list(ListKind::Device);
        self.device_index = self
            .devices
            .iter()
            .position(|d| *d == current)
            .map(|i| i as i32)
            .unwrap_or(-1);
    }

    fn device_text(&self) -> String {
        usize::try_from(self.device_index)
            .ok()
            .and_then(|i| self.devices.get(i))
            .cloned()
            .unwrap_or_default()
    }

    fn disable_all(&mut self) {
        self.device_enabled = false;
        self.target_enabled = false;
        self.channel_enabled = false;
        self.videolayer_enabled = false;
        self.delay_enabled = false;
        self.duration_enabled = false;
        self.gpi_enabled = false;
        self.remote_enabled = false;
        self.remote_id_enabled = false;
        self.delay_unit.clear();
        self.duration_unit.clear();
        self.units_visible = false;
    }

    fn current_fps(&self, cx: &Ctx) -> f64 {
        if self.model.is_none() {
            return 50.0;
        }
        let device = self.device_text();
        if device.is_empty() || self.channel <= 0 {
            return 50.0;
        }
        let formats = cx
            .host
            .device(&device)
            .map(|d| d.channel_formats)
            .unwrap_or_default();
        let formats: Vec<&str> = formats.split(',').collect();
        if self.channel as usize > formats.len() {
            return 50.0;
        }
        let fps = crate::host::format_fps(&cx.host.format(formats[self.channel as usize - 1]));
        if fps > 0.0 {
            fps
        } else {
            50.0
        }
    }

    fn update_unit_buttons(&mut self, cx: &Ctx) {
        if self.force_milliseconds {
            self.delay_unit = "ms".into();
            self.duration_unit = "ms".into();
            self.delay_unit_enabled = false;
            self.duration_unit_enabled = false;
        } else {
            let unit = |name: &str| {
                if cx.host.config(name) == DELAY_IN_FRAMES {
                    "fr"
                } else {
                    "ms"
                }
            };
            self.delay_unit = unit("DelayType").into();
            self.duration_unit = unit("DurationUnit").into();
            self.delay_unit_enabled = self.delay_enabled;
            self.duration_unit_enabled = self.duration_enabled;
        }
    }

    fn toggle_unit(&mut self, cx: &mut Ctx, duration: bool) {
        if cx.alive(self.item).is_none() || self.force_milliseconds {
            return;
        }
        let config = if duration {
            "DurationUnit"
        } else {
            "DelayType"
        };
        let current = cx.host.config(config);
        // An unset unit is milliseconds, as the button shows it (nick's
        // decision Q12; the original switched an unset unit to milliseconds).
        let to_frames = current != DELAY_IN_FRAMES;
        let new_unit = if to_frames {
            DELAY_IN_FRAMES
        } else {
            DELAY_IN_MILLISECONDS
        };
        let fps = self.current_fps(cx);
        let value = if duration { self.duration } else { self.delay };
        let new_value = convert_unit(value, to_frames, fps);
        cx.host.set_config(config, new_unit);
        if !duration {
            cx.host.invalidate_config_cache();
        }
        let text = if new_unit == DELAY_IN_FRAMES {
            "fr"
        } else {
            "ms"
        };
        if duration {
            self.duration_unit = text.into();
            self.duration = bound(0, new_value, 999_999_999);
        } else {
            self.delay_unit = text.into();
            self.delay = bound(0, new_value, 999_999_999);
        }
        let property = if duration { "duration" } else { "delay" };
        let value = if duration { self.duration } else { self.delay };
        for item in self.all.clone() {
            if cx.host.kind(item).is_some() {
                cx.set(item, property, Value::Int(value));
            }
        }
        cx.fire(InspectorEvent::UnitSettingsChanged);
    }

    fn fill_target_combo(&mut self, cx: &Ctx, item_type: &str, device_name: &str) {
        self.targets.clear();
        let Some(model) = self.model.clone() else {
            return;
        };
        let device_name = if device_name.is_empty() {
            model.device_name.clone()
        } else {
            device_name.to_string()
        };
        let device = if device_name.is_empty() {
            None
        } else {
            cx.host.device(&device_name)
        };
        if let (Some(device), Some(kind)) = (device, target_kind(item_type)) {
            let key = format!("{}|{}", device.id, kind);
            let names = self
                .target_names
                .entry(key)
                .or_insert_with(|| cx.host.library_names(device.id, kind))
                .clone();
            self.targets = names;
        }
        // setCurrentIndex(findText(name)): the edit text follows the index.
        self.target_text = if self.targets.contains(&model.name) {
            model.name.clone()
        } else {
            String::new()
        };
    }

    fn device_warn(&self) -> Option<egui::Color32> {
        (self.device_enabled && self.device_text().is_empty()).then_some(FIREBRICK)
    }

    fn target_warn(&self) -> Option<egui::Color32> {
        if self.target_enabled && self.target_text.is_empty() {
            Some(FIREBRICK)
        } else if !self.library_filter.is_empty() && self.target_enabled {
            Some(DARKORANGE)
        } else {
            None
        }
    }

    fn bank_label(cx: &Ctx, item: ItemId) -> String {
        let bank = cx.get(item, "triggerBank").as_int();
        if bank > 0 {
            let hotkey = cx.host.config(&format!("HotkeyBank{bank}"));
            format!(
                "Bank {bank} ({})",
                if hotkey.is_empty() { "-" } else { &hotkey }
            )
        } else {
            String::new()
        }
    }

    /// `channelChanged`: the primary item first, then every other selected item.
    fn channel_edited(&mut self, cx: &mut Ctx, channel: i32) {
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        cx.set(item, "channel", Value::Int(channel));
        for other in self.all.clone() {
            if other != item && cx.host.kind(other).is_some() {
                cx.set(other, "channel", Value::Int(channel));
            }
        }
        cx.fire(InspectorEvent::ChannelChanged(channel));
    }

    fn set_all(&mut self, cx: &mut Ctx, property: &str, value: Value, include_primary: bool) {
        let primary = cx.alive(self.item);
        if include_primary {
            if let Some(item) = primary {
                cx.set(item, property, value.clone());
            }
        }
        // `allCommands` holds the shown item too when it is selected; only a
        // primary already written is skipped. (Skipping it always left Allow
        // GPI and Allow Remote Triggering unset on a single selected item.)
        for other in self.all.clone() {
            if include_primary && Some(other) == primary {
                continue;
            }
            if cx.host.kind(other).is_some() {
                cx.set(other, property, value.clone());
            }
        }
    }

    /// `deviceNameChanged`: the operator picked a server.
    fn device_picked(&mut self, cx: &mut Ctx) {
        let device_name = self.device_text();
        if device_name.is_empty() {
            return;
        }
        let Some(device) = cx.host.device(&device_name) else {
            return;
        };
        let count = device.channel_formats.split(',').count() as i32;
        let before = self.channel;
        self.channel_max = count;
        self.channel = bound(1, self.channel, count.max(1));
        if self.channel != before {
            let channel = self.channel;
            self.channel_edited(cx, channel);
        }
        let before = self.channel;
        if device.locked_channel > 0 && device.locked_channel <= self.channel_max {
            self.channel_enabled = false;
            self.channel = device.locked_channel;
        } else {
            self.channel_enabled = true;
            self.channel = bound(1, DEFAULT_CHANNEL, self.channel_max.max(1));
        }
        if self.channel != before {
            let channel = self.channel;
            self.channel_edited(cx, channel);
        }
        cx.fire(InspectorEvent::DeviceChanged(device_name));
    }

    fn target_edited(&mut self, cx: &mut Ctx) {
        cx.fire(InspectorEvent::TargetChanged(self.target_text.clone()));
        if let Some(model) = &self.model {
            if model.label == self.target_previous {
                cx.fire(InspectorEvent::LabelChanged(self.target_text.clone()));
            }
        }
    }
}

impl Section for OutputSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        if self.devices.is_empty() {
            self.devices_changed(cx);
        }
        self.item = None;
        let Some(sel) = cx.selection.cloned() else {
            return;
        };
        self.model = Some(sel.library.clone());
        self.all = sel.all.clone();
        self.force_milliseconds = false;
        let device = cx.host.device(&sel.library.device_name);

        self.device_enabled = true;
        self.target_enabled = true;
        self.channel_enabled = true;
        self.videolayer_enabled = true;
        self.delay_enabled = true;
        self.duration_enabled = true;
        self.gpi_enabled = true;
        self.remote_enabled = true;
        self.remote_id_enabled = true;
        self.units_visible = true;

        let item = sel.item;
        self.item = Some(item);
        let index = self
            .devices
            .iter()
            .position(|d| *d == sel.library.device_name)
            .map(|i| i as i32)
            .unwrap_or(-1);
        // A reasonable default: always allow channel selection.
        let mut channel_max = 8;
        if index != -1 {
            if let Some(device) = &device {
                let formats: Vec<&str> = device.channel_formats.split(',').collect();
                if formats.len() > 1 || (!formats.is_empty() && !formats[0].is_empty()) {
                    channel_max = formats.len() as i32;
                }
            }
        }
        let item_channel = cx.get(item, "baseChannel").as_int();
        channel_max = channel_max.max(item_channel);
        self.channel_max = channel_max;
        self.device_index = index;
        self.channel = bound(1, item_channel, channel_max.max(1));
        self.videolayer = bound(0, cx.get(item, "videolayer").as_int(), 99_999);
        self.delay = bound(0, cx.get(item, "delay").as_int(), 999_999_999);
        self.duration = bound(0, cx.get(item, "duration").as_int(), 999_999_999);
        self.allow_gpi = cx.get(item, "allowGpi").as_bool();
        self.allow_remote = cx.get(item, "allowRemoteTriggering").as_bool();
        self.remote_id = cx.get(item, "remoteTriggerId").as_text();
        self.bank = Self::bank_label(cx, item);
        if !self.allow_remote {
            self.remote_id_enabled = false;
        }
        self.fill_target_combo(cx, &sel.library.r#type, "");

        let rules = output_rules(sel.kind);
        self.device_enabled = rules.device;
        self.target_enabled = rules.target;
        self.channel_enabled = rules.channel;
        self.videolayer_enabled = rules.videolayer;
        self.delay_enabled = rules.delay;
        self.duration_enabled = rules.duration;
        self.gpi_enabled = rules.gpi;
        self.remote_enabled = rules.remote;
        if !rules.remote {
            self.remote_id_enabled = false;
        }
        self.force_milliseconds = rules.force_milliseconds;
        if rules.reset_device {
            self.device_index = -1;
        }
        if rules.reset_target {
            self.target_text.clear();
        }
        if rules.reset_channel {
            self.channel = bound(1, DEFAULT_CHANNEL, self.channel_max.max(1));
        }
        if rules.reset_videolayer {
            self.videolayer = DEFAULT_VIDEOLAYER;
        }
        if rules.reset_delay {
            self.delay = DEFAULT_DELAY;
        }
        if rules.reset_duration {
            self.duration = DEFAULT_DURATION;
        }
        if rules.reset_triggers {
            self.allow_gpi = false;
            self.allow_remote = false;
            self.remote_id.clear();
        }

        self.update_unit_buttons(cx);

        if let Some(device) = &device {
            if device.locked_channel > 0 && device.locked_channel <= self.channel_max {
                self.channel_enabled = false;
                self.channel = device.locked_channel;
                // The C++ calls the slot by hand, its signals being blocked.
                let channel = self.channel;
                self.channel_edited(cx, channel);
            }
        }
    }

    fn library_item_selected(&mut self, cx: &mut Ctx, library: &LibraryItem) {
        self.model = Some(library.clone());
        self.targets.clear();
        self.disable_all();
        self.device_index = self
            .devices
            .iter()
            .position(|d| *d == library.device_name)
            .map(|i| i as i32)
            .unwrap_or(-1);
        self.allow_gpi = false;
        self.allow_remote = false;
        self.remote_id.clear();
        self.bank.clear();
        self.fill_target_combo(cx, &library.r#type.clone(), "");
    }

    fn empty_rundown(&mut self, _cx: &mut Ctx) {
        self.model = None;
        self.targets.clear();
        self.target_text.clear();
        self.disable_all();
        self.device_index = -1;
        self.channel = DEFAULT_CHANNEL;
        self.videolayer = DEFAULT_VIDEOLAYER;
        self.delay = DEFAULT_DELAY;
        self.duration = DEFAULT_DURATION;
        self.allow_gpi = false;
        self.allow_remote = false;
        self.remote_id.clear();
        self.bank.clear();
    }

    fn label_changed(&mut self, _cx: &mut Ctx, label: &str) {
        // The C++ widgets share one LibraryModel, so a label typed in Metadata
        // is what targetChanged compares against; keep this copy in step.
        if let Some(model) = &mut self.model {
            model.label = label.to_string();
        }
    }

    fn device_changed(&mut self, cx: &mut Ctx, device: &str) {
        let Some(model) = self.model.clone() else {
            return;
        };
        if !device.is_empty() {
            self.fill_target_combo(cx, &model.r#type, device);
        }
    }

    fn library_changed(&mut self, cx: &mut Ctx) {
        // Stale whether or not an item is selected right now.
        self.target_names.clear();
        if let Some(model) = self.model.clone() {
            self.fill_target_combo(cx, &model.r#type, "");
        }
    }

    fn library_filter_changed(&mut self, _cx: &mut Ctx, filter: &str) {
        self.library_filter = filter.to_string();
    }

    fn bank_assignment_changed(&mut self, cx: &mut Ctx) {
        if let Some(item) = cx.alive(self.item) {
            self.bank = Self::bank_label(cx, item);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        let unit_w = if self.units_visible {
            section::text_width(ui, "ms") + 2.0 * ui.spacing().button_padding.x
        } else {
            0.0
        };
        let layout = section::FormLayout::new(
            ui,
            [
                "Server",
                "Target",
                "Channel",
                "Video layer",
                "Delay",
                "Duration",
                "Bank",
            ],
            unit_w,
        );
        // Rows rather than an egui Grid: a row without a unit stretches over
        // the unit column, as the .ui file's fields do.
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                layout.label(ui, "Server", true);
                let devices = self.devices.clone();
                let warn = self.device_warn();
                ui.scope(|ui| {
                    if let Some(colour) = warn {
                        ui.visuals_mut().widgets.inactive.bg_stroke =
                            egui::Stroke::new(1.0, colour);
                    }
                    let picked = layout.wide(ui, |ui| {
                        section::combo(
                            ui,
                            "output-device",
                            &devices,
                            &mut self.device_index,
                            self.device_enabled,
                        )
                    });
                    if picked.is_some() {
                        self.device_picked(cx);
                    }
                });
            });
            ui.horizontal(|ui| {
                layout.label(ui, "Target", true);
                layout.wide(ui, |ui| {
                    // The line edit and its drop-down button share the field.
                    let edit_w =
                        layout.field_w + layout.unit_span - 22.0 - ui.spacing().item_spacing.x;
                    let pressed = ui.input(|i| i.pointer.any_pressed());
                    let warn = self.target_warn();
                    let response = section::field_of_width(ui, edit_w, |ui| {
                        section::line_edit(ui, &mut self.target_text, self.target_enabled, warn, "")
                    });
                    if pressed && response.is_pointer_button_down_on() {
                        self.target_previous = self.target_text.clone();
                    }
                    let mut changed = response.changed();
                    let targets = self.targets.clone();
                    ui.add_enabled_ui(self.target_enabled, |ui| {
                        let menu = caspar_common::menu::menu_button(ui, "\u{25be}", |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(300.0)
                                .show_qt(ui, |ui| {
                                    for name in &targets {
                                        if ui
                                            .selectable_label(*name == self.target_text, name)
                                            .clicked()
                                        {
                                            self.target_text = name.clone();
                                            changed = true;
                                            ui.close();
                                        }
                                    }
                                });
                        });
                        if pressed && menu.response.is_pointer_button_down_on() {
                            self.target_previous = self.target_text.clone();
                        }
                        // TargetComboBaseWidget is a QComboBox (item 428).
                        caspar_common::attention::combo_list_button(ui.ctx(), &menu);
                        let _ = menu.response.clone().accessible_name("Targets");
                        crate::undo::probe(ui, &menu.response);
                    });
                    if changed {
                        self.target_edited(cx);
                    }
                });
            });
            ui.horizontal(|ui| {
                layout.label(ui, "Channel", true);
                let channel_max = self.channel_max.max(1);
                if layout.wide(ui, |ui| {
                    section::spin(
                        ui,
                        &mut self.channel,
                        1,
                        channel_max,
                        "",
                        self.channel_enabled,
                    )
                }) {
                    let channel = self.channel;
                    self.channel_edited(cx, channel);
                }
            });
            ui.horizontal(|ui| {
                layout.label(ui, "Video layer", true);
                if layout.wide(ui, |ui| {
                    section::spin(
                        ui,
                        &mut self.videolayer,
                        0,
                        99_999,
                        "",
                        self.videolayer_enabled,
                    )
                }) {
                    let value = self.videolayer;
                    self.set_all(cx, "videolayer", Value::Int(value), true);
                    cx.fire(InspectorEvent::VideolayerChanged(value));
                }
            });
            ui.horizontal(|ui| {
                layout.label(ui, "Delay", true);
                if layout.field(ui, |ui| {
                    section::spin(ui, &mut self.delay, 0, 999_999_999, "", self.delay_enabled)
                }) {
                    let value = self.delay;
                    self.set_all(cx, "delay", Value::Int(value), true);
                }
                if self.units_visible
                    && section::button(ui, &self.delay_unit.clone(), self.delay_unit_enabled)
                {
                    self.toggle_unit(cx, false);
                }
            });
            ui.horizontal(|ui| {
                layout.label(ui, "Duration", true);
                if layout.field(ui, |ui| {
                    section::spin(
                        ui,
                        &mut self.duration,
                        0,
                        999_999_999,
                        "",
                        self.duration_enabled,
                    )
                }) {
                    let value = self.duration;
                    self.set_all(cx, "duration", Value::Int(value), true);
                }
                if self.units_visible
                    && section::button(ui, &self.duration_unit.clone(), self.duration_unit_enabled)
                {
                    self.toggle_unit(cx, true);
                }
            });
            ui.horizontal(|ui| {
                layout.label(ui, "", true);
                if section::check(ui, &mut self.allow_gpi, "Allow GPI", self.gpi_enabled) {
                    // Every selected item; the C++ loops over getAllCommands() only.
                    let on = self.allow_gpi;
                    self.set_all(cx, "allowGpi", Value::Bool(on), false);
                }
            });
            ui.horizontal(|ui| {
                layout.label(ui, "", true);
                if section::check(
                    ui,
                    &mut self.allow_remote,
                    "Allow Remote Triggering",
                    self.remote_enabled,
                ) {
                    let on = self.allow_remote;
                    self.set_all(cx, "allowRemoteTriggering", Value::Bool(on), false);
                    if let Some(item) = cx.alive(self.item) {
                        self.remote_id_enabled = cx.get(item, "allowRemoteTriggering").as_bool();
                    }
                    // Re-set each id so the rundown rows redraw their label.
                    for other in self.all.clone() {
                        if cx.host.kind(other).is_some() {
                            let id = cx.get(other, "remoteTriggerId");
                            cx.set(other, "remoteTriggerId", id);
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                layout
                    .label(ui, "\u{21e5}", self.remote_id_enabled)
                    .qt_tooltip("UID");
                let response = layout
                    .wide(ui, |ui| {
                        section::line_edit(
                            ui,
                            &mut self.remote_id,
                            self.remote_id_enabled,
                            None,
                            "",
                        )
                    })
                    .qt_tooltip(REMOTE_TRIGGER_TOOLTIP);
                if response.changed() {
                    if let Some(item) = cx.alive(self.item) {
                        cx.set(item, "remoteTriggerId", Value::Text(self.remote_id.clone()));
                    }
                }
            });
            ui.horizontal(|ui| {
                layout.label(ui, "Bank", true);
                ui.label(&self.bank);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_conversion_rounds_like_qt() {
        assert_eq!(convert_unit(1000, true, 50.0), 50);
        assert_eq!(convert_unit(30, true, 50.0), 2);
        assert_eq!(convert_unit(25, false, 50.0), 500);
        assert_eq!(convert_unit(1, false, 29.97), 33);
        assert_eq!(convert_unit(0, true, 50.0), 0);
    }

    // difference: db/missing-duration-unit-means-milliseconds
    #[test]
    fn an_unset_duration_unit_is_milliseconds_and_toggles_to_frames() {
        let mut host = crate::mock::MockHost::new();
        let id = host.add(ItemKind::Movie, "MOVIE", "clip", &[]);
        let selection = host.select(id);
        let mut section = OutputSection::new();
        let mut out = Vec::new();
        let mut cx = Ctx {
            host: &mut host,
            selection: Some(&selection),
            out: &mut out,
        };
        section.rundown_item_selected(&mut cx);
        assert_eq!(section.duration_unit, "ms");
        section.toggle_unit(&mut cx, true);
        assert_eq!(section.duration_unit, "fr");
        assert_eq!(host.config["DurationUnit"], DELAY_IN_FRAMES);
    }

    #[test]
    fn rules_by_type() {
        assert!(output_rules(ItemKind::Movie).target);
        let group = output_rules(ItemKind::Group);
        assert!(!group.device && !group.delay && group.gpi && group.force_milliseconds);
        let gateway = output_rules(ItemKind::Gateway);
        assert!(!gateway.gpi && !gateway.remote && gateway.reset_triggers);
        let print = output_rules(ItemKind::Print);
        assert!(print.device && !print.duration && print.reset_duration);
        assert!(!output_rules(ItemKind::Opacity).target);
        assert!(output_rules(ItemKind::Opacity).channel);
    }

    #[test]
    fn image_scrollers_offer_stills() {
        assert_eq!(target_kind("IMAGESCROLLER"), Some("STILL"));
        assert_eq!(target_kind("TEMPLATE"), Some("TEMPLATE"));
        assert_eq!(target_kind("GPIOUTPUT"), None);
    }

    // difference: panel-inspector/server-lists-come-from-host
    #[test]
    fn the_server_list_comes_from_the_host() {
        let mut host = crate::mock::MockHost::new();
        host.lists
            .insert(ListKind::Device, vec!["Backup".into(), "Studio".into()]);
        let id = host.add(ItemKind::Movie, "MOVIE", "clip", &[]);
        let selection = host.select(id);
        let mut section = OutputSection::new();
        let mut out = Vec::new();
        let mut cx = Ctx {
            host: &mut host,
            selection: Some(&selection),
            out: &mut out,
        };
        section.rundown_item_selected(&mut cx);
        assert_eq!(section.devices, ["Backup", "Studio"]);
        assert_eq!(section.device_text(), "Studio");

        // A server added or removed: the host's list again.
        host.lists.insert(ListKind::Device, vec!["Studio".into()]);
        let mut out = Vec::new();
        let cx = Ctx {
            host: &mut host,
            selection: Some(&selection),
            out: &mut out,
        };
        section.devices_changed(&cx);
        assert_eq!(section.devices, ["Studio"]);
        assert_eq!(section.device_index, 0);
    }

    // difference: panel-inspector/out-range-channel-lookups-guarded
    #[test]
    fn frames_on_a_channel_the_server_lacks_count_at_fifty() {
        let mut host = crate::mock::MockHost::new();
        let id = host.add(
            ItemKind::Movie,
            "MOVIE",
            "clip",
            &[("baseChannel", Value::Int(5))],
        );
        let selection = host.select(id);
        let mut section = OutputSection::new();
        let mut out = Vec::new();
        let mut cx = Ctx {
            host: &mut host,
            selection: Some(&selection),
            out: &mut out,
        };
        section.rundown_item_selected(&mut cx);
        // Studio has two channels.
        assert_eq!(section.channel, 5);
        assert_eq!(section.current_fps(&cx), 50.0);
    }
}
