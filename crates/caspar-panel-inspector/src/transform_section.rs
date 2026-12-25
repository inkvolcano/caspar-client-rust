//! The Embedded Transform section: the MIXER settings a content item carries
//! with it (`InspectorTransformWidget`).
//!
//! The settings and what they write are the original's. The layout is not:
//! the original shows every slider and number of all eleven parts at once,
//! used or not. Here a picture of the screen shows where the item ends up,
//! the parts are grouped, and only a ticked part shows its values. See
//! `DIFFERENCES.md`.

use crate::host::{
    ItemId, ItemKind, TransformAnchor, TransformClip, TransformCrop, TransformData,
    TransformEntrance, TransformFill, Value,
};
use crate::section::{self, Ctx, Section};
use caspar_common::tool_tip::QtToolTip;
use egui::{pos2, vec2, Align, Color32, Rect, Sense, Shape, Stroke};
use qtcompat::q_bound as bound;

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

/// The parts, as `checks` counts them.
mod part {
    pub const FILL: usize = 0;
    pub const OPACITY: usize = 1;
    pub const ROTATION: usize = 2;
    pub const ANCHOR: usize = 3;
    pub const CROP: usize = 4;
    pub const CLIP: usize = 5;
    pub const BRIGHTNESS: usize = 6;
    pub const CONTRAST: usize = 7;
    pub const SATURATION: usize = 8;
    pub const VOLUME: usize = 9;
    pub const ENTRANCE: usize = 10;
}

/// One number: its name in the part ("" when it is the part's only one), its
/// default and its range.
struct Field {
    name: &'static str,
    default: f64,
    min: f64,
    max: f64,
}

const fn field(name: &'static str, default: f64, min: f64, max: f64) -> Field {
    Field {
        name,
        default,
        min,
        max,
    }
}

/// The numbers, as `values` counts them.
const FIELDS: [Field; 20] = [
    field("X", 0.0, -2.0, 2.0),
    field("Y", 0.0, -2.0, 2.0),
    field("W", 1.0, 0.0, 20.0),
    field("H", 1.0, 0.0, 20.0),
    field("", 1.0, 0.0, 1.0),
    field("", 0.0, -720.0, 720.0),
    field("X", 0.5, 0.0, 1.0),
    field("Y", 0.5, 0.0, 1.0),
    field("L", 0.0, 0.0, 1.0),
    field("T", 0.0, 0.0, 1.0),
    field("R", 1.0, 0.0, 1.0),
    field("B", 1.0, 0.0, 1.0),
    field("X", 0.0, -2.0, 2.0),
    field("Y", 0.0, -2.0, 2.0),
    field("W", 1.0, 0.0, 2.0),
    field("H", 1.0, 0.0, 2.0),
    field("", 1.0, 0.0, 4.0),
    field("", 1.0, 0.0, 4.0),
    field("", 1.0, 0.0, 4.0),
    field("", 1.0, 0.0, 4.0),
];

/// A part's name, its tooltip and which numbers are its own.
struct Part {
    name: &'static str,
    tip: &'static str,
    fields: std::ops::Range<usize>,
}

const PARTS: [Part; 10] = [
    Part {
        name: "Fill",
        tip: "Position and size on the screen. X and Y are where the anchor point goes; 1 is the whole width or height.",
        fields: 0..4,
    },
    Part {
        name: "Opacity",
        tip: "0 is invisible, 1 is solid.",
        fields: 4..5,
    },
    Part {
        name: "Rotation",
        tip: "Degrees clockwise about the anchor point.",
        fields: 5..6,
    },
    Part {
        name: "Anchor",
        tip: "The point of the picture that Fill places and Rotation turns about. 0.5, 0.5 is the middle.",
        fields: 6..8,
    },
    Part {
        name: "Crop",
        tip: "Cuts the picture's own edges. They move with the picture.",
        fields: 8..12,
    },
    Part {
        name: "Clip",
        tip: "Shows the item only inside this part of the screen, wherever the picture is.",
        fields: 12..16,
    },
    Part {
        name: "Brightness",
        tip: "1 is unchanged.",
        fields: 16..17,
    },
    Part {
        name: "Contrast",
        tip: "1 is unchanged.",
        fields: 17..18,
    },
    Part {
        name: "Saturation",
        tip: "0 is black and white, 1 is unchanged.",
        fields: 18..19,
    },
    Part {
        name: "Volume",
        tip: "0 is silent, 1 is unchanged.",
        fields: 19..20,
    },
];

