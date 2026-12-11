//! The sections with logic of their own: metadata, simple mode, embedded
//! transform, gateway, group, HTTP GET/POST and NDI input.

use crate::host::{
    rundown_type, watch_folder_rules, InspectorEvent, ItemId, ItemKind, KeyValue, LibraryItem,
    ListKind, MediaInfo, Pending, TransformAnchor, TransformClip, TransformCrop, TransformData,
    TransformEntrance, TransformFill, Value,
};
use crate::key_value_dialog::{DialogOutcome, KeyValueDialog};
use crate::section::{self, Ctx, Section, DIM, FIREBRICK};
use caspar_common::qt_table::{Header, ItemView};
use caspar_common::tool_tip::QtToolTip;
use qtcompat::q_bound as bound;

// ---------------------------------------------------------------------------
// Metadata
// ---------------------------------------------------------------------------

/// The picture file dialog's filter: `Pictures (*.png *.jpg ...)`.
pub fn reference_filter() -> String {
    let patterns: Vec<String> = caspar_common::reference_image::file_suffixes()
        .iter()
        .map(|suffix| format!("*.{suffix}"))
        .collect();
    format!("Pictures ({})", patterns.join(" "))
}

/// `ReferenceImage::fromFile`, with the warning the C++ shows when the file is
/// not a picture.
pub fn read_reference(path: &str) -> Result<String, String> {
    let picture = caspar_common::reference_image::from_file(path);
    if picture.is_empty() {
        Err(format!(
            "{} could not be read as a picture.",
            file_name(path)
        ))
    } else {
        Ok(picture)
    }
}

/// `QFileInfo::fileName`: what follows the last separator.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// `QFileInfo::absolutePath` for a picked (absolute) file: the folder it is in.
fn parent_folder(path: &str) -> String {
    match path.rfind(['/', '\\']) {
        Some(0) => "/".to_string(),
        Some(i) => path[..i].to_string(),
        None => String::new(),
    }
}

/// `InspectorMetadataWidget`: label, what the media scanner found, reference
/// picture, operator note and fire-at time.
#[derive(Default)]
pub struct MetadataSection {
    model: Option<LibraryItem>,
    item: Option<ItemId>,
    label: String,
    label_enabled: bool,
    media: Option<MediaRequest>,
    media_text: Option<(String, bool)>,
    note: String,
    fire_at: String,
    fire_at_invalid: bool,
    /// The stored Fire at value last copied into `fire_at`.
    fire_at_shown: Option<String>,
    reference: Option<String>,
    reference_texture: Option<egui::TextureHandle>,
    capturing: bool,
    /// A warning box: title and text.
    warning: Option<(&'static str, String)>,
    /// `chooseReference`'s folder, remembered for the session: the next lower
    /// third is usually in the same folder.
    last_folder: String,
    /// Choose... was pressed for this item and its file dialog is up.
    choosing: Option<ItemId>,
}

#[derive(Clone, Debug, PartialEq)]
struct MediaRequest {
    device: String,
    name: String,
    still: bool,
}

/// The "Fire at" field's tooltip.
pub const FIRE_AT_TOOLTIP: &str =
    "A time of day this item plays at, every day - only while Rundown > Arm Time Triggers is on.";

impl MetadataSection {
    /// `chooseReference`: a picture file, read and stored as the item's
    /// reference picture, or a warning when it is not one. Asked again each
    /// frame while the file dialog is up.
    fn choose_reference(&mut self, cx: &mut Ctx, item: ItemId) {
        self.choosing = None;
        let path =
            match cx
                .host
                .choose_file("Reference Image", &self.last_folder, &reference_filter())
            {
                Pending::Waiting => {
                    self.choosing = Some(item);
                    return;
                }
                Pending::Ready(None) => return,
                Pending::Ready(Some(path)) => path,
            };
        if path.is_empty() {
            return;
        }
        self.last_folder = parent_folder(&path);
        match read_reference(&path) {
            Ok(picture) => {
                if cx.alive(Some(item)).is_some() {
                    cx.set(item, "referenceImage", Value::Text(picture));
                }
            }
            Err(problem) => self.warning = Some(("Reference Image", problem)),
        }
    }
    fn show_media(&mut self, cx: &mut Ctx, device: &str, name: &str, kind: &str) {
        if kind != rundown_type::MOVIE && kind != rundown_type::STILL {
            self.hide_media();
            return;
        }
        // Answers can arrive after another item is selected; only the last asked is shown.
        self.media = Some(MediaRequest {
            device: device.into(),
            name: name.into(),
            still: kind == rundown_type::STILL,
        });
        self.media_text = Some(("Asking the server's scanner...".into(), false));
        // Asked now, as `MediaInfoClient::request` is called from the slot:
        // its server lookup (and the log line when there is no such server)
        // happens with the selection, not on the next frame.
        self.poll_media(cx);
    }

    /// The scanner's answer to the last question, once it is in.
    fn poll_media(&mut self, cx: &mut Ctx) {
        if let Some(request) = self.media.clone() {
            if let Pending::Ready(answer) =
                cx.host
                    .media_info(&request.device, &request.name, request.still)
            {
                self.media = None;
                match answer {
                    Some(MediaInfo { text, known }) if !text.is_empty() => {
                        self.media_text = Some((text, known))
                    }
                    _ => self.hide_media(),
                }
            }
        }
    }

    fn hide_media(&mut self) {
        self.media = None;
        self.media_text = None;
    }

    fn media_visible(&self) -> bool {
        self.media_text.is_some()
    }

    fn show_note(&mut self, cx: &Ctx) {
        if let Some(item) = cx.alive(self.item) {
            // Reload Fire at only when the stored value changes (selection, undo), so a
            // time being typed is not wiped by this per-frame refresh.
            let fire_at = cx.get(item, "fireAt").as_text();
            if self.fire_at_shown.as_deref() != Some(fire_at.as_str()) {
                self.fire_at_invalid = false;
                self.fire_at = fire_at.clone();
                self.fire_at_shown = Some(fire_at);
            }
            let note = cx.get(item, "note").as_text();
            // Set only when it differs, so typing is never interrupted by its own echo.
            if self.note != note {
                self.note = note;
            }
        }
    }