/// The groups the parts are shown in; the entrance follows them.
const GROUPS: [(&str, &[usize]); 3] = [
    (
        "Position",
        &[
            part::FILL,
            part::ROTATION,
            part::ANCHOR,
            part::CROP,
            part::CLIP,
        ],
    ),
    (
        "Picture",
        &[
            part::OPACITY,
            part::BRIGHTNESS,
            part::CONTRAST,
            part::SATURATION,
        ],
    ),
    ("Sound", &[part::VOLUME]),
];

/// The entrance's length when it is ticked with none set: one with no length
/// sends nothing.
const NEW_ENTRANCE_FRAMES: i32 = 25;

/// `InspectorTransformWidget`: the transform a content item carries with it.
pub struct TransformSection {
    item: Option<ItemId>,
    checks: [bool; 11],
    /// The numbers, [`FIELDS`]. An unticked part keeps its last values while
    /// the item stays selected.
    values: [f64; 20],
    entrance_property: usize,
    entrance_from: f64,
    entrance_to: f64,
    entrance_duration: i32,
    entrance_tween: usize,
    /// Parts the item has that this section has no fields for.
    others: Vec<&'static str>,
    /// The same as last loaded or written, for the picture.
    shown: TransformData,
}

impl Default for TransformSection {
    fn default() -> Self {
        Self {
            item: None,
            checks: [false; 11],
            values: std::array::from_fn(|i| FIELDS[i].default),
            entrance_property: 0,
            entrance_from: 0.0,
            entrance_to: 1.0,
            entrance_duration: 0,
            entrance_tween: 0,
            others: Vec::new(),
            shown: TransformData::default(),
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
        let f = &FIELDS[i];
        self.values[i] = crate::widget_values::round_decimals(v.clamp(f.min, f.max), 3);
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
        self.others = Self::others(data);
        self.shown = data.clone();
        // A fill that is not set is where the anchor holds the picture.
        let (fill, _) = data.placement();
        self.set(0, f64::from(fill.x));
        self.set(1, f64::from(fill.y));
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
        let v = |i: usize| self.values[i] as f32;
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

    /// The point the item is placed by and turns about, as it goes to air
    /// (`TransformData::placement`).
    fn pivot(&self) -> (f64, f64) {
        let turning_entrance = self.checks[part::ENTRANCE]
            && self.entrance_duration > 0
            && ENTRANCE_PROPERTIES[self.entrance_property] == "rotation";
        if self.checks[part::ANCHOR] {
            (self.values[6], self.values[7])
        } else if self.checks[part::ROTATION] || turning_entrance {
            (0.5, 0.5)
        } else {
            (0.0, 0.0)
        }
    }

    /// Moves Fill's X and Y along with the pivot, which was at `before`, so
    /// the picture stays where it is.
    fn follow_pivot(&mut self, before: (f64, f64)) {
        let after = self.pivot();
        self.set(0, self.values[0] + (after.0 - before.0) * self.values[2]);
        self.set(1, self.values[1] + (after.1 - before.1) * self.values[3]);
    }

    /// A part was ticked or unticked.
    fn tick(&mut self, check: usize, on: bool) {
        let before = self.pivot();
        self.checks[check] = on;
        if check == part::ENTRANCE && on && self.entrance_duration == 0 {
            self.entrance_duration = NEW_ENTRANCE_FRAMES;
        }
        let turns = on
            && (check == part::ROTATION
                || (check == part::ENTRANCE
                    && ENTRANCE_PROPERTIES[self.entrance_property] == "rotation"));
        // Rotation needs a pivot: ticking it ticks Anchor too.
        if turns {
            self.checks[part::ANCHOR] = true;
        }
        self.follow_pivot(before);
    }

    /// Whether every number of `check` has its default.
    fn is_default(&self, check: usize) -> bool {
        let pivot = self.pivot();
        PARTS[check].fields.clone().all(|i| {
            let default = match i {
                0 => pivot.0,
                1 => pivot.1,
                _ => FIELDS[i].default,
            };
            self.values[i] == default
        })
    }

    /// Puts the numbers of `check` back to where they change nothing.
    fn reset(&mut self, check: usize) {
        for i in PARTS[check].fields.clone() {
            self.values[i] = FIELDS[i].default;
        }
        if check == part::FILL {
            (self.values[0], self.values[1]) = self.pivot();
        }
    }

    /// The parts this section has no fields for that `td` has.
    fn others(td: &TransformData) -> Vec<&'static str> {
        [
            (td.perspective.is_some(), "perspective"),
            (td.levels.is_some(), "levels"),
            (td.blend_mode.is_some(), "blend mode"),
            (td.keyer.is_some(), "keyer"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect()
    }
}

/// The section's sizes. A row is a field high; the names of a part's numbers
/// stand in a narrow column before each.
const ROW_H: f32 = 22.0;
const GAP: f32 = 4.0;
const INDENT: f32 = 6.0;
const CHECK_W: f32 = 92.0;
const NAME_W: f32 = 14.0;
const SPIN_W: f32 = 62.0;
const RESET_W: f32 = 18.0;
/// Under this width a part's numbers stand one to a line.
const TWO_COLUMNS_FROM: f32 = 330.0;

/// A cell `w` wide that what `add` draws fills.
fn cell<R>(ui: &mut egui::Ui, w: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let size = vec2(w, ROW_H);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_size(size);
        ui.spacing_mut().interact_size = size;
        add(ui)
    })
    .inner
}

/// A row of cells, `indent` in from the section's edge.
fn row<R>(ui: &mut egui::Ui, indent: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        ui.set_min_height(ROW_H);
        ui.add_space(indent);
        add(ui)
    })
    .inner
}

/// A group's name with a line after it.
fn group_heading(ui: &mut egui::Ui, text: &str, width: f32) {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let (rect, response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::empty());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    let color = ui.visuals().widgets.noninteractive.fg_stroke.color;
    let at = pos2(rect.left() + INDENT, rect.bottom() - 7.0);
    let drawn = ui
        .painter()
        .text(at, egui::Align2::LEFT_CENTER, text, font, color);
    ui.painter().hline(
        drawn.right() + 6.0..=rect.right() - INDENT,
        at.y.round() + 0.5,
        Stroke::new(1.0, color.gamma_multiply(0.25)),
    );
}

/// The round arrow that puts a part's numbers back; its space stays when
/// there is nothing to put back, so the fields never move.
fn reset_button(ui: &mut egui::Ui, name: &str, shown: bool) -> bool {
    let size = vec2(RESET_W, ROW_H);
    if !shown {
        ui.allocate_exact_size(size, Sense::empty());
        return false;
    }
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let label = format!("Reset {name}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let color = ui.style().interact(&response).fg_stroke.color;
    let color = if response.hovered() || response.has_focus() {
        color
    } else {
        color.gamma_multiply(0.6)
    };
    let (c, r) = (rect.center(), 4.5);
    let on_circle = |degrees: f32, r: f32| c + r * egui::Vec2::angled(degrees.to_radians());
    let arc: Vec<egui::Pos2> = (0..=14)
        .map(|i| on_circle(-60.0 + 20.0 * i as f32, r))
        .collect();
    ui.painter().add(Shape::line(arc, Stroke::new(1.3, color)));
    ui.painter().add(Shape::convex_polygon(
        vec![
            on_circle(-60.0, r - 3.0),
            on_circle(-60.0, r + 3.0),
            on_circle(-98.0, r + 0.5),
        ],
        color,
        Stroke::NONE,
    ));
    if response.has_focus() {
        let ring = ui.visuals().selection.stroke;
        ui.painter()
            .rect_stroke(rect.shrink(1.0), 2.0, ring, egui::StrokeKind::Inside);
    }
    crate::undo::probe(ui, &response);
    response.qt_tooltip(&label).clicked()
}

/// `corners` cut to `keep` (each side of the rectangle in turn).
fn cut(corners: &[egui::Pos2], keep: Rect) -> Vec<egui::Pos2> {
    // How far inside each side a point is.
    let sides: [fn(egui::Pos2, Rect) -> f32; 4] = [
        |p, r| p.x - r.left(),
        |p, r| r.right() - p.x,
        |p, r| p.y - r.top(),
        |p, r| r.bottom() - p.y,
    ];
    let mut points = corners.to_vec();
    for inside in sides {
        let from = std::mem::take(&mut points);
        for (i, &b) in from.iter().enumerate() {
            let a = from[(i + from.len() - 1) % from.len()];
            let (da, db) = (inside(a, keep), inside(b, keep));
            if (da < 0.0) != (db < 0.0) {
                points.push(a + (b - a) * (da / (da - db)));
            }
            if db >= 0.0 {
                points.push(b);
            }
        }
    }
    points
}

/// The screen with the item on it, as it stands after its entrance.
fn picture(ui: &mut egui::Ui, td: &TransformData, width: f32) {
    const ASPECT: f32 = 16.0 / 9.0;
    const MARGIN: f32 = 10.0;
    let screen_w = (width * 0.55).clamp(120.0, 220.0).round();
    let screen_size = vec2(screen_w, (screen_w / ASPECT).round());
    let (area, response) =
        ui.allocate_exact_size(vec2(width, screen_size.y + 2.0 * MARGIN), Sense::empty());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Image, true, "Where the item is on the screen")
    });
    if !ui.is_rect_visible(area) {
        return;
    }
    let visuals = ui.visuals();
    let ink = visuals.widgets.noninteractive.fg_stroke.color;
    let body = visuals.selection.bg_fill;
    let screen = Rect::from_center_size(area.center().round(), screen_size);
    // What hangs over the screen's edge shows faintly around it.
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    painter.rect_filled(screen, 0.0, visuals.extreme_bg_color);
    let at = |(x, y): (f32, f32)| screen.min + vec2(x, y) * screen_size;
    let corners = td.outline(ASPECT).map(at);
    painter.add(Shape::closed_line(
        corners.to_vec(),
        Stroke::new(1.0, ink.gamma_multiply(0.35)),
    ));

    let clip = td.clip.unwrap_or_default();
    let clip = Rect::from_min_size(
        at((clip.x, clip.y)),
        vec2(clip.width, clip.height) * screen_size,
    );
    let visible = cut(&corners, clip.intersect(screen));
    if visible.len() > 2 {
        let opacity = match &td.entrance {
            Some(e) if e.duration > 0 && e.property == "opacity" => e.to,
            _ => td.opacity.unwrap_or(1.0),
        };
        painter.add(Shape::convex_polygon(
            visible,
            body.gamma_multiply(opacity.clamp(0.0, 1.0)),
            Stroke::new(1.0, ink),
        ));
        // The picture's top edge, so a turned one can be read.
        painter
            .with_clip_rect(clip.intersect(screen).intersect(painter.clip_rect()))
            .line_segment([corners[0], corners[1]], Stroke::new(3.0, ink));
    }
    if td.clip.is_some() {
        painter.add(Shape::dashed_line(
            &[
                clip.left_top(),
                clip.right_top(),
                clip.right_bottom(),
                clip.left_bottom(),
                clip.left_top(),
            ],
            Stroke::new(1.0, ink.gamma_multiply(0.7)),
            4.0,
            3.0,
        ));
    }
    let (fill, anchor) = td.placement();
    if td.anchor.is_some() || (anchor.x, anchor.y) != (0.0, 0.0) {
        let p = at((fill.x, fill.y));
        painter.circle(p, 3.0, Color32::BLACK, Stroke::new(1.5, ink));
    }
    painter.rect_stroke(
        screen,
        0.0,
        Stroke::new(1.0, ink.gamma_multiply(0.6)),
        egui::StrokeKind::Outside,
    );
}