    fn save_fire_at(&mut self, cx: &mut Ctx) {
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        let typed = self.fire_at.trim().to_string();
        let time = cx.host.normalise_time(&typed);
        if !typed.is_empty() && time.is_empty() {
            // Not saved: a time the client cannot read would never fire.
            self.fire_at_invalid = true;
            return;
        }
        self.fire_at_invalid = false;
        cx.set(item, "fireAt", Value::Text(time.clone()));
        if self.fire_at != time {
            self.fire_at = time;
        }
    }
}

impl Section for MetadataSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        let Some(sel) = cx.selection.cloned() else {
            return;
        };
        self.model = Some(sel.library.clone());
        self.label_enabled = true;
        self.label = sel
            .library
            .label
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();
        self.show_media(
            cx,
            &sel.library.device_name,
            &sel.library.name,
            &sel.library.r#type,
        );
        self.item = Some(sel.item);
        self.reference = None;
        self.note.clear();
        self.fire_at_shown = None;
        self.show_note(cx);
    }

    fn library_item_selected(&mut self, _cx: &mut Ctx, library: &LibraryItem) {
        self.item = None;
        self.model = Some(library.clone());
        self.label_enabled = false;
        self.label.clear();
        self.hide_media();
    }

    fn empty_rundown(&mut self, _cx: &mut Ctx) {
        self.item = None;
        self.hide_media();
        self.label_enabled = false;
        self.label.clear();
    }

    fn label_changed(&mut self, _cx: &mut Ctx, label: &str) {
        // A label set elsewhere in the Inspector shows here too, without a second change.
        if self.label != label {
            self.label = label.to_string();
        }
    }

    fn target_changed(&mut self, cx: &mut Ctx, target: &str) {
        if let Some(model) = self.model.clone() {
            if self.media_visible() {
                self.show_media(cx, &model.device_name, target, &model.r#type);
            }
        }
    }

    fn device_changed(&mut self, cx: &mut Ctx, device: &str) {
        if let Some(model) = self.model.clone() {
            if self.media_visible() && !device.is_empty() {
                self.show_media(cx, device, &model.name, &model.r#type);
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        self.poll_media(cx);
        let item = cx.alive(self.item);
        let layout =
            section::FormLayout::new(ui, ["Label", "Media", "Reference", "Notes", "Fire at"], 0.0);
        egui::Grid::new("inspector-metadata").num_columns(2).show(ui, |ui| {
            layout.label(ui, "Label", true);
            let response = layout.field(ui, |ui| section::line_edit(ui, &mut self.label, self.label_enabled, None, ""));
            if response.changed() {
                cx.fire(InspectorEvent::LabelChanged(self.label.clone()));
            }
            ui.end_row();

            if let Some((text, known)) = &self.media_text {
                layout.label(ui, "Media", true);
                let colour = if *known { ui.visuals().text_color() } else { DIM };
                // labelMedia: Qt::TextSelectableByMouse.
                ui.add(egui::Label::new(egui::RichText::new(text).color(colour)).selectable(true)).qt_tooltip("What the server's media scanner found for this file.");
                ui.end_row();
            }

            if let Some(item) = item {
                // AlignRight | AlignTop in its 72 px row.
                ui.allocate_ui_with_layout(egui::vec2(layout.label_w, 72.0), egui::Layout::top_down(egui::Align::Max), |ui| {
                    ui.set_min_size(egui::vec2(layout.label_w, 72.0));
                    layout.label(ui, "Reference", true).qt_tooltip("A picture of what this item puts on air, shown when you hover its row in the rundown.");
                });
                // The row is a plain QWidget (the style sheet's QWidget fill)
                // with a QHBoxLayout: the 128 x 72 picture, Choose..., From
                // Preview and Clear at the top, then a stretch.
                let (row, _) = ui.allocate_exact_size(egui::vec2(layout.field_w, 72.0), egui::Sense::hover());
                ui.painter().rect_filled(row, 0.0, section::widget_fill(ui.ctx()));
                let size = egui::vec2(128.0, 72.0);
                let picture_rect = egui::Rect::from_min_size(row.min, size);
                let picture = cx.get(item, "referenceImage").as_text();
                if self.reference.as_deref() != Some(picture.as_str()) {
                    self.reference = Some(picture.clone());
                    self.reference_texture =
                        cx.host.reference_preview(&picture).map(|image| ui.ctx().load_texture("inspector-reference", image, egui::TextureOptions::LINEAR));
                }
                match &self.reference_texture {
                    Some(texture) => {
                        // `ReferenceImage::tooltip`: the picture again, fitted into the hover frame.
                        let [w, h] = texture.resolution();
                        let (hw, hh) = caspar_common::reference_image::hover_size(Some((w as i32, h as i32)));
                        ui.put(picture_rect.shrink(1.0), egui::Image::new(texture).fit_to_exact_size(size - egui::vec2(2.0, 2.0)))
                            .qt_tooltip_ui(&caspar_common::reference_image::tooltip_html(&picture), |ui| {
                                ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(hw as f32, hh as f32)));
                            });
                    }
                    None => {
                        // The picture's frame, empty: the QLabel's own style
                        // sheet, rgba(0, 0, 0, 60) inside a 1 px rgba(90, 90, 90, 160) border.
                        let response = ui.interact(picture_rect, ui.scope_id().with("reference-picture"), egui::Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(picture_rect, 0.0, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 60));
                        painter.rect_stroke(picture_rect, 0.0, egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(90, 90, 90, 160)), egui::StrokeKind::Inside);
                        painter.text(
                            picture_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "No picture",
                            egui::TextStyle::Small.resolve(ui.style()),
                            DIM,
                        );
                        response.qt_tooltip("Choose a picture, or drop a picture file onto the row in the rundown.");
                    }
                }
                let capture_text = if self.capturing { "Taking..." } else { "From Preview" };
                let slots = reference_button_slots(
                    layout.field_w,
                    size.x,
                    [
                        caspar_widgets::Button::hint_width(ui, "Choose..."),
                        caspar_widgets::Button::hint_width(ui, capture_text),
                        caspar_widgets::Button::hint_width(ui, "Clear"),
                    ],
                );
                let place = |ui: &mut egui::Ui, slot: usize, text: &str, tip: Option<&str>, enabled: bool| -> bool {
                    let (x, w) = slots[slot];
                    let rect = egui::Rect::from_min_size(row.min + egui::vec2(x, 0.0), egui::vec2(w, 72.0));
                    // Squeezed off the row's end, the button is cut there.
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Min)));
                    child.set_clip_rect(row.intersect(ui.clip_rect()));
                    let response = child.add_enabled(enabled, caspar_widgets::Button::new(text).width(w));
                    let response = match tip {
                        Some(tip) => response.qt_tooltip(tip),
                        None => response,
                    };
                    crate::undo::probe(&child, &response);
                    response.clicked()
                };
                if place(ui, 0, "Choose...", Some("Pick a picture file. You can also drop a picture file onto the row in the rundown."), true) {
                    self.choose_reference(cx, item);
                } else if let Some(asked) = self.choosing {
                    self.choose_reference(cx, asked);
                }
                if place(ui, 1, capture_text, Some("Take the picture from the server's preview channel - by NDI, or a still the server writes (Settings > General > Reference picture from preview)."), !self.capturing) {
                    self.capturing = true;
                }
                let has_picture = self.reference_texture.is_some();
                if place(ui, 2, "Clear", None, has_picture) {
                    cx.set(item, "referenceImage", Value::Text(String::new()));
                }
                ui.end_row();

                if self.capturing {
                    let device = self.model.as_ref().map(|m| m.device_name.clone()).unwrap_or_default();
                    let channel = cx.get(item, "channel").as_int();
                    if let Pending::Ready((picture, problem, how)) = cx.host.capture_reference(&device, channel) {
                        self.capturing = false;
                        if picture.is_empty() {
                            self.warning = Some(("Reference Picture", problem));
                        } else {
                            cx.set(item, "referenceImage", Value::Text(picture));
                            cx.fire(InspectorEvent::Statusbar(format!("Reference picture taken from {how}"), 4000));
                        }
                    }
                }

                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    layout.label(ui, "Notes", true).qt_tooltip("A note for whoever runs this rundown, shown when you hover the row.");
                });
                self.show_note(cx);
                // textNote->setTabChangesFocus(true): Tab leaves the note.
                let response = ui.add(
                    caspar_common::text_field::TextField::multiline(&mut self.note)
                        .hint_text("A note for the operator, e.g. wait for the applause")
                        .tab_changes_focus(true)
                        .desired_rows(3)
                        .desired_width(layout.field_w - 8.0),
                );
                crate::undo::probe(ui, &response);
                if response.changed() {
                    cx.set(item, "note", Value::Text(self.note.clone()));
                }
                ui.end_row();

                layout.label(ui, "Fire at", true).qt_tooltip(FIRE_AT_TOOLTIP);
                let warn = self.fire_at_invalid.then_some(egui::Color32::from_rgb(220, 60, 60));
                let tip = if self.fire_at_invalid { "Not a time of day - write it as hh:mm:ss or hh:mm, e.g. 19:59:50." } else { FIRE_AT_TOOLTIP };
                let response = layout.field(ui, |ui| section::line_edit(ui, &mut self.fire_at, true, warn, "hh:mm:ss - plays at that time while time triggers are armed")).qt_tooltip(tip);
                if caspar_common::text_field::editing_finished(&response) {
                    self.save_fire_at(cx);
                }
                ui.end_row();
            }
        });
        if let Some((title, warning)) = self.warning.clone() {
            // QMessageBox::warning(title, problem): OK, Enter and Esc close it.
            let id = egui::Id::unique("inspector-reference-warning").with(title);
            if caspar_common::dialog::message_box(ui.ctx(), id, || {
                caspar_common::button_box::MessageSpec::warning(title, warning)
            })
            .is_some()
            {
                self.warning = None;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Simple mode
// ---------------------------------------------------------------------------

/// `InspectorSimpleModeWidget`: how an item shows on the Simple Mode grid.
#[derive(Default)]
pub struct SimpleModeSection {
    item: Option<ItemId>,
    kind: Option<ItemKind>,
    show_as_button: bool,
    next_button: bool,
    group_invokes: bool,
    dropdown: bool,
    shotbox: bool,
}

impl Section for SimpleModeSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        *self = Self::default();
        let Some(sel) = cx.selection.cloned() else {
            return;
        };
        self.item = Some(sel.item);
        self.kind = Some(sel.kind);
        self.show_as_button = cx.get(sel.item, "showInSimpleMode").as_bool();
        self.next_button = cx.get(sel.item, "simpleModeNextButton").as_bool();
        let template = sel.kind == ItemKind::Template;
        self.group_invokes = template && cx.get(sel.item, "simpleModeGroupInvokes").as_bool();
        let group = sel.kind == ItemKind::Group;
        self.dropdown = group && cx.get(sel.item, "treatAsDropdown").as_bool();
        self.shotbox = group && cx.get(sel.item, "treatAsShotbox").as_bool();
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        let item = cx.alive(self.item);
        let any = item.is_some();
        let template = self.kind == Some(ItemKind::Template);
        let group = self.kind == Some(ItemKind::Group);
        let layout =
            section::FormLayout::new(ui, ["Button", "Invokes", "Dropdown", "Shotbox"], 0.0);
        egui::Grid::new("inspector-simple-mode")
            .num_columns(2)
            .min_row_height(section::check_row_height(ui))
            .show(ui, |ui| {
            layout.check_label(ui, "Button", true);
            let r = ui.add_enabled(any, caspar_widgets::CheckBox::new(&mut self.show_as_button, "Show as button")).qt_tooltip("Show this item as a button on the Simple Mode grid");
            crate::undo::probe(ui, &r);
            if r.changed() {
                if let Some(item) = item {
                    cx.set(item, "showInSimpleMode", Value::Bool(self.show_as_button));
                }
            }
            ui.end_row();
            layout.check_label(ui, "", true);
            let r = ui.add_enabled(any, caspar_widgets::CheckBox::new(&mut self.next_button, "Show next button")).qt_tooltip("Add a Next control to this item's button");
            crate::undo::probe(ui, &r);
            if r.changed() {
                if let Some(item) = item {
                    cx.set(item, "simpleModeNextButton", Value::Bool(self.next_button));
                }
            }
            ui.end_row();
            layout.check_label(ui, "Invokes", true);
            let r = ui
                .add_enabled(any && template, caspar_widgets::CheckBox::new(&mut self.group_invokes, "Show invokes on group button"))
                .qt_tooltip("When this template sits inside a group, show its labeled invokes as sub-buttons on the group's button");
            crate::undo::probe(ui, &r);
            if r.changed() {
                if let Some(item) = item {
                    cx.set(item, "simpleModeGroupInvokes", Value::Bool(self.group_invokes));
                }
            }
            ui.end_row();
            layout.check_label(ui, "Dropdown", true);
            let r = ui
                .add_enabled(any && group, caspar_widgets::CheckBox::new(&mut self.dropdown, "Treat as dropdown"))
                .qt_tooltip("Treat this group as a list to choose from: playing the group fires only the selected child");
            crate::undo::probe(ui, &r);
            if r.changed() {
                if let Some(item) = item.filter(|_| group) {
                    cx.set(item, "treatAsDropdown", Value::Bool(self.dropdown));
                    // The two are exclusive; the other box is seen to untick itself.
                    if self.dropdown {
                        cx.set(item, "treatAsShotbox", Value::Bool(false));
                        self.shotbox = false;
                    }
                }
            }
            ui.end_row();
            layout.check_label(ui, "Shotbox", true);
            let r = ui.add_enabled(any && group, caspar_widgets::CheckBox::new(&mut self.shotbox, "Treat as shotbox")).qt_tooltip(
                "Show this group as one key holding a row per child: the child's label on the\nleft, its own controls on the right.\n\n\
                 The group itself never fires. Each row fires its own child, on that child's\nchannel and layer. Put an item in with the Move button on the grid.",
            );
            crate::undo::probe(ui, &r);
            if r.changed() {
                if let Some(item) = item.filter(|_| group) {
                    // The command's own setter clears the dropdown; this keeps the box in step.
                    cx.set(item, "treatAsShotbox", Value::Bool(self.shotbox));
                    if self.shotbox {
                        self.dropdown = false;
                    }
                }
            }
            ui.end_row();
        });
    }
}

// ---------------------------------------------------------------------------
// Embedded transform
// ---------------------------------------------------------------------------

/// The tweens the entrance animation offers (fixed, not from the database).
pub const ENTRANCE_TWEENS: [&str; 42] = [
    "Linear",
    "EaseNone",
    "EaseInQuad",
    "EaseOutQuad",
    "EaseInOutQuad",
    "EaseOutInQuad",
    "EaseInCubic",
    "EaseOutCubic",
    "EaseInOutCubic",
    "EaseOutInCubic",
    "EaseInQuart",
    "EaseOutQuart",
    "EaseInOutQuart",
    "EaseOutInQuart",
    "EaseInQuint",
    "EaseOutQuint",
    "EaseInOutQuint",
    "EaseOutInQuint",
    "EaseInSine",
    "EaseOutSine",
    "EaseInOutSine",
    "EaseOutInSine",
    "EaseInExponential",
    "EaseOutExponential",
    "EaseInOutExponential",
    "EaseOutInExponential",
    "EaseInCirc",
    "EaseOutCirc",
    "EaseInOutCirc",
    "EaseOutInCirc",
    "EaseInElastic",
    "EaseOutElastic",
    "EaseInOutElastic",
    "EaseOutInElastic",
    "EaseInBack",
    "EaseOutBack",
    "EaseInOutBack",
    "EaseOutInBack",
    "EaseInBounce",
    "EaseOutBounce",
    "EaseInOutBounce",
    "EaseOutInBounce",
];

/// The properties an entrance can animate.
pub const ENTRANCE_PROPERTIES: [&str; 6] = [
    "opacity",
    "rotation",
    "brightness",
    "contrast",
    "saturation",
    "volume",
];

/// A slider-and-spin pair of the transform section: (initial, min, max).
#[derive(Clone, Copy, Debug)]
struct Norm {
    value: f64,
    min: f64,
    max: f64,
}

impl Norm {
    const fn new(value: f64, min: f64, max: f64) -> Self {
        Self { value, min, max }
    }
}

/// `InspectorTransformWidget`: the transform a content item carries with it.
pub struct TransformSection {
    item: Option<ItemId>,
    checks: [bool; 11],
    // fill x, y, w, h, opacity, rotation, anchor x, y, crop l, t, r, b, clip x, y, w, h, bright, contrast, sat, volume
    values: [Norm; 20],
    entrance_property: usize,
    entrance_from: f64,
    entrance_to: f64,
    entrance_duration: i32,
    entrance_tween: usize,
}

const CHECK_NAMES: [&str; 11] = [
    "Fill", "Opacity", "Rotation", "Anchor", "Crop", "Clip", "Bright", "Contrast", "Saturat.",
    "Volume", "Entrance",
];

impl Default for TransformSection {
    fn default() -> Self {
        Self {
            item: None,
            checks: [false; 11],
            values: [
                Norm::new(0.0, -2.0, 2.0),
                Norm::new(0.0, -2.0, 2.0),
                Norm::new(1.0, 0.0, 20.0),
                Norm::new(1.0, 0.0, 20.0),
                Norm::new(1.0, 0.0, 1.0),
                Norm::new(0.0, -720.0, 720.0),
                Norm::new(0.5, 0.0, 1.0),
                Norm::new(0.5, 0.0, 1.0),
                Norm::new(0.0, 0.0, 1.0),
                Norm::new(0.0, 0.0, 1.0),
                Norm::new(1.0, 0.0, 1.0),
                Norm::new(1.0, 0.0, 1.0),
                Norm::new(0.0, -2.0, 2.0),
                Norm::new(0.0, -2.0, 2.0),
                Norm::new(1.0, 0.0, 2.0),
                Norm::new(1.0, 0.0, 2.0),
                Norm::new(1.0, 0.0, 4.0),
                Norm::new(1.0, 0.0, 4.0),
                Norm::new(1.0, 0.0, 4.0),
                Norm::new(1.0, 0.0, 4.0),
            ],
            entrance_property: 0,
            entrance_from: 0.0,
            entrance_to: 1.0,
            entrance_duration: 0,
            entrance_tween: 0,
        }
    }
}

/// The content items that carry an embedded transform.
pub fn has_transform(kind: ItemKind) -> bool {
    matches!(
        kind,
        ItemKind::Template
            | ItemKind::Movie
            | ItemKind::Still
            | ItemKind::Audio
            | ItemKind::Html
            | ItemKind::ImageScroller
    )
}

impl TransformSection {
    fn set(&mut self, i: usize, v: f64) {
        let n = &mut self.values[i];
        n.value = crate::widget_values::round_decimals(v.clamp(n.min, n.max), 3);
    }

    fn load(&mut self, data: &TransformData) {
        self.checks = [
            data.fill.is_some(),
            data.opacity.is_some(),
            data.rotation.is_some(),
            data.anchor.is_some(),
            data.crop.is_some(),
            data.clip.is_some(),
            data.brightness.is_some(),
            data.contrast.is_some(),
            data.saturation.is_some(),
            data.volume.is_some(),
            data.entrance.is_some(),
        ];
        if let Some(f) = &data.fill {
            for (i, v) in [f.x, f.y, f.scale_x, f.scale_y].into_iter().enumerate() {
                self.set(i, v as f64);
            }
        }
        if let Some(v) = data.opacity {
            self.set(4, v as f64);
        }
        if let Some(v) = data.rotation {
            self.set(5, v as f64);
        }
        if let Some(a) = data.anchor {
            self.set(6, a.x as f64);
            self.set(7, a.y as f64);
        }
        if let Some(c) = data.crop {
            for (i, v) in [c.left, c.top, c.right, c.bottom].into_iter().enumerate() {
                self.set(8 + i, v as f64);
            }
        }
        if let Some(c) = data.clip {
            for (i, v) in [c.x, c.y, c.width, c.height].into_iter().enumerate() {
                self.set(12 + i, v as f64);
            }
        }
        for (i, v) in [data.brightness, data.contrast, data.saturation, data.volume]
            .into_iter()
            .enumerate()
        {
            if let Some(v) = v {
                self.set(16 + i, v as f64);
            }
        }
        if let Some(e) = &data.entrance {
            if let Some(i) = ENTRANCE_PROPERTIES.iter().position(|p| *p == e.property) {
                self.entrance_property = i;
            }
            self.entrance_from =
                crate::widget_values::round_decimals((e.from as f64).clamp(-360.0, 360.0), 3);
            self.entrance_to =
                crate::widget_values::round_decimals((e.to as f64).clamp(-360.0, 360.0), 3);
            self.entrance_duration = bound(0, e.duration, 9999);
            if let Some(i) = ENTRANCE_TWEENS.iter().position(|t| *t == e.tween) {
                self.entrance_tween = i;
            }
        }
    }

    /// `syncToData`: the parts this section shows are written from the
    /// boxes (unticked ones cleared); the parts it does not show
    /// (perspective, levels, blend mode, keyer) are left as they are.
    pub fn sync_to(&self, td: &mut TransformData) {
        let v = |i: usize| self.values[i].value as f32;
        let on = |i: usize| self.checks[i];
        td.fill = on(0).then(|| TransformFill {
            x: v(0),
            y: v(1),
            scale_x: v(2),
            scale_y: v(3),
            mipmap: false,
        });
        td.opacity = on(1).then(|| v(4));
        td.rotation = on(2).then(|| v(5));
        td.anchor = on(3).then(|| TransformAnchor { x: v(6), y: v(7) });
        td.crop = on(4).then(|| TransformCrop {
            left: v(8),
            top: v(9),
            right: v(10),
            bottom: v(11),
        });
        td.clip = on(5).then(|| TransformClip {
            x: v(12),
            y: v(13),
            width: v(14),
            height: v(15),
        });
        td.brightness = on(6).then(|| v(16));
        td.contrast = on(7).then(|| v(17));
        td.saturation = on(8).then(|| v(18));
        td.volume = on(9).then(|| v(19));
        td.entrance = on(10).then(|| TransformEntrance {
            property: ENTRANCE_PROPERTIES[self.entrance_property].to_string(),
            from: self.entrance_from as f32,
            to: self.entrance_to as f32,
            duration: self.entrance_duration,
            tween: ENTRANCE_TWEENS[self.entrance_tween].to_string(),
        });
    }

    /// The parts this section shows, over an empty transform.
    pub fn data(&self) -> TransformData {
        let mut td = TransformData::default();
        self.sync_to(&mut td);
        td
    }

    /// A value's slider and spin box, `width` wide between them.
    /// One value: a slider and a `spin_w` spin box after it, `width` in all,
    /// `height` high.
    fn pair(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        suffix: &str,
        width: f32,
        spin_w: f32,
        height: f32,
    ) -> bool {
        const STEPS: i32 = 1000;
        let n = self.values[i];
        let mut slider = ((n.value - n.min) / (n.max - n.min) * STEPS as f64) as i32;
        let mut changed = false;
        let gap = ui.spacing().item_spacing.x;
        // The slider and spin box share a plain QWidget, which the style
        // sheet's QWidget rule fills.
        let cell = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(width, height));
        ui.painter()
            .rect_filled(cell, 0.0, section::widget_fill(ui.ctx()));
        let slider_w = (width - spin_w - gap).max(20.0);
        ui.allocate_ui_with_layout(
            egui::vec2(slider_w, height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(egui::vec2(slider_w, height));
                ui.spacing_mut().slider_width = slider_w;
                if section::slider(ui, &mut slider, 0, STEPS, true) {
                    let v = n.min + (n.max - n.min) * slider as f64 / STEPS as f64;
                    self.set(i, v);
                    changed = true;
                }
            },
        );
        let mut value = self.values[i].value;
        let size = egui::vec2(spin_w, height);
        if ui
            .allocate_ui_with_layout(
                size,
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_size(size);
                    ui.spacing_mut().interact_size = size;
                    section::double_spin(ui, &mut value, n.min, n.max, 3, 0.01, suffix)
                },
            )
            .inner
        {
            self.values[i].value = value;
            changed = true;
        }
        changed
    }
}