impl TransformSection {
    /// One number: a slider and its spin box, `width` in all.
    fn number(&mut self, ui: &mut egui::Ui, i: usize, width: f32) -> bool {
        const STEPS: i32 = 1000;
        let f = &FIELDS[i];
        // The slider covers the values in everyday use, so it can be aimed;
        // the box takes the whole range.
        let (low, high) = match i {
            2 | 3 => (0.0, 2.0),
            5 => (-180.0, 180.0),
            _ => (f.min, f.max),
        };
        let suffix = if i == 5 { "\u{b0}" } else { "" };
        let mut slider = ((self.values[i] - low) / (high - low) * f64::from(STEPS)).round() as i32;
        let slider_w = width - SPIN_W - ui.spacing().item_spacing.x;
        let mut changed = false;
        if cell(ui, slider_w, |ui| {
            ui.spacing_mut().slider_width = slider_w;
            section::slider(ui, &mut slider, 0, STEPS, true)
        }) {
            self.set(i, low + (high - low) * f64::from(slider) / f64::from(STEPS));
            changed = true;
        }
        let mut value = self.values[i];
        if cell(ui, SPIN_W, |ui| {
            section::double_spin(ui, &mut value, f.min, f.max, 3, 0.01, suffix)
        }) {
            self.values[i] = value;
            changed = true;
        }
        changed
    }