impl Section for TransformSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        self.item = None;
        let Some(sel) = cx.selection.cloned() else {
            return;
        };
        if has_transform(sel.kind) {
            self.item = Some(sel.item);
            if let Value::Transform(data) = cx.get(sel.item, "transform") {
                self.load(&data);
                return;
            }
        }
        self.checks = [false; 11];
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        let mut changed = false;
        // InspectorTransformWidget.ui, measured against the C++ widgets at
        // 400 px: rows 22 px high and 2 apart, 4 px in from each side; a 70 px
        // tick box per part, then a 30 px name column and the values two to a
        // line (X and Y, W and H): each a slider and a 58 px spin box, the
        // second after its own 14 px name. A part with one value has the
        // whole line.
        const ROW_H: f32 = 22.0;
        const GAP: f32 = 2.0;
        const CHECK_W: f32 = 70.0;
        const NAME_W: f32 = 30.0;
        const NAME2_W: f32 = 14.0;
        const SPIN_W: f32 = 58.0;
        const INDENT: f32 = 4.0;
        let right = ui
            .ctx()
            .data(|d| d.get_temp::<f32>(section::content_right_id()))
            .unwrap_or_else(|| ui.max_rect().right());
        let avail = right - ui.cursor().left() - 2.0 * INDENT;
        let pair_w =
            ((avail - (CHECK_W + GAP + NAME_W + GAP) - (GAP + NAME2_W + GAP)) / 2.0).floor();
        let whole_w = 2.0 * pair_w + GAP + NAME2_W + GAP;
        let rows: [(usize, &[(usize, &str)]); 10] = [
            (0, &[(0, "X"), (1, "Y"), (2, "W"), (3, "H")]),
            (1, &[(4, "")]),
            (2, &[(5, "")]),
            (3, &[(6, "X"), (7, "Y")]),
            (4, &[(8, "L"), (9, "T"), (10, "R"), (11, "B")]),
            (5, &[(12, "X"), (13, "Y"), (14, "W"), (15, "H")]),
            (6, &[(16, "")]),
            (7, &[(17, "")]),
            (8, &[(18, "")]),
            (9, &[(19, "")]),
        ];
        let cell =
            |ui: &mut egui::Ui, w: f32, align: egui::Align, add: &mut dyn FnMut(&mut egui::Ui)| {
                let size = egui::vec2(w, ROW_H);
                let layout = if align == egui::Align::Max {
                    egui::Layout::right_to_left(egui::Align::Center)
                } else {
                    egui::Layout::left_to_right(egui::Align::Center)
                };
                ui.allocate_ui_with_layout(size, layout, |ui| {
                    ui.set_min_size(size);
                    ui.spacing_mut().interact_size = size;
                    add(ui);
                });
            };
        // The value names (X, W, L..., From, Dur) are plain QLabels:
        // left-aligned.
        let name = |ui: &mut egui::Ui, w: f32, text: &str| {
            cell(ui, w, egui::Align::Min, &mut |ui| {
                ui.label(text);
            });
        };
        let checked = |ui: &mut egui::Ui, this: &mut Self, check: usize, changed: &mut bool| {
            let mut on = this.checks[check];
            if section::check(ui, &mut on, CHECK_NAMES[check], true) {
                this.checks[check] = on;
                // Rotation needs a pivot: ticking it ticks Anchor too.
                if check == 2 && on && !this.checks[3] {
                    this.checks[3] = true;
                }
                *changed = true;
            }
        };
        let row = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
                ui.set_min_height(ROW_H);
                ui.add_space(INDENT);
                add(ui);
            });
        };
        ui.spacing_mut().item_spacing.y = GAP;
        for (check, pairs) in rows {
            for (line, chunk) in pairs.chunks(2).enumerate() {
                row(ui, &mut |ui| {
                    cell(ui, CHECK_W, egui::Align::Min, &mut |ui| {
                        if line == 0 {
                            checked(ui, self, check, &mut changed);
                        }
                    });
                    if chunk.len() == 1 && chunk[0].1.is_empty() {
                        let suffix = if chunk[0].0 == 5 { "\u{b0}" } else { "" };
                        name(ui, NAME_W, "");
                        changed |= self.pair(ui, chunk[0].0, suffix, whole_w, SPIN_W, ROW_H);
                    } else {
                        for (n, (i, text)) in chunk.iter().enumerate() {
                            name(ui, if n == 0 { NAME_W } else { NAME2_W }, text);
                            changed |= self.pair(ui, *i, "", pair_w, SPIN_W, ROW_H);
                        }
                    }
                });
            }
        }
        row(ui, &mut |ui| {
            cell(ui, CHECK_W, egui::Align::Min, &mut |ui| {
                checked(ui, self, 10, &mut changed)
            });
            name(ui, NAME_W, "");
            let props: Vec<String> = ENTRANCE_PROPERTIES.iter().map(|s| s.to_string()).collect();
            let mut index = self.entrance_property as i32;
            cell(ui, whole_w, egui::Align::Min, &mut |ui| {
                if section::combo(ui, "entrance-property", &props, &mut index, true).is_some() {
                    self.entrance_property = index as usize;
                    changed = true;
                }
            });
        });
        // From and To, then Dur and the tween, in the two value columns.
        let value_w = pair_w;
        row(ui, &mut |ui| {
            cell(ui, CHECK_W, egui::Align::Min, &mut |_| {});
            name(ui, NAME_W, "From");
            cell(ui, value_w, egui::Align::Min, &mut |ui| {
                changed |=
                    section::double_spin(ui, &mut self.entrance_from, -360.0, 360.0, 3, 0.01, "");
            });
            name(ui, NAME2_W, "To");
            cell(ui, value_w, egui::Align::Min, &mut |ui| {
                changed |=
                    section::double_spin(ui, &mut self.entrance_to, -360.0, 360.0, 3, 0.01, "");
            });
        });
        row(ui, &mut |ui| {
            cell(ui, CHECK_W, egui::Align::Min, &mut |_| {});
            name(ui, NAME_W, "Dur");
            cell(ui, value_w, egui::Align::Min, &mut |ui| {
                changed |= section::spin(ui, &mut self.entrance_duration, 0, 9999, " fr", true);
            });
            // addWidget(comboEntranceTween, row, 3, 1, 2): the To name's
            // column and the value column after it.
            let tweens: Vec<String> = ENTRANCE_TWEENS.iter().map(|s| s.to_string()).collect();
            let mut index = self.entrance_tween as i32;
            cell(ui, NAME2_W + GAP + value_w, egui::Align::Min, &mut |ui| {
                if section::combo(ui, "entrance-tween", &tweens, &mut index, true).is_some() {
                    self.entrance_tween = index as usize;
                    changed = true;
                }
            });
        });
        if changed {
            if let Some(item) = cx.alive(self.item) {
                let mut td = match cx.get(item, "transform") {
                    Value::Transform(td) => *td,
                    _ => TransformData::default(),
                };
                self.sync_to(&mut td);
                cx.set(item, "transform", Value::Transform(Box::new(td)));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Gateway
// ---------------------------------------------------------------------------

/// The condition operators.
pub const CONDITION_OPERATORS: [&str; 5] = [
    "is after",
    "is before",
    "is at or after",
    "is at or before",
    "equals",
];

/// `InspectorGatewayWidget`: an exit's label and link, or an entrance's exit and time condition.
#[derive(Default)]
pub struct GatewaySection {
    item: Option<ItemId>,
    item_type: String,
    is_exit: bool,
    links: Vec<(String, String)>,
    link_index: i32,
    exit_label: String,
    exits: Vec<String>,
    selected_exit: i32,
    condition_enabled: bool,
    operator: i32,
    hour: i32,
    minute: i32,
    second: i32,
    condition_exit: i32,
    condition_else: i32,
}

impl GatewaySection {
    fn is_gateway_entrance(&self) -> bool {
        self.item.is_some()
            && !self.is_exit
            && [
                rundown_type::AUTOPLAYGATEWAY,
                rundown_type::COMMANDGATEWAY,
                rundown_type::FOCUSGATEWAY,
            ]
            .contains(&self.item_type.as_str())
    }
}

impl Section for GatewaySection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        self.item = None;
        let Some(sel) = cx.selection.cloned() else {
            return;
        };
        if sel.kind != ItemKind::Gateway {
            return;
        }
        let item = sel.item;
        self.item = Some(item);
        self.item_type = sel.library.r#type.clone();
        self.is_exit = cx.get(item, "isExit").as_bool();
        let find =
            |list: &[String], text: &str| list.iter().position(|t| t == text).map(|i| i as i32);
        if self.is_exit {
            self.exit_label = cx.get(item, "exitLabel").as_text();
            self.links = vec![(String::new(), "(Unlinked)".to_string())];
            self.links
                .extend(cx.host.gateway_entrances(&self.item_type));
            self.link_index = 0;
            let current = cx.get(item, "gatewayId").as_text();
            if !current.is_empty() {
                if let Some(i) = self.links.iter().position(|(id, _)| *id == current) {
                    self.link_index = i as i32;
                }
            }
        } else {
            let mut exits = cx
                .host
                .gateway_exit_labels(&cx.get(item, "gatewayId").as_text());
            let selected = cx.get(item, "selectedExitLabel").as_text();
            if exits.is_empty() {
                exits.push(selected.clone());
            }
            self.exits = exits;
            self.selected_exit =
                find(&self.exits, &selected).unwrap_or(if self.exits.is_empty() { -1 } else { 0 });
            self.condition_enabled = cx.get(item, "conditionEnabled").as_bool();
            self.operator = bound(0, cx.get(item, "conditionOperator").as_int(), 4);
            self.hour = bound(0, cx.get(item, "conditionHour").as_int(), 23);
            self.minute = bound(0, cx.get(item, "conditionMinute").as_int(), 59);
            self.second = bound(0, cx.get(item, "conditionSecond").as_int(), 59);
            self.condition_exit =
                find(&self.exits, &cx.get(item, "conditionExitLabel").as_text()).unwrap_or(0);
            self.condition_else = find(&self.exits, &selected).unwrap_or(0);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        let exits = self.exits.clone();
        let text_at = |list: &[String], i: i32| {
            usize::try_from(i)
                .ok()
                .and_then(|i| list.get(i))
                .cloned()
                .unwrap_or_default()
        };
        egui::Grid::new("inspector-gateway")
            .num_columns(2)
            .show(ui, |ui| {
                if self.is_exit {
                    ui.label("Link to Gateway:");
                    let labels: Vec<String> = self.links.iter().map(|(_, l)| l.clone()).collect();
                    if let Some(i) =
                        section::combo(ui, "gateway-link", &labels, &mut self.link_index, true)
                    {
                        cx.set(
                            item,
                            "gatewayId",
                            Value::Text(self.links[i as usize].0.clone()),
                        );
                    }
                    ui.end_row();
                    ui.label("Exit Label:");
                    let r = section::line_edit(ui, &mut self.exit_label, true, None, "");
                    if caspar_common::text_field::editing_finished(&r) {
                        cx.set(item, "exitLabel", Value::Text(self.exit_label.clone()));
                    }
                    ui.end_row();
                    return;
                }
                let gateway_entrance = self.is_gateway_entrance();
                let condition_on = gateway_entrance && cx.get(item, "conditionEnabled").as_bool();
                if !condition_on {
                    ui.label("Selected Exit:");
                    if section::combo(
                        ui,
                        "gateway-selected",
                        &exits,
                        &mut self.selected_exit,
                        true,
                    )
                    .is_some()
                    {
                        let text = text_at(&exits, self.selected_exit);
                        if !text.is_empty() {
                            cx.set(item, "selectedExitLabel", Value::Text(text));
                        }
                    }
                    ui.end_row();
                }
                if gateway_entrance {
                    ui.separator();
                    ui.end_row();
                    // An id of its own: the Selected Exit row above comes
                    // and goes with this box, and auto ids count the widgets
                    // before (push_id's too), so the box would be another
                    // field after a flip, which ends the undo gesture (the
                    // C++ box is one widget throughout; item 349).
                    let id = ui.scope_id().with("gateway-condition-enabled");
                    let flipped = ui
                        .scope_builder(egui::UiBuilder::new().scope_id(id), |ui| {
                            section::check(
                                ui,
                                &mut self.condition_enabled,
                                "Enable time condition",
                                true,
                            )
                        })
                        .inner;
                    if flipped {
                        cx.set(
                            item,
                            "conditionEnabled",
                            Value::Bool(self.condition_enabled),
                        );
                    }
                    ui.end_row();
                }
                if condition_on {
                    ui.label("If time at gateway");
                    ui.end_row();
                    let operators: Vec<String> =
                        CONDITION_OPERATORS.iter().map(|s| s.to_string()).collect();
                    if section::combo(ui, "gateway-operator", &operators, &mut self.operator, true)
                        .is_some()
                    {
                        cx.set(item, "conditionOperator", Value::Int(self.operator));
                    }
                    ui.end_row();
                    ui.label("this time");
                    ui.horizontal(|ui| {
                        if section::spin(ui, &mut self.hour, 0, 23, "", true) {
                            cx.set(item, "conditionHour", Value::Int(self.hour));
                        }
                        ui.label(":");
                        if section::spin(ui, &mut self.minute, 0, 59, "", true) {
                            cx.set(item, "conditionMinute", Value::Int(self.minute));
                        }
                        ui.label(":");
                        if section::spin(ui, &mut self.second, 0, 59, "", true) {
                            cx.set(item, "conditionSecond", Value::Int(self.second));
                        }
                    });
                    ui.end_row();
                    // The exit in effect is in bold; the other is greyed.
                    let effective = cx.get(item, "effectiveExitLabel").as_text();
                    let condition_exit = cx.get(item, "conditionExitLabel").as_text();
                    let met = !condition_exit.is_empty() && effective == condition_exit;
                    let grey = egui::Color32::from_rgba_unmultiplied(150, 150, 150, 200);
                    let then_label = egui::RichText::new("Then use:");
                    let else_label = egui::RichText::new("Else use:");
                    ui.label(if met {
                        then_label.strong()
                    } else {
                        then_label.color(grey)
                    });
                    if section::combo(ui, "gateway-then", &exits, &mut self.condition_exit, true)
                        .is_some()
                    {
                        let text = text_at(&exits, self.condition_exit);
                        if !text.is_empty() {
                            cx.set(item, "conditionExitLabel", Value::Text(text));
                        }
                    }
                    ui.end_row();
                    ui.label(if met {
                        else_label.color(grey)
                    } else {
                        else_label.strong()
                    });
                    if section::combo(ui, "gateway-else", &exits, &mut self.condition_else, true)
                        .is_some()
                    {
                        let text = text_at(&exits, self.condition_else);
                        if !text.is_empty() {
                            // "Else use:" is the default exit when the condition is false.
                            cx.set(item, "selectedExitLabel", Value::Text(text));
                        }
                    }
                    ui.end_row();
                }
            });
    }
}

// ---------------------------------------------------------------------------
// Group
// ---------------------------------------------------------------------------

/// Auto-loop's delay when none is set, in seconds.
pub const AUTO_LOOP_DEFAULT_DELAY: i32 = 5;

/// `InspectorGroupWidget`: notes, auto play, loop, auto-loop and the watch folder.
pub struct GroupSection {
    item: Option<ItemId>,
    notes: String,
    osc: bool,
    auto_play: bool,
    looping: bool,
    auto_loop: bool,
    auto_loop_delay: i32,
    watch: bool,
    servers: Vec<String>,
    server: i32,
    folders: Vec<String>,
    folder: String,
    channel: i32,
    layer: i32,
    existing: bool,
}

impl Default for GroupSection {
    fn default() -> Self {
        Self {
            item: None,
            notes: String::new(),
            osc: false,
            auto_play: false,
            looping: false,
            auto_loop: false,
            auto_loop_delay: AUTO_LOOP_DEFAULT_DELAY,
            watch: false,
            servers: Vec::new(),
            server: -1,
            folders: Vec::new(),
            folder: String::new(),
            channel: 1,
            layer: 0,
            existing: false,
        }
    }
}

impl GroupSection {
    fn server_text(&self) -> String {
        usize::try_from(self.server)
            .ok()
            .and_then(|i| self.servers.get(i))
            .cloned()
            .unwrap_or_default()
    }

    fn fill_folders(&mut self, cx: &Ctx) {
        self.folders = cx.host.watch_folders(&self.server_text());
    }

    fn load_watch(&mut self, cx: &Ctx, item: ItemId) {
        self.servers = cx.host.list(ListKind::Device);
        let server = cx.get(item, "watchServer").as_text();
        if !server.is_empty() {
            if !self.servers.contains(&server) {
                self.servers.push(server.clone());
            }
            self.server = self
                .servers
                .iter()
                .position(|s| *s == server)
                .map(|i| i as i32)
                .unwrap_or(-1);
        } else {
            self.server = if self.servers.is_empty() { -1 } else { 0 };
        }
        self.folder = cx.get(item, "watchFolder").as_text();
        self.fill_folders(cx);
        self.watch = cx.get(item, "watchEnabled").as_bool();
        self.channel = bound(
            1,
            if self.watch {
                cx.get(item, "watchChannel").as_int()
            } else {
                cx.host.drop_channel()
            },
            99,
        );
        self.layer = bound(
            0,
            if self.watch {
                cx.get(item, "watchLayer").as_int()
            } else {
                cx.host.drop_videolayer()
            },
            9999,
        );
        self.existing = false;
    }

    /// `watchChanged`: writes the watch settings, and on a start (or a new
    /// place) marks what is already there as had, unless asked to add it.
    fn watch_changed(&mut self, cx: &mut Ctx) {
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        let server = self.server_text();
        let folder = watch_folder_rules::normalise_folder(&self.folder);
        let on = self.watch;
        let starting = on
            && (!cx.get(item, "watchEnabled").as_bool()
                || server != cx.get(item, "watchServer").as_text()
                || folder != cx.get(item, "watchFolder").as_text());
        if starting && !self.existing {
            let mut seen = cx.get(item, "watchSeen").as_text_list();
            for name in cx.host.watch_library_names(&server) {
                let upper = name.to_uppercase();
                if watch_folder_rules::in_folder(&name, &folder) && !seen.contains(&upper) {
                    seen.push(upper);
                }
            }
            cx.set(item, "watchSeen", Value::TextList(seen));
        }
        cx.set(item, "watchServer", Value::Text(server));
        cx.set(item, "watchFolder", Value::Text(folder));
        cx.set(item, "watchChannel", Value::Int(self.channel));
        cx.set(item, "watchLayer", Value::Int(self.layer));
        cx.set(item, "watchEnabled", Value::Bool(on));
        if starting {
            cx.host.watch_poll();
        }
    }

    fn watch_status(&self, cx: &Ctx, item: ItemId) -> String {
        if !self.watch {
            return "Off.".into();
        }
        let folder = cx.get(item, "watchFolder").as_text();
        if folder.is_empty() {
            return "Choose or type a folder.".into();
        }
        format!(
            "Looking at {folder} on {} every {} s. {} file(s) handled so far.",
            cx.get(item, "watchServer").as_text(),
            cx.host.watch_interval_seconds(),
            cx.get(item, "watchSeen").as_text_list().len()
        )
    }
}

impl Section for GroupSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        self.osc = cx.config_is_true("EnableOscInputControl");
        self.item = None;
        let Some(sel) = cx.selection.cloned() else {
            return;
        };
        if sel.kind != ItemKind::Group {
            return;
        }
        let item = sel.item;
        self.item = Some(item);
        self.notes = cx.get(item, "notes").as_text();
        self.auto_play = self.osc && cx.get(item, "autoPlay").as_bool();
        self.looping = self.osc && cx.get(item, "loop").as_bool();
        self.auto_loop = cx.get(item, "autoLoop").as_bool();
        self.auto_loop_delay = bound(1, cx.get(item, "autoLoopDelay").as_int(), 3600);
        self.load_watch(cx, item);
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        let layout = section::FormLayout::new(
            ui,
            [
                "Notes",
                "Auto play",
                "Loop",
                "Auto-Loop",
                "Watch Folder",
                "Server",
                "Folder",
                "New items on",
            ],
            0.0,
        );
        egui::Grid::new("inspector-group").num_columns(2).show(ui, |ui| {
            layout.label(ui, "Notes", true);
            let r = ui.add(
                caspar_common::text_field::TextField::multiline(&mut self.notes)
                    .desired_rows(3)
                    .desired_width(layout.field_w - 8.0),
            );
            crate::undo::probe(ui, &r);
            if r.changed() {
                cx.set(item, "notes", Value::Text(self.notes.clone()));
            }
            ui.end_row();
            if self.osc {
                layout.label(ui, "Auto play", true);
                if section::check(ui, &mut self.auto_play, "", true) {
                    cx.set(item, "autoPlay", Value::Bool(self.auto_play));
                    cx.fire(InspectorEvent::AutoPlayChanged(self.auto_play));
                }
                ui.end_row();
                layout.label(ui, "Loop", true);
                if section::check(ui, &mut self.looping, "", true) {
                    cx.set(item, "loop", Value::Bool(self.looping));
                }
                ui.end_row();
            }
            layout.label(ui, "Auto-Loop", true);
            layout.field(ui, |ui| {
                if section::check(ui, &mut self.auto_loop, "", true) {
                    cx.set(item, "autoLoop", Value::Bool(self.auto_loop));
                }
                // What the tick box really took (it is at least the field's height).
                let rest = ui.available_width();
                if section::field_of_width(ui, rest, |ui| section::spin(ui, &mut self.auto_loop_delay, 1, 3600, " sec", true)) {
                    cx.set(item, "autoLoopDelay", Value::Int(self.auto_loop_delay));
                }
            });
            ui.end_row();

            layout.label(ui, "Watch Folder", true);
            let r = caspar_widgets::checkbox(ui, &mut self.watch, "Add new files from a media folder").qt_tooltip(
                "New clips, stills and audio files in a folder inside the server's media become items at\n\
                 the end of this group. Deleted items are not put back; a file that disappears leaves\n\
                 its item, marked missing.",
            );
            crate::undo::probe(ui, &r);
            let mut changed = r.changed();
            ui.end_row();
            let on = self.watch;
            layout.label(ui, "Server", true);
            let servers = self.servers.clone();
            if layout.field(ui, |ui| section::combo(ui, "group-watch-server", &servers, &mut self.server, on)).is_some() {
                self.fill_folders(cx);
                changed = true;
            }
            ui.end_row();
            layout.label(ui, "Folder", true);
            layout.field(ui, |ui| {
                let edit_w = layout.field_w - 22.0 - ui.spacing().item_spacing.x;
                // comboWatchFolder is an editable list: the text and the
                // list button are one QComboBox (two undo fields, item 349).
                let folder_box = ui.make_persistent_id("group-watch-folder-box");
                let r = section::field_of_width(ui, edit_w, |ui| section::combo_line_edit(ui, &mut self.folder, on, "", folder_box))
                    .qt_tooltip("A folder inside the server's media folder, e.g. INCOMING. Its subfolders count too.");
                if caspar_common::text_field::editing_finished(&r) {
                    changed = true;
                }
                let folders = self.folders.clone();
                ui.add_enabled_ui(on, |ui| {
                    let menu = caspar_common::menu::menu_button(ui, "\u{25be}", |ui| {
                        for folder in &folders {
                            if ui.button(folder).clicked() {
                                self.folder = folder.clone();
                                changed = true;
                                ui.close();
                            }
                        }
                    });
                    // comboWatchFolder is a QComboBox (item 428).
                    caspar_common::attention::combo_list_button(ui.ctx(), &menu);
                    let _ = menu.response.clone().accessible_name("Folders the server has");
                    crate::undo::probe_as(ui, &menu.response, folder_box);
                });
            });
            ui.end_row();
            layout.label(ui, "New items on", true);
            layout.field(ui, |ui| {
                let half = ((layout.field_w - ui.spacing().item_spacing.x) / 2.0).floor();
                changed |= section::field_of_width(ui, half, |ui| section::spin_prefixed(ui, &mut self.channel, 1, 99, "channel ", on));
                changed |= section::field_of_width(ui, half, |ui| section::spin_prefixed(ui, &mut self.layer, 0, 9999, "layer ", on));
            });
            ui.end_row();
            layout.label(ui, "", true);
            let r = ui
                .add_enabled(on, caspar_widgets::CheckBox::new(&mut self.existing, "Also add the files already there"))
                .qt_tooltip("When the watch starts or its folder changes. Off: only files that arrive from now on.");
            crate::undo::probe(ui, &r);
            ui.end_row();
            if changed {
                self.watch_changed(cx);
            }
            layout.label(ui, "", true);
            ui.add_sized(
                [layout.field_w, 0.0],
                egui::Label::new(egui::RichText::new(self.watch_status(cx, item)).color(egui::Color32::from_rgba_unmultiplied(160, 160, 160, 220))).wrap(),
            );
            ui.end_row();
        });
    }
}