    /// A part: its tick box and, when it is ticked, its numbers.
    fn part(&mut self, ui: &mut egui::Ui, check: usize, avail: f32) -> bool {
        let Part { name, tip, fields } = &PARTS[check];
        let single = fields.len() == 1;
        let on = self.checks[check];
        let mut changed = false;
        row(ui, INDENT, |ui| {
            changed |= self.tick_box(ui, check, name, tip);
            if !on {
                return;
            }
            let rest = avail - CHECK_W - RESET_W - 2.0 * GAP;
            if single {
                changed |= self.number(ui, fields.start, rest);
            } else {
                ui.add_space(rest + GAP);
            }
            if reset_button(ui, name, !self.is_default(check)) {
                self.reset(check);
                changed = true;
            }
        });
        if !on || single {
            return changed;
        }
        // The numbers of a part with several, under its name.
        let indent = INDENT + 20.0;
        let columns = if avail >= TWO_COLUMNS_FROM { 2 } else { 1 };
        let width = (avail - 20.0 - RESET_W - GAP - GAP * (columns as f32 * 2.0 - 1.0))
            / columns as f32
            - NAME_W;
        let fields: Vec<usize> = fields.clone().collect();
        for line in fields.chunks(columns) {
            row(ui, indent, |ui| {
                for &i in line {
                    cell(ui, NAME_W, |ui| ui.label(FIELDS[i].name));
                    let before = self.pivot();
                    let edited = self.number(ui, i, width.floor());
                    // A fill that is not set follows the anchor; one that is
                    // set is the operator's.
                    if edited && check == part::ANCHOR && !self.checks[part::FILL] {
                        self.follow_pivot(before);
                    }
                    changed |= edited;
                }
            });
        }
        changed
    }

    fn tick_box(&mut self, ui: &mut egui::Ui, check: usize, name: &str, tip: &str) -> bool {
        let mut on = self.checks[check];
        let clicked = cell(ui, CHECK_W, |ui| {
            let clicked = section::check(ui, &mut on, name, true);
            let whole = ui.interact(ui.min_rect(), ui.scope_id().with("tip"), Sense::hover());
            whole.qt_tooltip(tip);
            clicked
        });
        if clicked {
            self.tick(check, on);
        }
        clicked
    }