// ---------------------------------------------------------------------------
// HTTP GET / POST
// ---------------------------------------------------------------------------

/// A table of key/value rows with the keyboard and clipboard behaviour the
/// HTTP and template tables share: Delete removes, Enter adds, Shift+Enter
/// edits, Ctrl+D duplicates, Ctrl+C / Ctrl+V copy and paste as `key#value`
/// (the widgets' `eventFilter`), over a Qt item view
/// ([`caspar_common::qt_table`]): arrows, Home/End, Page Up/Down, typing to
/// jump to a row, resizable and movable columns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyValueTable {
    /// The rows.
    pub rows: Vec<KeyValue>,
    /// The current row (`currentItem()`).
    pub current: Option<usize>,
    /// The Qt view under the table: the selection, the current column,
    /// scrolling, column sizes. Made on the first frame drawn.
    pub view: Option<ItemView>,
    /// The current row the view was last told about, to see code moving it.
    pub synced: Option<usize>,
}

impl KeyValueTable {
    /// A table of these rows, nothing current.
    pub fn with_rows(rows: Vec<KeyValue>) -> Self {
        Self {
            rows,
            ..Self::default()
        }
    }

    /// Inserts after the current row, or at the top with none.
    pub fn insert_after_current(&mut self, row: KeyValue) -> usize {
        let at = self
            .current
            .map(|c| c + 1)
            .unwrap_or(0)
            .min(self.rows.len());
        self.rows.insert(at, row);
        // A row put in above the selection moves it down, as Qt's
        // persistent indexes do.
        if let Some(view) = self.view.as_mut() {
            if let Some(s) = view.selected.filter(|&s| s >= at) {
                view.selected = Some(s + 1);
            }
            view.set_rows(self.rows.len());
        }
        at
    }

    /// Removes the current row; false when there is none. The row that takes
    /// its place (or the one above, at the end) becomes current and selected.
    pub fn remove_current(&mut self) -> bool {
        match self.current {
            Some(i) if i < self.rows.len() => {
                self.rows.remove(i);
                self.current = if self.rows.is_empty() {
                    None
                } else {
                    Some(i.min(self.rows.len() - 1))
                };
                if let Some(view) = self.view.as_mut() {
                    view.set_rows(self.rows.len());
                }
                true
            }
            _ => false,
        }
    }

    /// The selected row (`selectedItems().at(0)`): the view's selection, which
    /// a Ctrl+click can take away from the current row.
    pub fn selected_row(&self) -> Option<usize> {
        match &self.view {
            Some(view) => view.selected,
            None => self.current,
        }
    }

    /// `copySelectedItem` of the HTTP tables: `key#value`, of the selected row.
    pub fn copy_text(&self, with_mode: bool) -> Option<String> {
        let row = self.rows.get(self.selected_row()?)?;
        Some(if with_mode {
            format!(
                "{}#{}#{}#{}",
                row.key, row.value, row.mode, row.cycle_values
            )
        } else {
            format!("{}#{}", row.key, row.value)
        })
    }

    /// `pasteSelectedItem`: a row from `key#value[#mode[#cycle]]`; nothing
    /// for text without a `#`. Inserted after the current row; the current row
    /// does not move.
    pub fn paste(&mut self, text: &str, with_mode: bool) -> bool {
        if text.is_empty() {
            return false;
        }
        let parts: Vec<&str> = text.split('#').collect();
        if parts.len() < 2 {
            return false;
        }
        let mut row = KeyValue::new(parts[0], parts[1]);
        if with_mode {
            if parts.len() >= 3 {
                row.mode = qtcompat::to_int(parts[2]).unwrap_or(0);
            }
            if parts.len() >= 4 {
                row.cycle_values = parts[3].to_string();
            }
        }
        self.insert_after_current(row);
        true
    }

    /// A drop of row `from` onto row `onto` (`None`: the empty area): the row
    /// moves to just after the target, or to the end.
    pub fn drop_row(&mut self, from: usize, onto: Option<usize>) {
        if from >= self.rows.len() {
            return;
        }
        let row = self.rows[from].clone();
        let at = match onto {
            None => self.rows.len(),
            Some(target) => target + 1,
        };
        self.rows.insert(at.min(self.rows.len()), row);
        let removed = if at <= from { from + 1 } else { from };
        self.rows.remove(removed);
        let new_index = if at <= from { at } else { at - 1 };
        self.current = Some(new_index.min(self.rows.len().saturating_sub(1)));
    }

    /// `rundownItemSelected`: the rows of another item, nothing current or
    /// selected, scrolled to the top. The header (widths and order the
    /// operator set) stays, as the original's widget lives for the session.
    pub fn replace_rows(&mut self, rows: Vec<KeyValue>) {
        let header = self.view.take().map(|v| v.header);
        *self = Self::with_rows(rows);
        if let Some(header) = header {
            self.view = Some(ItemView::new(header, self.rows.len(), 15));
        }
    }

    /// The view, made for these columns on first use (`sizes`, the last
    /// section's own size `last_size`), and brought up to date with rows or a
    /// current row the code changed since the last frame (`setCurrentItem`
    /// selects the row it makes current).
    pub fn sync_view(&mut self, sizes: &[i32], last_size: i32) -> &mut ItemView {
        let rows = self.rows.len();
        let current = self.current.filter(|&c| c < rows);
        let view = self.view.get_or_insert_with(|| {
            let mut header = Header::new(sizes, caspar_common::qt_table::MINIMUM_SECTION_SIZE);
            header.resize_section(sizes.len() - 1, last_size);
            ItemView::new(header, rows, 15)
        });
        view.set_rows(rows);
        if current != self.synced || view.current.map(|(r, _)| r) != current {
            if current != view.current.map(|(r, _)| r) {
                view.set_current_row(current);
            }
            self.synced = current;
        }
        view
    }
}

/// What a table frame asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableActions {
    /// Add (Enter).
    pub add: bool,
    /// Edit (Shift+Enter or double click).
    pub edit: bool,
    /// Remove (Delete).
    pub remove: bool,
    /// Duplicate (Ctrl+D).
    pub duplicate: bool,
    /// Copy (Ctrl+C).
    pub copy: bool,
    /// Paste (Ctrl+V).
    pub paste: bool,
    /// The current row changed.
    pub current_changed: bool,
    /// A row was dragged to a new place.
    pub moved: bool,
    /// (row, up) for a click on the stepper column.
    pub step: Option<(usize, bool)>,
    /// (row, colour) chosen with a colour button.
    pub colour: Option<(usize, String)>,
    /// The template table only: the name of Library stored data dropped on
    /// it (`TemplateDataTreeBaseWidget::dropMimeData`,
    /// `application/library-dataitem`).
    pub library_data: Option<String>,
}

/// `TemplateDataTreeBaseWidget`: a Library stored-data drag over the table
/// is accepted (`dragEnterEvent` takes every drag, the drop reads only
/// `application/library-dataitem` here), and released on it gives the stored
/// data's name, as `dropMimeData` reads it before firing
/// `AddTemplateDataEvent(name, true)`. The table's own rows, dragged under
/// `application/inspector-templatedataitem`, are not a Library drag.
fn library_data_drop(ui: &egui::Ui, response: &egui::Response) -> Option<String> {
    use caspar_panel_library::drag::{decode, Dropped, LibraryDrag, LIBRARY_DATA_ITEM_MIME};
    let drag = egui::DragAndDrop::payload::<LibraryDrag>(ui.ctx())?;
    if drag.mime != LIBRARY_DATA_ITEM_MIME || !ui.rect_contains_pointer(response.rect) {
        return None;
    }
    if !ui.input(|i| i.pointer.any_released()) {
        caspar_common::cursor::drop_here(ui.ctx(), caspar_common::cursor::QtCursor::DragCopy);
        ui.painter().rect_stroke(
            response.rect,
            0.0,
            ui.visuals().selection.stroke,
            egui::StrokeKind::Inside,
        );
        return None;
    }
    egui::DragAndDrop::clear_payload(ui.ctx());
    match decode(&drag)? {
        Dropped::Data(name) => Some(name),
        _ => None,
    }
}