    fn entrance(&mut self, ui: &mut egui::Ui, avail: f32) -> bool {
        const LABEL_W: f32 = 30.0;
        let on = self.checks[part::ENTRANCE];
        let mut changed = false;
        row(ui, INDENT, |ui| {
            changed |= self.tick_box(
                ui,
                part::ENTRANCE,
                "Entrance",
                "Animates one setting from one value to another as the item goes on air.",
            );
            if !on {
                return;
            }
            let props: Vec<String> = ENTRANCE_PROPERTIES.iter().map(|s| s.to_string()).collect();
            let mut index = self.entrance_property as i32;
            cell(ui, avail - CHECK_W - RESET_W - 2.0 * GAP, |ui| {
                if section::combo(ui, "entrance-property", &props, &mut index, true).is_some() {
                    let before = self.pivot();
                    self.entrance_property = index as usize;
                    // A turn needs a pivot here too.
                    if ENTRANCE_PROPERTIES[self.entrance_property] == "rotation" {
                        self.checks[part::ANCHOR] = true;
                    }
                    self.follow_pivot(before);
                    changed = true;
                }
            });
        });
        if !on {
            return changed;
        }
        let half = ((avail - 20.0 - RESET_W - 4.0 * GAP) / 2.0 - LABEL_W).floor();
        let value = |ui: &mut egui::Ui, name: &str, v: &mut f64| {
            cell(ui, LABEL_W, |ui| ui.label(name));
            cell(ui, half, |ui| {
                section::double_spin(ui, v, -360.0, 360.0, 3, 0.01, "")
            })
        };
        row(ui, INDENT + 20.0, |ui| {
            changed |= value(ui, "From", &mut self.entrance_from);
            changed |= value(ui, "To", &mut self.entrance_to);
        });
        row(ui, INDENT + 20.0, |ui| {
            cell(ui, LABEL_W, |ui| ui.label("Dur"));
            changed |= cell(ui, half, |ui| {
                let before = self.pivot();
                let edited = section::spin(ui, &mut self.entrance_duration, 0, 9999, " fr", true);
                self.follow_pivot(before);
                edited
            });
            let tweens: Vec<String> = ENTRANCE_TWEENS.iter().map(|s| s.to_string()).collect();
            let mut index = self.entrance_tween as i32;
            cell(ui, LABEL_W + GAP + half, |ui| {
                if section::combo(ui, "entrance-tween", &tweens, &mut index, true).is_some() {
                    self.entrance_tween = index as usize;
                    changed = true;
                }
            });
        });
        changed
    }
}