/// The keys `InspectorTemplateWidget::eventFilter` (and the HTTP widgets'
/// copy of it) takes before the tree sees them: Delete, Shift+Enter, Enter,
/// and exactly Ctrl+D, Ctrl+C, Ctrl+V. Every one of them is used up, even
/// with nothing to act on.
pub fn table_filter(
    key: egui::Key,
    modifiers: egui::Modifiers,
    actions: &mut TableActions,
) -> bool {
    let only_ctrl = modifiers.command && !modifiers.shift && !modifiers.alt;
    let only_shift = modifiers.shift && !modifiers.command && !modifiers.alt;
    match key {
        egui::Key::Delete => actions.remove = true,
        egui::Key::Enter if only_shift => actions.edit = true,
        egui::Key::Enter => actions.add = true,
        egui::Key::D if only_ctrl => actions.duplicate = true,
        egui::Key::C if only_ctrl => actions.copy = true,
        egui::Key::V if only_ctrl => actions.paste = true,
        _ => return false,
    }
    true
}

/// Draws a key/value table. `stepper`: the template table, whose third column
/// steps numbers, toggles booleans, cycles values and picks colours.
/// The template table is 100 / 44 px with the stepper column stretched
/// (`InspectorTemplateWidget`: `setColumnWidth(1, 44)`, `resizeSection(2,
/// 20)`); the HTTP tables 100 / 87 with Value stretched. Both are as tall as
/// their rows plus one empty row, up to `max_rows`.
pub fn key_value_table(
    ui: &mut egui::Ui,
    id: &str,
    table: &mut KeyValueTable,
    stepper: bool,
    max_rows: usize,
) -> TableActions {
    use caspar_common::qt_table_ui::{self as view_ui, TableLook};
    let mut actions = TableActions::default();
    let look = TableLook {
        row_height: TEMPLATE_ROW_HEIGHT,
        header_height: 19.0,
        alternating: true,
        delegate_columns: if stepper { vec![2] } else { Vec::new() },
        frame: None,
        name: if stepper {
            "Template Data"
        } else {
            "HTTP Data"
        }
        .into(),
    };
    let (sizes, last): (&[i32], i32) = if stepper {
        (&[100, 44, 20], 20)
    } else {
        (&[100, 87], 87)
    };
    let titles: &[&str] = if stepper {
        &["Key", "Value", ""]
    } else {
        &["Key", "Value"]
    };
    // resizeDataTreeToContents: header + (rows + 1, at most 20) rows + frame.
    let visible = (table.rows.len() + 1).min(max_rows);
    let height = look.header_height + visible as f32 * look.row_height + 2.0;
    let width = ui.available_width();
    let rows = table.rows.clone();
    let view = table.sync_view(sizes, last);
    let before = view.current.map(|(r, _)| r);
    let text = |r: usize, c: usize| {
        rows.get(r)
            .map(|row| match c {
                0 => row.key.clone(),
                1 => row.value.clone(),
                _ => String::new(),
            })
            .unwrap_or_default()
    };
    let mut paint = |painter: &egui::Painter, cell: &view_ui::Cell| {
        if stepper && cell.column == 2 {
            if let Some(row) = rows.get(cell.row) {
                paint_stepper(painter, cell.rect, row);
            }
            return true;
        }
        false
    };
    let mut filter = |key: egui::Key, m: egui::Modifiers| table_filter(key, m, &mut actions);
    let out = view_ui::table(
        ui,
        egui::Id::unique(id),
        view,
        titles,
        egui::vec2(width, height),
        &look,
        &text,
        &mut paint,
        &mut filter,
        &mut |ui, response| crate::undo::probe(ui, response),
    );
    let now = view.current.map(|(r, _)| r);
    table.current = now;
    table.synced = now;
    if now != before && now.is_some() {
        actions.current_changed = true;
    }
    if let Some((row, column)) = out.reply.double_clicked {
        // itemDoubleClicked: the stepper column opens nothing.
        if column != 2 || !stepper {
            let _ = row;
            actions.edit = true;
        }
    }
    if let Some((row, _, at)) = out.delegate_press {
        if let Some(r) = rows.get(row) {
            stepper_press(ui, id, row, r, at, &mut actions);
        }
    }
    if stepper {
        colour_dialog(ui, id, &rows, &mut actions);
    }
    let response = out.response.expect("the table's response");
    // The template table drags rows out under its own name, which its drop
    // handler does not accept: only the HTTP tables reorder.
    if !stepper {
        if let Some(from) = out.drag_row {
            egui::DragAndDrop::set_payload(ui.ctx(), KeyValueRowDrag(from));
        }
        if response.dnd_hover_payload::<KeyValueRowDrag>().is_some() {
            caspar_common::cursor::drop_here(ui.ctx(), caspar_common::cursor::QtCursor::DragMove);
        }
        if let Some(from) = response.dnd_release_payload::<KeyValueRowDrag>() {
            let onto = ui.input(|i| i.pointer.interact_pos()).and_then(|p| {
                let y = (p.y - response.rect.top()) as i32;
                let view = table.view.as_ref()?;
                let row = view.row_at(y)?;
                // QAbstractItemView::position: within qBound(2, h / 5.5, 12)
                // px of a row's top or bottom edge the drop is Above/Below,
                // which HttpDataTreeBaseWidget::dropMimeData gets as no parent
                // and appends at the end. Only the middle of a row is OnItem.
                let h = view.row_height;
                let margin = ((h as f64 / 5.5).round() as i32).clamp(2, 12);
                let top = (row as i32 - view.top as i32) * h;
                let on_item = y >= top + margin && y <= top + h - 1 - margin;
                on_item.then_some(row)
            });
            if onto != Some(from.0) {
                table.drop_row(from.0, onto);
                actions.moved = true;
                actions.current_changed = true;
            }
        }
    } else {
        actions.library_data = library_data_drop(ui, &response);
    }
    actions
}

/// Row height of the Inspector's tables (15 px, as the oracle recorded the
/// template table).
pub const TEMPLATE_ROW_HEIGHT: f32 = 15.0;

/// A row of an HTTP table being dragged.
#[derive(Clone, Copy, Debug)]
struct KeyValueRowDrag(usize);

/// `NumericValueDelegate::paint` for the stepper column.
fn paint_stepper(painter: &egui::Painter, rect: egui::Rect, row: &KeyValue) {
    use crate::template_logic::{is_numeric, is_true, mode};
    let background = egui::Color32::from_rgb(60, 60, 60);
    match row.mode {
        mode::TEXT => {}
        mode::BOOLEAN => {
            painter.rect_filled(rect, 0.0, background);
            let colour = if is_true(&row.value) {
                egui::Color32::from_rgb(80, 200, 120)
            } else {
                egui::Color32::from_rgb(90, 90, 90)
            };
            let size = (rect.width() - 4.0).min(rect.height() - 4.0).min(12.0);
            painter.rect_filled(
                egui::Rect::from_center_size(rect.center(), egui::vec2(size, size)),
                2.0,
                colour,
            );
        }
        mode::COLOR => {
            painter.rect_filled(rect, 0.0, background);
            let size = (rect.width() - 4.0).min(rect.height() - 4.0).min(14.0);
            let swatch = egui::Rect::from_center_size(rect.center(), egui::vec2(size, size));
            let edge = egui::Stroke::new(1.0, egui::Color32::from_rgb(120, 120, 120));
            match crate::widget_values::swatch_colour(&row.value) {
                Some((r, g, b, a)) => {
                    painter.rect_filled(
                        swatch,
                        0.0,
                        egui::Color32::from_rgba_unmultiplied(r, g, b, a),
                    );
                    painter.rect_stroke(swatch, 0.0, edge, egui::StrokeKind::Inside);
                }
                None => {
                    painter.rect_filled(swatch, 0.0, egui::Color32::from_rgb(80, 80, 80));
                    painter.rect_stroke(swatch, 0.0, edge, egui::StrokeKind::Inside);
                    painter.line_segment([swatch.left_top(), swatch.right_bottom()], edge);
                }
            }
        }
        _ => {
            if (row.mode == mode::INTEGER || row.mode == mode::DECIMAL) && !is_numeric(&row.value) {
                return;
            }
            let half = (rect.height() / 2.0).floor();
            let up = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), half));
            let down =
                egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + half), rect.max);
            painter.rect_filled(up, 0.0, background);
            painter.rect_filled(down, 0.0, background);
            painter.line_segment(
                [up.left_bottom(), up.right_bottom()],
                egui::Stroke::new(1.0, egui::Color32::from_rgb(80, 80, 80)),
            );
            let grey = egui::Color32::from_rgb(180, 180, 180);
            let (u, d) = (up.center(), down.center());
            painter.add(egui::Shape::convex_polygon(
                vec![
                    u + egui::vec2(0.0, -3.0),
                    u + egui::vec2(4.0, 2.0),
                    u + egui::vec2(-4.0, 2.0),
                ],
                grey,
                egui::Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                vec![
                    d + egui::vec2(0.0, 3.0),
                    d + egui::vec2(-4.0, -2.0),
                    d + egui::vec2(4.0, -2.0),
                ],
                grey,
                egui::Stroke::NONE,
            ));
        }
    }
}

/// `NumericValueDelegate::editorEvent`: a left press on the stepper column.
/// `at`: where in the row, 0 at the top; the upper half (height / 2 rounded
/// down) is up.
fn stepper_press(
    ui: &egui::Ui,
    id: &str,
    i: usize,
    row: &KeyValue,
    at: f32,
    actions: &mut TableActions,
) {
    use crate::template_logic::{is_numeric, mode};
    match row.mode {
        mode::TEXT => {}
        mode::BOOLEAN => actions.step = Some((i, true)),
        mode::COLOR => {
            let (r, g, b, _) =
                crate::widget_values::swatch_colour(&row.value).unwrap_or((255, 255, 255, 255));
            ui.data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique(id).with("colour"),
                    Some(ColourPick {
                        row: i,
                        key: row.key.clone(),
                        rgb: [r, g, b],
                    }),
                )
            });
        }
        _ => {
            if (row.mode == mode::INTEGER || row.mode == mode::DECIMAL) && !is_numeric(&row.value) {
                return;
            }
            let half = (TEMPLATE_ROW_HEIGHT / 2.0).floor() / TEMPLATE_ROW_HEIGHT;
            actions.step = Some((i, at < half));
        }
    }
}

/// An open "Select Color" picker: the row it was opened on (and that row's
/// key, so an answer for rows that changed meanwhile is dropped) and the
/// colour being picked.
#[derive(Clone)]
struct ColourPick {
    row: usize,
    key: String,
    rgb: [u8; 3],
}

/// `QColorDialog::getColor(current, parent, "Select Color")` for a colour row:
/// modal, as `getColor` is, so nothing behind it changes before the answer.
fn colour_dialog(ui: &egui::Ui, id: &str, rows: &[KeyValue], actions: &mut TableActions) {
    let key = egui::Id::unique(id).with("colour");
    let Some(mut pick) = ui.data(|d| d.get_temp::<Option<ColourPick>>(key)).flatten() else {
        return;
    };
    caspar_common::dialog::mark_exec(ui.ctx());
    let mut colour = egui::Color32::from_rgb(pick.rgb[0], pick.rgb[1], pick.rgb[2]);
    let shown = caspar_common::os_window::OsWindow::new("Select Color")
        .id(key.with("window"))
        .modal(true)
        .resizable(false)
        .fit_content(true)
        .esc_rejects(true)
        .show(ui.ctx(), |ui| {
            egui::color_picker::color_picker_color32(
                ui,
                &mut colour,
                egui::color_picker::Alpha::Opaque,
            );
            let mut close = None;
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    close = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    close = Some(false);
                }
            });
            close
        });
    let close = if shown.close_requested {
        Some(false)
    } else {
        shown.inner
    };
    match close {
        Some(ok) => {
            let same_row = rows.get(pick.row).is_some_and(|r| r.key == pick.key);
            if ok && same_row {
                actions.colour = Some((
                    pick.row,
                    qtcompat::color::Rgba::new(colour.r(), colour.g(), colour.b(), 255).name(),
                ));
            }
            ui.data_mut(|d| d.insert_temp::<Option<ColourPick>>(key, None));
        }
        None => {
            pick.rgb = [colour.r(), colour.g(), colour.b()];
            ui.data_mut(|d| d.insert_temp(key, Some(pick)));
        }
    }
}

/// `InspectorHttpGetWidget` and `InspectorHttpPostWidget`, which are the same
/// widget apart from their names.
pub struct HttpSection {
    kind: ItemKind,
    item: Option<ItemId>,
    url: String,
    trigger_on_next: bool,
    table: KeyValueTable,
    dialog: Option<(KeyValueDialog, bool)>,
}

impl HttpSection {
    /// An empty section for an HTTP GET or POST item.
    pub fn new(kind: ItemKind) -> Self {
        Self {
            kind,
            item: None,
            url: String::new(),
            trigger_on_next: false,
            table: KeyValueTable::default(),
            dialog: None,
        }
    }

    fn method(&self) -> &'static str {
        if self.kind == ItemKind::HttpPost {
            "POST"
        } else {
            "GET"
        }
    }

    fn update_models(&self, cx: &mut Ctx) {
        // The table can outlive the selected item; never touch a gone one.
        if let Some(item) = cx.alive(self.item) {
            let rows = self
                .table
                .rows
                .iter()
                .map(|r| KeyValue::new(&r.key, &r.value))
                .collect();
            cx.set(item, "httpDataModels", Value::KeyValues(rows));
        }
    }

    /// `showAddHttp...DataDialog`: the rundown's request to add a row, from its menu.
    pub fn show_add_dialog(&mut self) {
        self.table.current = self.table.rows.len().checked_sub(1);
        self.dialog = Some((
            KeyValueDialog::new(&format!("New HTTP {} Data", self.method())),
            false,
        ));
    }
}

impl Section for HttpSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        self.item = None;
        let Some(sel) = cx.selection.cloned() else {
            return;
        };
        if sel.kind != self.kind {
            return;
        }
        self.item = Some(sel.item);
        self.url = cx.get(sel.item, "url").as_text();
        self.trigger_on_next = cx.get(sel.item, "triggerOnNext").as_bool();
        self.table
            .replace_rows(cx.get(sel.item, "httpDataModels").as_key_values());
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        let item = cx.alive(self.item);
        let mut actions = TableActions::default();
        // InspectorHttpGetWidget.ui: URL, Trigger on next, then the data
        // table with its add and remove buttons beside it.
        let layout = section::FormLayout::new(ui, ["URL", "Trigger on next"], 0.0);
        ui.horizontal(|ui| {
            layout.label(ui, "URL", true);
            let warn = self.url.is_empty().then_some(FIREBRICK);
            if layout
                .field(ui, |ui| {
                    section::line_edit(ui, &mut self.url, true, warn, "")
                })
                .changed()
            {
                if let Some(item) = item {
                    cx.set(item, "url", Value::Text(self.url.clone()));
                }
            }
        });
        ui.horizontal(|ui| {
            layout.label(ui, "Trigger on next", true);
            if section::check(ui, &mut self.trigger_on_next, "", true) {
                if let Some(item) = item {
                    cx.set(item, "triggerOnNext", Value::Bool(self.trigger_on_next));
                }
            }
        });
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(layout.label_w, 0.0),
                egui::Layout::top_down(egui::Align::Max),
                |ui| {
                    ui.set_min_width(layout.label_w);
                    // The .ui files' tooltips, word for word.
                    // `toolButtonAddHttpData`/`...RemoveHttpData` (33x22):
                    // the app style sheet's Add.png/Remove.png.
                    if section::image_button(ui, "Add.png", "AddHover.png", "Add new device") {
                        actions.add = true;
                    }
                    if section::image_button(ui, "Remove.png", "RemoveHover.png", "Remove device") {
                        actions.remove = true;
                    }
                },
            );
            ui.vertical(|ui| {
                ui.set_max_width(layout.field_w);
                let table = key_value_table(
                    ui,
                    &format!("http-data-{:?}", self.kind),
                    &mut self.table,
                    false,
                    8,
                );
                actions = TableActions {
                    add: actions.add || table.add,
                    remove: actions.remove || table.remove,
                    ..table
                };
            });
        });

        if actions.current_changed && self.table.current.is_some() {
            self.update_models(cx);
        }
        if actions.add {
            self.dialog = Some((
                KeyValueDialog::new(&format!("New HTTP {} Data", self.method()))
                    .near_cursor(ui.ctx()),
                false,
            ));
        }
        if actions.edit {
            if let Some(row) = self
                .table
                .current
                .and_then(|i| self.table.rows.get(i))
                .cloned()
            {
                let mut dialog = KeyValueDialog::new(&format!("Edit HTTP {} Data", self.method()))
                    .near_cursor(ui.ctx());
                dialog.set_key(&row.key);
                dialog.set_value(&row.value);
                self.dialog = Some((dialog, true));
            }
        }
        if actions.remove && self.table.remove_current() {
            self.update_models(cx);
        }
        if actions.copy || actions.duplicate {
            if let Some(text) = self.table.copy_text(false) {
                cx.host.set_clipboard_text(&text);
            }
        }
        if actions.paste || actions.duplicate {
            let text = cx.host.clipboard_text();
            // The pasted row is not written until the current row changes, as in the C++.
            self.table.paste(&text, false);
        }
        if let Some((dialog, editing)) = &mut self.dialog {
            match dialog.show(ui.ctx()) {
                DialogOutcome::Open => {}
                DialogOutcome::Rejected => self.dialog = None,
                DialogOutcome::Accepted(result) => {
                    if *editing {
                        if let Some(row) =
                            self.table.current.and_then(|i| self.table.rows.get_mut(i))
                        {
                            row.key = result.key;
                            row.value = result.value;
                        }
                    } else {
                        let at = self
                            .table
                            .insert_after_current(KeyValue::new(&result.key, &result.value));
                        self.table.current = Some(at);
                    }
                    self.dialog = None;
                    self.update_models(cx);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// NDI input
// ---------------------------------------------------------------------------

/// The label a new NDI item gets from the Library.
pub const NDI_DEFAULT_LABEL: &str = "NDI Input";

/// Whether choosing `source` should rename the row: while nobody has given it
/// a name of its own (the default, empty, or the previous source's name).
pub fn ndi_renames_row(label: &str, source: &str, previous: &str) -> bool {
    !source.is_empty()
        && (label == NDI_DEFAULT_LABEL
            || label.is_empty()
            || (!previous.is_empty() && label == previous))
}

/// `InspectorNdiInputWidget`.
#[derive(Default)]
pub struct NdiInputSection {
    item: Option<ItemId>,
    model: Option<LibraryItem>,
    listed: std::collections::HashMap<String, Vec<String>>,
    sources: Vec<String>,
    source: String,
    status: String,
    asking: Option<(String, String, i32)>,
    low_bandwidth: bool,
    transitions: Vec<String>,
    tweens: Vec<String>,
    directions: Vec<String>,
    transition: i32,
    duration: i32,
    tween: i32,
    direction: i32,
}

impl NdiInputSection {
    fn find_sources(&mut self, cx: &Ctx) {
        let Some(model) = &self.model else {
            return;
        };
        if self.asking.is_some() {
            return;
        }
        let server = model.device_name.clone();
        if server.is_empty() {
            self.status = "Choose a server under Output to list its NDI sources.".into();
            return;
        }
        let device = cx.host.device(&server).unwrap_or_default();
        if device.address.is_empty() {
            self.status = format!("{server} is not in Settings > Servers.");
            return;
        }
        self.status = format!("Asking {server} for its NDI sources...");
        self.asking = Some((server, device.address, device.port));
    }

    fn source_edited(&mut self, cx: &mut Ctx) {
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        let source = self.source.trim().to_string();
        let previous = cx.get(item, "source").as_text();
        if source == previous {
            return;
        }
        cx.set(item, "source", Value::Text(source.clone()));
        if let Some(model) = &self.model {
            if ndi_renames_row(&model.label, &source, &previous) {
                cx.fire(InspectorEvent::LabelChanged(source));
            }
        }
    }
}

impl Section for NdiInputSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        if self.transitions.is_empty() {
            self.transitions = cx.host.list(ListKind::Transition);
            self.tweens = cx.host.list(ListKind::Tween);
            self.directions = cx.host.list(ListKind::Direction);
        }
        let Some(sel) = cx.selection.cloned() else {
            return;
        };
        self.model = Some(sel.library.clone());
        if sel.kind != ItemKind::NdiInput {
            return;
        }
        let item = sel.item;
        self.item = Some(item);
        let server = sel.library.device_name.clone();
        self.sources = self.listed.get(&server).cloned().unwrap_or_default();
        self.source = cx.get(item, "source").as_text();
        self.low_bandwidth = cx.get(item, "lowBandwidth").as_bool();
        let find = |list: &[String], text: String| {
            list.iter()
                .position(|t| *t == text)
                .map(|i| i as i32)
                .unwrap_or(-1)
        };
        self.transition = find(&self.transitions, cx.get(item, "transition").as_text());
        self.duration = bound(0, cx.get(item, "transitionDuration").as_int(), 999);
        self.tween = find(&self.tweens, cx.get(item, "tween").as_text());
        self.direction = find(&self.directions, cx.get(item, "direction").as_text());
        if server.is_empty() {
            self.status = "Choose a server under Output to list its NDI sources.".into();
        } else if !self.listed.contains_key(&server) {
            self.find_sources(cx);
        } else {
            self.status = format!(
                "{} source(s) on {server}. Find asks again.",
                self.listed[&server].len()
            );
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        if let Some((server, address, port)) = self.asking.clone() {
            if let Pending::Ready((sources, problem)) = cx.host.ndi_sources(&address, port) {
                self.asking = None;
                if !problem.is_empty() {
                    self.status = problem;
                } else {
                    self.listed.insert(server.clone(), sources.clone());
                    if self
                        .model
                        .as_ref()
                        .map(|m| m.device_name == server)
                        .unwrap_or(false)
                    {
                        self.sources = sources.clone();
                    }
                    self.status = if sources.is_empty() {
                        format!("{server} sees no NDI sources. A name can still be typed.")
                    } else {
                        format!("{} source(s) on {server}.", sources.len())
                    };
                }
            }
        }
        let item = cx.alive(self.item);
        // Two columns, "frm" beside its spin box: a third column after the
        // full-width combo boxes made the grid wider each frame.
        egui::Grid::new("inspector-ndi").num_columns(2).show(ui, |ui| {
            ui.label("Source");
            ui.horizontal(|ui| {
                // Room is left for the list and Find buttons, so the row
                // never pushes the grid wider than the panel.
                // comboSource is an editable list (two undo fields, item
                // 349); Find is a tool button of its own.
                let source_box = ui.make_persistent_id("ndi-source-box");
                let r = section::leaving(ui, 80.0, |ui| {
                    section::combo_line_edit(ui, &mut self.source, true, "MACHINE (Source)", source_box)
                })
                .qt_tooltip(
                    "The NDI source to play, as the server lists it: MACHINE (Source).\nPick one the server found, or type a name for a source that is not up yet.",
                );
                // A typed name is taken when the field is left or Enter is pressed,
                // not on every key, so the row is not renamed letter by letter.
                if caspar_common::text_field::editing_finished(&r) {
                    self.source_edited(cx);
                }
                let sources = self.sources.clone();
                let menu = caspar_common::menu::menu_button(ui, "\u{25be}", |ui| {
                    for source in &sources {
                        if ui.button(source).clicked() {
                            self.source = source.clone();
                            self.source_edited(cx);
                            ui.close();
                        }
                    }
                });
                // comboSource is a QComboBox (item 428).
                caspar_common::attention::combo_list_button(ui.ctx(), &menu);
                let _ = menu.response.clone().accessible_name("NDI sources the server found");
                crate::undo::probe_as(ui, &menu.response, source_box);
                let find = ui.add_enabled(self.asking.is_none(), egui::Button::new("Find")).qt_tooltip("Ask this item's server which NDI sources it can see");
                crate::undo::probe(ui, &find);
                if find.clicked() {
                    self.find_sources(cx);
                }
            });
            ui.end_row();
            ui.label("");
            ui.colored_label(egui::Color32::from_rgb(0x9a, 0x9a, 0x9a), &self.status);
            ui.end_row();
            ui.label("");
            let response = ui
                .add(caspar_widgets::CheckBox::new(&mut self.low_bandwidth, "Low bandwidth"))
                .qt_tooltip("Receive the source's low-bandwidth stream (a smaller picture), for a\nmultiviewer or a busy network. The server's LOW_BANDWIDTH option.");
            crate::undo::probe(ui, &response);
            if response.changed() {
                if let Some(item) = item {
                    cx.set(item, "lowBandwidth", Value::Bool(self.low_bandwidth));
                }
            }
            ui.end_row();
            let rows: [(&str, &str, Vec<String>, i32); 3] = [
                ("Transition", "transition", self.transitions.clone(), self.transition),
                ("Tween", "tween", self.tweens.clone(), self.tween),
                ("Direction", "direction", self.directions.clone(), self.direction),
            ];
            for (n, (label, prop, items, mut index)) in rows.into_iter().enumerate() {
                if n == 1 {
                    ui.label("Duration");
                    ui.horizontal(|ui| {
                        if section::spin(ui, &mut self.duration, 0, 999, "", true) {
                            if let Some(item) = item {
                                cx.set(item, "transitionDuration", Value::Int(self.duration));
                            }
                        }
                        ui.label("frm");
                    });
                    ui.end_row();
                }
                ui.label(label);
                if let Some(i) = section::combo(ui, ("ndi", prop), &items, &mut index, true) {
                    if let Some(item) = item {
                        cx.set(item, prop, Value::Text(items[i as usize].clone()));
                    }
                }
                match n {
                    0 => self.transition = index,
                    1 => self.tween = index,
                    _ => self.direction = index,
                }
                ui.end_row();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws a template table at the top of a panel with the pointer at
    /// `at`; `release` lets the mouse button go there.
    fn table_frame(
        ctx: &egui::Context,
        table: &mut KeyValueTable,
        stepper: bool,
        at: egui::Pos2,
        release: bool,
    ) -> TableActions {
        let mut events = vec![egui::Event::PointerMoved(at)];
        if release {
            events.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            });
        }
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut actions = TableActions::default();
        let mut output = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                actions = key_value_table(ui, "t", table, stepper, 8);
            });
        });
        output.textures_delta.clear();
        actions
    }

    /// `TemplateDataTreeBaseWidget::dropMimeData` (item 215): Library
    /// stored data released on the template table gives its name; Library
    /// items, other tables and a release elsewhere give none.
    #[test]
    fn the_template_table_takes_library_stored_data() {
        use caspar_panel_library::drag::{LibraryDrag, LIBRARY_DATA_ITEM_MIME, LIBRARY_ITEM_MIME};
        let ctx = egui::Context::default();
        let mut table = KeyValueTable::default();
        // On the first row, under the header (a drop on the header is not
        // the view's, as in Qt).
        let inside = egui::pos2(60.0, 40.0);
        let outside = egui::pos2(60.0, 590.0);
        let data = LibraryDrag {
            mime: LIBRARY_DATA_ITEM_MIME,
            data: "<treeWidgetData>,,scores".into(),
        };

        egui::DragAndDrop::set_payload(&ctx, data.clone());
        table_frame(&ctx, &mut table, true, inside, false);
        let hover = table_frame(&ctx, &mut table, true, inside, false);
        assert_eq!(hover.library_data, None, "nothing until the release");
        let none = table_frame(&ctx, &mut table, true, outside, true);
        assert_eq!(none.library_data, None);

        egui::DragAndDrop::set_payload(&ctx, data.clone());
        table_frame(&ctx, &mut table, true, inside, false);
        let dropped = table_frame(&ctx, &mut table, true, inside, true);
        assert_eq!(dropped.library_data.as_deref(), Some("scores"));
        assert!(
            !egui::DragAndDrop::has_any_payload(&ctx),
            "the drag ends here"
        );

        // Only the template table (the HTTP tables are not
        // TemplateDataTreeBaseWidgets), and only stored data.
        egui::DragAndDrop::set_payload(&ctx, data);
        table_frame(&ctx, &mut table, false, inside, false);
        assert_eq!(
            table_frame(&ctx, &mut table, false, inside, true).library_data,
            None
        );
        egui::DragAndDrop::set_payload(
            &ctx,
            LibraryDrag {
                mime: LIBRARY_ITEM_MIME,
                data: "<treeWidgetVideo>,,a,,1,,a,,a,,,,MOVIE,,0,,".into(),
            },
        );
        table_frame(&ctx, &mut table, true, inside, false);
        assert_eq!(
            table_frame(&ctx, &mut table, true, inside, true).library_data,
            None
        );
    }

    #[test]
    fn reference_file_dialog_texts() {
        assert_eq!(
            reference_filter(),
            "Pictures (*.png *.jpg *.jpeg *.bmp *.gif)"
        );
        let dir = std::env::temp_dir().join("inspector-reference-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("not a picture.png");
        std::fs::write(&path, b"text").unwrap();
        assert_eq!(
            read_reference(path.to_str().unwrap()),
            Err("not a picture.png could not be read as a picture.".to_string())
        );
        assert_eq!(
            parent_folder("/media/lower thirds/a.png"),
            "/media/lower thirds"
        );
        assert_eq!(parent_folder(r"C:\media\a.png"), r"C:\media");
    }

    #[test]
    fn ndi_naming_rule() {
        assert!(ndi_renames_row("NDI Input", "CAM1 (A)", ""));
        assert!(ndi_renames_row("", "CAM1 (A)", ""));
        assert!(ndi_renames_row("CAM1 (A)", "CAM2 (B)", "CAM1 (A)"));
        assert!(!ndi_renames_row("Studio wide", "CAM2 (B)", "CAM1 (A)"));
        assert!(!ndi_renames_row("NDI Input", "", ""));
    }

    #[test]
    fn table_paste_needs_a_hash() {
        let mut table = KeyValueTable::default();
        assert!(!table.paste("", false));
        assert!(!table.paste("nohash", false));
        assert!(table.paste("a#1", false));
        table.current = Some(0);
        assert!(table.paste("b#2#3#x|y", true));
        assert_eq!(
            table.rows,
            vec![
                KeyValue::new("a", "1"),
                KeyValue::with_mode("b", "2", 3, "x|y")
            ]
        );
        assert_eq!(table.copy_text(false).as_deref(), Some("a#1"));
        table.current = Some(1);
        assert_eq!(table.copy_text(true).as_deref(), Some("b#2#3#x|y"));
    }

    #[test]
    fn table_drop_moves_after_the_target() {
        let mut table = KeyValueTable {
            rows: ["a", "b", "c", "d"]
                .iter()
                .map(|k| KeyValue::new(*k, ""))
                .collect(),
            current: Some(0),
            ..KeyValueTable::default()
        };
        table.drop_row(0, Some(2));
        let keys: Vec<&str> = table.rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["b", "c", "a", "d"]);
        assert_eq!(table.current, Some(2));
        table.drop_row(3, Some(0));
        let keys: Vec<&str> = table.rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["b", "d", "c", "a"]);
        table.drop_row(0, None);
        let keys: Vec<&str> = table.rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["d", "c", "a", "b"]);
    }

    #[test]
    fn transform_data_holds_only_ticked_parts() {
        let mut section = TransformSection::default();
        assert_eq!(section.data(), TransformData::default());
        section.checks[1] = true;
        section.checks[3] = true;
        let data = section.data();
        assert_eq!(data.opacity, Some(1.0));
        assert_eq!(data.anchor, Some(TransformAnchor { x: 0.5, y: 0.5 }));
        assert!(data.fill.is_none());
        let mut loaded = TransformSection::default();
        loaded.load(&data);
        assert_eq!(loaded.data(), data);
    }

    #[test]
    fn transform_sync_leaves_the_parts_it_does_not_show() {
        let mut section = TransformSection::default();
        section.checks[1] = true;
        let mut td = TransformData {
            blend_mode: Some(3),
            keyer: Some(true),
            rotation: Some(45.0),
            ..TransformData::default()
        };
        section.sync_to(&mut td);
        assert_eq!(td.opacity, Some(1.0));
        assert_eq!(td.rotation, None, "shown and unticked: cleared");
        assert_eq!(td.blend_mode, Some(3), "not shown: kept");
        assert_eq!(td.keyer, Some(true));
    }

    #[test]
    fn transform_values_round_to_three_decimals() {
        let mut section = TransformSection::default();
        section.set(5, 12.34567);
        assert_eq!(section.values[5].value, 12.346);
        section.set(5, 9999.0);
        assert_eq!(section.values[5].value, 720.0);
    }

    /// Drags the row keyed `from` onto the row keyed `onto` in a table drawn
    /// by [`key_value_table`], and returns the keys in their order after it.
    fn drag_in_table(stepper: bool, from: &str, onto: &str) -> Vec<String> {
        drag_in_table_at(stepper, from, onto, 0.0)
    }

    /// As [`drag_in_table`], released `dy` points below the target's centre.
    fn drag_in_table_at(stepper: bool, from: &str, onto: &str, dy: f32) -> Vec<String> {
        let mut table = KeyValueTable {
            rows: ["a", "b", "c"]
                .iter()
                .map(|k| KeyValue::new(*k, "v"))
                .collect(),
            current: None,
            ..KeyValueTable::default()
        };
        let ctx = egui::Context::default();
        let mut at: std::collections::HashMap<String, egui::Pos2> = Default::default();
        for frame in 0..10 {
            let pointer = |key: &str| at.get(key).copied();
            let target = pointer(onto).map(|p| p + egui::vec2(0.0, dy));
            let events = match (frame, pointer(from), target) {
                (2, Some(a), _) => vec![egui::Event::PointerMoved(a)],
                (3, Some(a), _) => vec![egui::Event::PointerButton {
                    pos: a,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
                (4..=6, Some(a), Some(b)) => {
                    let t = (frame - 3) as f32 / 3.0;
                    vec![egui::Event::PointerMoved(a + (b - a) * t)]
                }
                (7, _, Some(b)) => vec![egui::Event::PointerButton {
                    pos: b,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                _ => vec![],
            };
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                key_value_table(ui, "t", &mut table, stepper, 8);
            });
            output.textures_delta.clear();
            if frame < 2 {
                for c in &output.shapes {
                    if let egui::Shape::Text(t) = &c.shape {
                        at.insert(
                            t.galley.text().to_string(),
                            t.pos + t.galley.rect.center().to_vec2(),
                        );
                    }
                }
            }
        }
        table.rows.into_iter().map(|r| r.key).collect()
    }

    // difference: panel-inspector/template-table-does-not-reorder-drag
    #[test]
    fn the_template_table_does_not_reorder_by_drag_but_http_tables_do() {
        // HTTP tables (no stepper column): the row moves after the target.
        assert_eq!(drag_in_table(false, "a", "c"), ["b", "c", "a"]);
        // The template table (with its stepper column) stays as it was.
        assert_eq!(drag_in_table(true, "a", "c"), ["a", "b", "c"]);
    }

    /// QAbstractItemView::dropOn: 3 px (15 / 5.5) at a row's top or bottom
    /// edge is Above/Below, which the HTTP table's dropMimeData appends.
    #[test]
    fn an_http_row_dropped_on_a_rows_edge_goes_to_the_end() {
        assert_eq!(drag_in_table_at(false, "a", "b", 0.0), ["b", "a", "c"]);
        assert_eq!(drag_in_table_at(false, "a", "b", -6.5), ["b", "c", "a"]);
        assert_eq!(drag_in_table_at(false, "a", "b", 6.5), ["b", "c", "a"]);
    }
}

/// Where the reference row's QHBoxLayout (spacing 6) puts Choose..., From
/// Preview and Clear after the 128 px picture, `row` wide: (left, width) of
/// each, from the row's left edge. With room, each button is its size hint.
/// Squeezed below the minimum (an Inspector about 400 px wide), Qt shrinks the
/// spacing in proportion and every slot to the narrowest button's minimum, so
/// the buttons overlap the picture and the last runs off the row's end; the
/// C++ client draws them that way, measured against its widgets' geometry.
pub(crate) fn reference_button_slots(row: f32, picture: f32, hints: [f32; 3]) -> [(f32, f32); 3] {
    const SPACING: f32 = 6.0;
    // Four gaps: the picture, three buttons and the stretch.
    let minimum = picture + hints.iter().sum::<f32>() + 4.0 * SPACING;
    if row >= minimum {
        let mut x = picture + SPACING;
        hints.map(|w| {
            let slot = (x, w);
            x += w + SPACING;
            slot
        })
    } else {
        let spacing = (SPACING * row / minimum).floor();
        let slot = hints.iter().copied().fold(f32::INFINITY, f32::min);
        let mut x = slot + spacing;
        [0, 1, 2].map(|_| {
            let at = (x, slot);
            x += slot + spacing;
            at
        })
    }
}

#[cfg(test)]
mod reference_row_tests {
    use super::reference_button_slots;

    #[test]
    fn a_400_px_inspector_places_the_buttons_where_the_cpp_does() {
        // InspectorMetadataWidget at 400 px, Flat: row 317 px from x 73,
        // Choose... 154, From Preview 235, Clear 316, each 77 wide.
        let slots = reference_button_slots(317.0, 128.0, [77.0, 99.0, 77.0]);
        let left: Vec<f32> = slots.iter().map(|(x, _)| 73.0 + x).collect();
        assert_eq!(left, [154.0, 235.0, 316.0]);
        assert!(slots.iter().all(|(_, w)| *w == 77.0));
    }

    #[test]
    fn with_room_each_button_is_its_size_hint() {
        let slots = reference_button_slots(600.0, 128.0, [77.0, 99.0, 77.0]);
        assert_eq!(slots, [(134.0, 77.0), (217.0, 99.0), (322.0, 77.0)]);
    }
}