impl Section for TransformSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        // Each item starts from the defaults: the values of the item selected
        // before must not turn up when a part is ticked on this one.
        *self = Self::default();
        let Some(sel) = cx.selection.cloned() else {
            return;
        };
        if has_transform(sel.kind) {
            self.item = Some(sel.item);
            if let Value::Transform(data) = cx.get(sel.item, "transform") {
                self.load(&data);
            }
        }
    }

    /// How many parts are set, so a collapsed section shows whether the item
    /// carries any.
    fn summary(&self) -> Option<String> {
        let on = self.checks.iter().filter(|c| **c).count() + self.others.len();
        (on > 0).then(|| format!("{on} set"))
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        let right = ui
            .ctx()
            .data(|d| d.get_temp::<f32>(section::content_right_id()))
            .unwrap_or_else(|| ui.max_rect().right());
        let width = right - ui.cursor().left();
        let avail = width - 2.0 * INDENT;
        ui.spacing_mut().item_spacing.y = GAP;

        picture(ui, &self.shown, width);
        let mut changed = false;
        for (name, parts) in GROUPS {
            group_heading(ui, name, width);
            for &check in parts {
                changed |= self.part(ui, check, avail);
            }
        }
        group_heading(ui, "Going on air", width);
        changed |= self.entrance(ui, avail);
        if !self.others.is_empty() {
            row(ui, INDENT, |ui| {
                let text = format!("Also set in the rundown file: {}", self.others.join(", "));
                ui.add(egui::Label::new(text).wrap());
            });
        }
        if changed {
            if let Some(item) = cx.alive(self.item) {
                let mut td = match cx.get(item, "transform") {
                    Value::Transform(td) => *td,
                    _ => TransformData::default(),
                };
                self.sync_to(&mut td);
                self.shown = td.clone();
                cx.set(item, "transform", Value::Transform(Box::new(td)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(section.values[5], 12.346);
        section.set(5, 9999.0);
        assert_eq!(section.values[5], 720.0);
    }

    // difference: panel-inspector/embedded-transform-ticking-keeps-the-picture
    /// Ticking and unticking parts never moves the picture.
    #[test]
    fn ticking_a_part_leaves_the_picture_where_it_is() {
        let same = |a: &TransformData, b: &TransformData, what: &str| {
            for (p, q) in a.outline(1.0).iter().zip(b.outline(1.0)) {
                assert!(
                    (p.0 - q.0).abs() < 0.002 && (p.1 - q.1).abs() < 0.002,
                    "{what}: {p:?} {q:?}"
                );
            }
        };
        let start = TransformData {
            fill: Some(TransformFill {
                x: 0.25,
                y: 0.125,
                scale_x: 0.5,
                scale_y: 0.75,
                mipmap: false,
            }),
            ..TransformData::default()
        };
        for data in [TransformData::default(), start] {
            let mut section = TransformSection::default();
            section.load(&data);
            for (check, on) in [
                (part::ROTATION, true),
                (part::FILL, true),
                (part::ANCHOR, false),
                (part::ANCHOR, true),
                (part::ROTATION, false),
                (part::ANCHOR, false),
            ] {
                section.tick(check, on);
                same(&data, &section.data(), &format!("part {check} {on}"));
            }
        }
    }

    /// The numbers of a Fill the operator set are theirs: an anchor edit
    /// changes the picture's place, not the numbers.
    #[test]
    fn rotation_ticks_the_anchor_and_moves_a_set_fill_with_it() {
        let mut section = TransformSection::default();
        section.tick(part::FILL, true);
        section.set(0, 0.25);
        section.set(1, 0.25);
        section.set(2, 0.5);
        section.set(3, 0.5);
        section.tick(part::ROTATION, true);
        let data = section.data();
        assert_eq!(data.anchor, Some(TransformAnchor { x: 0.5, y: 0.5 }));
        let fill = data.fill.unwrap();
        assert_eq!((fill.x, fill.y), (0.5, 0.5));
        section.reset(part::FILL);
        assert!(section.is_default(part::FILL));
        assert_eq!(section.data().outline(1.0)[0], (0.0, 0.0));
    }

    #[test]
    fn a_new_entrance_has_a_length_and_a_turning_one_an_anchor() {
        let mut section = TransformSection {
            entrance_property: 1,
            ..TransformSection::default()
        };
        section.tick(part::ENTRANCE, true);
        let data = section.data();
        assert_eq!(data.entrance.unwrap().duration, NEW_ENTRANCE_FRAMES);
        assert!(data.anchor.is_some());
    }

    // difference: panel-inspector/embedded-transform-names-other-parts
    #[test]
    fn the_summary_counts_what_is_set_shown_or_not() {
        let mut section = TransformSection::default();
        assert_eq!(section.summary(), None);
        section.load(&TransformData {
            opacity: Some(0.5),
            keyer: Some(true),
            ..TransformData::default()
        });
        assert_eq!(section.summary().as_deref(), Some("2 set"));
        assert_eq!(section.others, ["keyer"]);
    }

    #[test]
    fn a_corner_over_the_edge_is_cut_off() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0));
        let square = [
            pos2(-5.0, 2.0),
            pos2(5.0, 2.0),
            pos2(5.0, 8.0),
            pos2(-5.0, 8.0),
        ];
        let cut = cut(&square, screen);
        assert_eq!(
            Rect::from_points(&cut),
            Rect::from_min_max(pos2(0.0, 2.0), pos2(5.0, 8.0))
        );
        let outside = square.map(|p| p + vec2(50.0, 0.0));
        assert!(super::cut(&outside, screen).is_empty());
    }
}
