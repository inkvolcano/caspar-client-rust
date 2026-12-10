//! The row-per-property sections. Most Inspector widgets are a grid of the same
//! few rows - a transition combo, a duration in frames, a tween, a few ticks -
//! each loaded from the command when the item is selected and written back as
//! it changes. Rather than forty near-identical structs, each of those widgets
//! is a [`FormSpec`]: its rows in the .ui file's order, and the small quirks
//! that make it differ (see [`Quirk`]).
//!
//! The numbers follow the C++ exactly: a ratio row shows
//! `QString("%1").arg(value * 100).toFloat()` truncated into an `int` spin box
//! and writes `float(spin) / 100`; a row tied to the channel's resolution
//! writes `float(spin) / width`. See [`crate::widget_values`].

use crate::host::{InspectorEvent, ItemId, ItemKind, ListKind, Value};
use crate::section::{self, Ctx, Section, FIREBRICK};
use crate::widget_values::{int_from_float_arg, round_decimals};
use qtcompat::q_bound as bound;

/// Where a combo box's items come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Items {
    /// A database list.
    Db(ListKind),
    /// A fixed list.
    Fixed(&'static [&'static str]),
}

/// Which side of the channel's format a resolution row is measured against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// The format's width.
    Width,
    /// The format's height.
    Height,
}

/// When an "Auto play" tick is live.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Always live.
    Always,
    /// Movie and still: enabled only when `EnableOscInputControl` is on; off, it
    /// is disabled and shown unticked.
    OscDisables,
    /// Group: shown only when `EnableOscInputControl` is on; off, hidden and unticked.
    OscHides,
}

/// One row of a section.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// A combo box.
    Combo {
        /// The row's label.
        label: &'static str,
        /// The property it edits.
        prop: &'static str,
        /// Where its entries come from.
        items: Items,
        /// Changes apply to every selected item.
        multi: bool,
        /// A change fires a preview.
        preview: bool,
    },
    /// `offset` is added for display and taken off when written (the GPO port
    /// is 0-based in the command and 1-based on screen).
    Spin {
        /// The row's label.
        label: &'static str,
        /// The property it edits.
        prop: &'static str,
        /// The smallest value.
        min: i32,
        /// The largest value.
        max: i32,
        /// The unit, for the delay/duration unit setting.
        unit: &'static str,
        /// Text after the number.
        suffix: &'static str,
        /// Added for display.
        offset: i32,
        /// Changes apply to every selected item.
        multi: bool,
        /// A change fires a preview.
        preview: bool,
        /// Read from the item on selection.
        load: bool,
    },
    /// A tick box.
    Check {
        /// The row's label.
        label: &'static str,
        /// The property it edits.
        prop: &'static str,
        /// Changes apply to every selected item.
        multi: bool,
        /// When it is live.
        gate: Gate,
        /// Read from the item on selection.
        load: bool,
    },
    /// Slider and spin box over a 0..max percentage of a ratio. `via_double`:
    /// the C++ divides by `100.0`, a double, before narrowing to float.
    Ratio {
        /// The row's label.
        label: &'static str,
        /// The property it edits.
        prop: &'static str,
        /// The largest percentage.
        max: i32,
        /// Divide through a double, as the C++ does.
        via_double: bool,
    },
    /// The rotation pair: slider in hundredths of a degree, spin box in degrees.
    Rotation {
        /// The row's label.
        label: &'static str,
        /// The property it edits.
        prop: &'static str,
    },
    /// Slider and spin box in pixels of the channel's format, stored as a ratio.
    /// The range is `lo..hi` times the resolution once the format is known;
    /// before that it is the widgets' own default range.
    Scaled {
        /// The row's label.
        label: &'static str,
        /// The property it edits.
        prop: &'static str,
        /// Which side of the format it is measured against.
        axis: Axis,
        /// The low end, in resolutions.
        lo: i32,
        /// The high end, in resolutions.
        hi: i32,
        /// The widgets' range before the format is known.
        default_max: i32,
    },
    /// A line edit.
    Text {
        /// The row's label.
        label: &'static str,
        /// The property it edits.
        prop: &'static str,
        /// The border turns red while it is empty.
        warn_empty: bool,
        /// Placeholder text.
        hint: &'static str,
        /// The tooltip.
        tooltip: &'static str,
    },
    /// A line edit with a colour button beside it (solid colour).
    Color {
        /// The row's label.
        label: &'static str,
        /// The property it edits.
        prop: &'static str,
    },
    /// "Auto-Loop": a tick and a delay in seconds (1..3600).
    AutoLoop {
        /// Changes apply to every selected item.
        multi: bool,
    },
}

impl Row {
    fn label(&self) -> &'static str {
        match self {
            Row::Combo { label, .. }
            | Row::Spin { label, .. }
            | Row::Check { label, .. }
            | Row::Ratio { label, .. }
            | Row::Rotation { label, .. }
            | Row::Scaled { label, .. }
            | Row::Text { label, .. }
            | Row::Color { label, .. } => label,
            Row::AutoLoop { .. } => "Auto-Loop",
        }
    }
}

/// What makes a form differ from plain load-and-write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quirk {
    /// Nothing special.
    None,
    /// Rows measured against the channel's format; follows device and channel changes.
    Resolution,
    /// The codec choice renames the output file and sets the preset.
    FileRecorder,
    /// Warns when shell commands are off; the timeout is live only while waiting.
    Shell,
    /// The OSC output list reloads; the path carries the filter list as a tooltip.
    OscOutput,
    /// Channel maximum follows the selected server (route channel and layer).
    RouteChannelMax,
}

/// One section built from rows.
#[derive(Clone, Debug, PartialEq)]
pub struct FormSpec {
    /// The item kind it is for.
    pub kind: ItemKind,
    /// Its rows, in order.
    pub rows: Vec<Row>,
    /// What else it does.
    pub quirk: Quirk,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct RowState {
    int: i32,
    float: f64,
    text: String,
    on: bool,
    index: i32,
    min: i32,
    max: i32,
    enabled: bool,
    visible: bool,
    items: Vec<String>,
    /// A chroma key slider moved without a drag: where it shows, and the
    /// value it left behind (it follows the spin box again once that changes).
    detached: Option<(i32, i32)>,
}

/// A running form section.
pub struct FormSection {
    spec: FormSpec,
    state: Vec<RowState>,
    item: Option<ItemId>,
    /// The device the selected item was on (`this->model->getDeviceName()`).
    device: String,
    width: i32,
    height: i32,
    shell_allowed: bool,
    lists_loaded: bool,
}

const FRM: &str = "frm";

fn transition(multi: bool) -> Row {
    Row::Combo {
        label: "Transition",
        prop: "transition",
        items: Items::Db(ListKind::Transition),
        multi,
        preview: false,
    }
}
fn duration(multi: bool) -> Row {
    Row::Spin {
        label: "Duration",
        prop: "transitionDuration",
        min: 0,
        max: 999,
        unit: FRM,
        suffix: "",
        offset: 0,
        multi,
        preview: false,
        load: true,
    }
}
fn tween(multi: bool) -> Row {
    Row::Combo {
        label: "Tween",
        prop: "tween",
        items: Items::Db(ListKind::Tween),
        multi,
        preview: false,
    }
}
fn direction(multi: bool) -> Row {
    Row::Combo {
        label: "Direction",
        prop: "direction",
        items: Items::Db(ListKind::Direction),
        multi,
        preview: false,
    }
}
/// The height of a grid row that is a label and a tick box, less the grid's
/// spacing: the .ui files' rows of them are 26 px apart.
const CHECK_LABEL_ROW: f32 = 22.0;

fn tick(label: &'static str, prop: &'static str, multi: bool) -> Row {
    Row::Check {
        label,
        prop,
        multi,
        gate: Gate::Always,
        load: true,
    }
}
fn tick_unloaded(label: &'static str, prop: &'static str, multi: bool) -> Row {
    Row::Check {
        label,
        prop,
        multi,
        gate: Gate::Always,
        load: false,
    }
}
fn defer() -> Row {
    tick("Defer", "defer", false)
}
fn trigger_on_next(multi: bool) -> Row {
    tick("Trigger on next", "triggerOnNext", multi)
}
fn ratio(label: &'static str, prop: &'static str, max: i32) -> Row {
    Row::Ratio {
        label,
        prop,
        max,
        via_double: false,
    }
}
fn spin(label: &'static str, prop: &'static str, min: i32, max: i32, unit: &'static str) -> Row {
    Row::Spin {
        label,
        prop,
        min,
        max,
        unit,
        suffix: "",
        offset: 0,
        multi: false,
        preview: false,
        load: true,
    }
}
fn scaled(label: &'static str, prop: &'static str, axis: Axis, lo: i32, hi: i32) -> Row {
    Row::Scaled {
        label,
        prop,
        axis,
        lo,
        hi,
        default_max: 99,
    }
}
fn text(label: &'static str, prop: &'static str) -> Row {
    Row::Text {
        label,
        prop,
        warn_empty: false,
        hint: "",
        tooltip: "",
    }
}

/// Every form section, in no particular order.
pub fn specs() -> Vec<FormSpec> {
    use ItemKind as K;
    let plain = |kind, rows| FormSpec {
        kind,
        rows,
        quirk: Quirk::None,
    };
    vec![
        plain(
            K::BlendMode,
            vec![Row::Combo {
                label: "Blend Mode",
                prop: "blendMode",
                items: Items::Db(ListKind::BlendMode),
                multi: false,
                preview: true,
            }],
        ),
        plain(
            K::Brightness,
            vec![
                ratio("Brightness", "brightness", 200),
                duration(false),
                tween(false),
                defer(),
            ],
        ),
        plain(
            K::Contrast,
            vec![
                ratio("Contrast", "contrast", 200),
                duration(false),
                tween(false),
                defer(),
            ],
        ),
        plain(
            K::Saturation,
            vec![
                ratio("Saturation", "saturation", 200),
                duration(false),
                tween(false),
                defer(),
            ],
        ),
        plain(
            K::Volume,
            vec![
                ratio("Volume", "volume", 200),
                duration(false),
                tween(false),
                defer(),
            ],
        ),
        plain(
            K::Opacity,
            vec![
                ratio("Opacity", "opacity", 100),
                duration(false),
                tween(false),
                trigger_on_next(false),
                defer(),
            ],
        ),
        plain(
            K::Levels,
            vec![
                ratio("Min in", "minIn", 100),
                ratio("Max in", "maxIn", 100),
                ratio("Min out", "minOut", 100),
                ratio("Max out", "maxOut", 100),
                ratio("Gamma", "gamma", 100),
                duration(false),
                tween(false),
                defer(),
            ],
        ),
        plain(
            K::Grid,
            vec![
                Row::Spin {
                    label: "Grid",
                    prop: "grid",
                    min: 1,
                    max: 99,
                    unit: "",
                    suffix: "",
                    offset: 0,
                    multi: false,
                    preview: true,
                    load: true,
                },
                duration(false),
                tween(false),
                defer(),
            ],
        ),
        plain(K::Keyer, vec![defer()]),
        plain(
            K::Chroma,
            vec![
                Row::Combo {
                    label: "Key",
                    prop: "key",
                    items: Items::Db(ListKind::Chroma),
                    multi: false,
                    preview: true,
                },
                Row::Ratio {
                    label: "Threshold",
                    prop: "threshold",
                    max: 100,
                    via_double: true,
                },
                Row::Ratio {
                    label: "Softness",
                    prop: "spread",
                    max: 100,
                    via_double: true,
                },
                Row::Ratio {
                    label: "Spill",
                    prop: "spill",
                    max: 100,
                    via_double: true,
                },
            ],
        ),
        plain(
            K::Rotation,
            vec![
                Row::Rotation {
                    label: "Rotation",
                    prop: "rotation",
                },
                duration(false),
                tween(false),
                trigger_on_next(false),
                defer(),
            ],
        ),
        FormSpec {
            kind: K::Anchor,
            rows: vec![
                scaled("Position X", "positionX", Axis::Width, -2, 2),
                scaled("Position Y", "positionY", Axis::Height, -2, 2),
                duration(false),
                tween(false),
                trigger_on_next(false),
                defer(),
            ],
            quirk: Quirk::Resolution,
        },
        FormSpec {
            kind: K::Fill,
            rows: vec![
                scaled("Position X", "positionX", Axis::Width, -1, 1),
                scaled("Position Y", "positionY", Axis::Height, -1, 1),
                scaled("Size X", "scaleX", Axis::Width, 0, 2),
                scaled("Size Y", "scaleY", Axis::Height, 0, 2),
                duration(false),
                tween(false),
                trigger_on_next(false),
                tick("Use Mipmapping", "useMipmap", false),
                defer(),
            ],
            quirk: Quirk::Resolution,
        },
        FormSpec {
            kind: K::Crop,
            rows: vec![
                scaled("Left", "left", Axis::Width, 0, 1),
                scaled("Top", "top", Axis::Height, 0, 1),
                scaled("Right", "right", Axis::Width, 0, 1),
                scaled("Bottom", "bottom", Axis::Height, 0, 1),
                duration(false),
                tween(false),
                defer(),
            ],
            quirk: Quirk::Resolution,
        },
        FormSpec {
            kind: K::Clip,
            rows: vec![
                Row::Scaled {
                    label: "Left",
                    prop: "left",
                    axis: Axis::Width,
                    lo: 0,
                    hi: 1,
                    default_max: 100,
                },
                Row::Scaled {
                    label: "Width",
                    prop: "width",
                    axis: Axis::Width,
                    lo: 0,
                    hi: 1,
                    default_max: 100,
                },
                Row::Scaled {
                    label: "Top",
                    prop: "top",
                    axis: Axis::Height,
                    lo: 0,
                    hi: 1,
                    default_max: 100,
                },
                Row::Scaled {
                    label: "Height",
                    prop: "height",
                    axis: Axis::Height,
                    lo: 0,
                    hi: 1,
                    default_max: 100,
                },
                duration(false),
                tween(false),
                defer(),
            ],
            quirk: Quirk::Resolution,
        },
        FormSpec {
            kind: K::Perspective,
            rows: vec![
                scaled("Upper Left X", "upperLeftX", Axis::Width, -2, 2),
                scaled("Upper Left Y", "upperLeftY", Axis::Height, -2, 2),
                scaled("Upper Right X", "upperRightX", Axis::Width, -2, 2),
                scaled("Upper Right Y", "upperRightY", Axis::Height, -2, 2),
                scaled("Lower Right X", "lowerRightX", Axis::Width, -2, 2),
                scaled("Lower Right Y", "lowerRightY", Axis::Height, -2, 2),
                scaled("Lower Left X", "lowerLeftX", Axis::Width, -2, 2),
                scaled("Lower Left Y", "lowerLeftY", Axis::Height, -2, 2),
                duration(false),
                tween(false),
                trigger_on_next(false),
                tick("Use Mipmapping", "useMipmap", false),
                defer(),
            ],
            quirk: Quirk::Resolution,
        },
        plain(
            K::Movie,
            vec![
                transition(true),
                duration(true),
                tween(true),
                direction(true),
                Row::Spin {
                    label: "Seek",
                    prop: "seek",
                    min: 0,
                    max: 999_999_999,
                    unit: FRM,
                    suffix: "",
                    offset: 0,
                    multi: false,
                    preview: false,
                    load: true,
                },
                Row::Spin {
                    label: "Length",
                    prop: "length",
                    min: 0,
                    max: 999_999_999,
                    unit: FRM,
                    suffix: "",
                    offset: 0,
                    multi: false,
                    preview: false,
                    load: true,
                },
                tick("Loop", "loop", true),
                tick("Freeze on load", "freezeOnLoad", true),
                trigger_on_next(true),
                Row::Check {
                    label: "Auto play",
                    prop: "autoPlay",
                    multi: true,
                    gate: Gate::OscDisables,
                    load: true,
                },
                Row::AutoLoop { multi: true },
            ],
        ),
        plain(
            K::Still,
            vec![
                transition(true),
                duration(true),
                tween(true),
                direction(true),
                tick("Use auto", "useAuto", true),
                trigger_on_next(true),
                Row::Check {
                    label: "Auto play",
                    prop: "autoPlay",
                    multi: true,
                    gate: Gate::OscDisables,
                    load: true,
                },
                Row::AutoLoop { multi: true },
            ],
        ),
        plain(
            K::Audio,
            vec![
                transition(true),
                duration(true),
                tween(true),
                direction(true),
                tick("Loop", "loop", true),
                tick("Use auto", "useAuto", true),
                trigger_on_next(true),
            ],
        ),
        plain(
            K::Html,
            vec![
                Row::Text {
                    label: "URL",
                    prop: "url",
                    warn_empty: true,
                    hint: "",
                    tooltip: "",
                },
                transition(true),
                duration(true),
                tween(true),
                direction(true),
                tick("Use auto", "useAuto", true),
                trigger_on_next(true),
            ],
        ),
        plain(
            K::SolidColor,
            vec![
                Row::Color {
                    label: "Color",
                    prop: "color",
                },
                transition(true),
                duration(true),
                tween(true),
                direction(true),
                // Never loaded on selection in the C++: the tick shows what it last showed.
                tick_unloaded("Use auto", "useAuto", true),
                trigger_on_next(true),
            ],
        ),
        plain(
            K::ImageScroller,
            vec![
                Row::Spin {
                    label: "Blur",
                    prop: "blur",
                    min: 0,
                    max: 99,
                    unit: "",
                    suffix: "",
                    offset: 0,
                    multi: true,
                    preview: false,
                    load: true,
                },
                Row::Spin {
                    label: "Speed",
                    prop: "speed",
                    min: 1,
                    max: 100,
                    unit: "",
                    suffix: "",
                    offset: 0,
                    multi: true,
                    preview: false,
                    load: true,
                },
                tick("Premultiply", "premultiply", true),
                tick("Progressive", "progressive", true),
            ],
        ),
        plain(
            K::DeckLinkInput,
            vec![
                spin("Device", "device", 1, 99, ""),
                Row::Combo {
                    label: "Format",
                    prop: "format",
                    items: Items::Db(ListKind::Format),
                    multi: false,
                    preview: false,
                },
                transition(false),
                duration(false),
                tween(false),
                direction(false),
            ],
        ),
        FormSpec {
            kind: K::FileRecorder,
            rows: vec![
                text("Output", "output"),
                Row::Combo {
                    label: "Codec",
                    prop: "codec",
                    items: Items::Fixed(&["dnxhd", "h264"]),
                    multi: false,
                    preview: false,
                },
                text("Preset", "preset"),
                tick("With alpha", "withAlpha", false),
            ],
            quirk: Quirk::FileRecorder,
        },
        plain(K::Print, vec![text("Output", "output")]),
        plain(
            K::ClearOutput,
            vec![
                tick("Clear Channel", "clearChannel", false),
                trigger_on_next(false),
            ],
        ),
        plain(
            K::FadeToBlack,
            vec![
                transition(false),
                duration(false),
                tween(false),
                direction(false),
                // Never loaded on selection in the C++.
                tick_unloaded("Use auto", "useAuto", false),
                trigger_on_next(false),
            ],
        ),
        plain(
            K::GpiOutput,
            vec![
                Row::Spin {
                    label: "GPO Port",
                    prop: "gpoPort",
                    min: 1,
                    max: 8,
                    unit: "",
                    suffix: "",
                    offset: 1,
                    multi: false,
                    preview: false,
                    load: true,
                },
                trigger_on_next(false),
            ],
        ),
        plain(
            K::Playout,
            vec![Row::Combo {
                label: "Playout",
                prop: "playoutCommand",
                items: Items::Fixed(&[
                    "Stop",
                    "Play",
                    "Play Now",
                    "Pause / Resume",
                    "Load",
                    "Next",
                    "Update",
                    "Invoke",
                    "Preview",
                    "Clear",
                    "Clear Video Layer",
                    "Clear Channel",
                    "Go to Top",
                    "Go to Bottom",
                ]),
                multi: false,
                preview: false,
            }],
        ),
        FormSpec {
            kind: K::RouteChannel,
            rows: vec![
                spin("Channel", "fromChannel", 1, 99, ""),
                spin("Output delay", "outputDelay", 0, 999, FRM),
            ],
            quirk: Quirk::RouteChannelMax,
        },
        FormSpec {
            kind: K::RouteVideolayer,
            rows: vec![
                spin("Channel", "fromChannel", 1, 99, ""),
                spin("Video layer", "fromVideolayer", 1, 99, ""),
                spin("Output delay", "outputDelay", 0, 999, FRM),
            ],
            quirk: Quirk::RouteChannelMax,
        },
        plain(
            K::Custom,
            vec![
                text("Stop", "stopCommand"),
                text("Play", "playCommand"),
                text("Load", "loadCommand"),
                text("Pause", "pauseCommand"),
                text("Next", "nextCommand"),
                text("Update", "updateCommand"),
                text("Invoke", "invokeCommand"),
                text("Preview", "previewCommand"),
                text("Clear", "clearCommand"),
                text("Clear Video layer", "clearVideolayerCommand"),
                text("Clear Channel", "clearChannelCommand"),
                trigger_on_next(false),
            ],
        ),
        FormSpec {
            kind: K::OscOutput,
            rows: vec![
                Row::Combo {
                    label: "Output",
                    prop: "output",
                    items: Items::Db(ListKind::OscOutput),
                    multi: false,
                    preview: false,
                },
                Row::Text {
                    label: "Path",
                    prop: "path",
                    warn_empty: true,
                    hint: "",
                    tooltip: "",
                },
                text("Message", "message"),
                Row::Combo {
                    label: "Type",
                    prop: "type",
                    items: Items::Fixed(&["Boolean", "Double", "Float", "Integer", "String"]),
                    multi: false,
                    preview: false,
                },
                trigger_on_next(false),
                tick("Use bundle", "useBundle", false),
            ],
            quirk: Quirk::OscOutput,
        },
        FormSpec {
            kind: K::Shell,
            rows: vec![
                Row::Text {
                    label: "Command",
                    prop: "commandLine",
                    warn_empty: true,
                    hint: "program and arguments",
                    tooltip:
                        "Quote any path that contains a space, the way you would in a terminal.",
                },
                Row::Text {
                    label: "Run in",
                    prop: "workingDirectory",
                    warn_empty: false,
                    hint: "working folder (optional)",
                    tooltip: "",
                },
                trigger_on_next(false),
                tick("Wait for it", "waitForFinish", false),
                Row::Spin {
                    label: "Give up after",
                    prop: "timeout",
                    min: 1,
                    max: 300,
                    unit: "",
                    suffix: " s",
                    offset: 0,
                    multi: false,
                    preview: false,
                    load: true,
                },
            ],
            quirk: Quirk::Shell,
        },
    ]
}

/// The OSC paths an item or a rundown can be controlled with, as the path
/// field's tooltip lists them (`getOscFilters`).
pub fn osc_filters() -> String {
    let item = [
        "/control/#UID#/stop",
        "/control/#UID#/play",
        "/control/#UID#/playnow",
        "/control/#UID#/load",
        "/control/#UID#/pause",
        "/control/#UID#/next",
        "/control/#UID#/update",
        "/control/#UID#/invoke",
        "/control/#UID#/preview",
        "/control/#UID#/clear",
        "/control/#UID#/clearvideolayer",
        "/control/#UID#/clearchannel",
    ];
    let rundown = [
        "/control/up",
        "/control/down",
        "/control/stop",
        "/control/play",
        "/control/playnow",
        "/control/load",
        "/control/pause",
        "/control/next",
        "/control/update",
        "/control/invoke",
        "/control/preview",
        "/control/clear",
        "/control/clearvideolayer",
        "/control/clearchannel",
        "/control/playnowifchannel",
    ];
    format!(
        "Item Control\n{}\n\nRundown Control\n{}",
        item.join("\n"),
        rundown.join("\n")
    )
}

const DNXHD_PRESET: &str =
    "-codec:v dnxhd -b:v 120M -flags:v +ilme+ildct -threads:v 4 -filter:v format=yuv422p,interlace";
const H264_PRESET: &str =
    "-codec:v libx264 -flags:v +ilme+ildct -threads:v 4 -filter:v interlace -preset:v veryfast";

/// What the file recorder does when the codec is picked: the output keeps its
/// base name with the codec's container, and the preset is the codec's default.
pub fn file_recorder_codec(codec: &str, output: &str) -> Option<(String, &'static str)> {
    let base = qtcompat::file_info::complete_base_name(output);
    match codec {
        "dnxhd" => Some((format!("{base}.mxf"), DNXHD_PRESET)),
        "h264" => Some((format!("{base}.mp4"), H264_PRESET)),
        _ => None,
    }
}

impl FormSection {
    /// A section built from `spec`.
    pub fn new(spec: FormSpec) -> Self {
        let state = spec
            .rows
            .iter()
            .map(|row| {
                let mut st = RowState {
                    enabled: true,
                    visible: true,
                    index: -1,
                    ..Default::default()
                };
                match row {
                    Row::Spin { min, max, .. } => {
                        st.min = *min;
                        st.max = *max;
                        st.int = *min;
                    }
                    Row::Ratio { max, .. } => {
                        st.min = 0;
                        st.max = *max;
                    }
                    Row::Rotation { .. } => {
                        st.min = -36000;
                        st.max = 36000;
                    }
                    Row::Scaled { default_max, .. } => {
                        st.min = 0;
                        st.max = *default_max;
                    }
                    Row::AutoLoop { .. } => {
                        st.min = 1;
                        st.max = 3600;
                        st.int = 5;
                    }
                    Row::Combo {
                        items: Items::Fixed(items),
                        ..
                    } => {
                        st.items = items.iter().map(|s| s.to_string()).collect();
                        // A combo with fixed items shows its first one until loaded.
                        st.index = 0;
                    }
                    _ => {}
                }
                st
            })
            .collect();
        Self {
            spec,
            state,
            item: None,
            device: String::new(),
            width: 0,
            height: 0,
            shell_allowed: true,
            lists_loaded: false,
        }
    }

    /// The item kind it is for.
    pub fn kind(&self) -> ItemKind {
        self.spec.kind
    }

    /// The combo lists come from the database once, when the section is built.
    pub fn load_lists(&mut self, cx: &Ctx) {
        for (row, st) in self.spec.rows.iter().zip(self.state.iter_mut()) {
            if let Row::Combo {
                items: Items::Db(list),
                ..
            } = row
            {
                st.items = cx.host.list(*list);
                st.index = if st.items.is_empty() { -1 } else { 0 };
            }
        }
        self.lists_loaded = true;
    }

    fn reload_osc_outputs(&mut self, cx: &Ctx) {
        for (row, st) in self.spec.rows.iter().zip(self.state.iter_mut()) {
            if let Row::Combo {
                items: Items::Db(ListKind::OscOutput),
                ..
            } = row
            {
                st.items = cx.host.list(ListKind::OscOutput);
                st.index = if st.items.is_empty() { -1 } else { 0 };
            }
        }
    }

    /// Loads one row from the command. `scaled` rows are left to `set_positions`.
    fn load_row(&mut self, cx: &Ctx, item: ItemId, i: usize) {
        let osc = cx.config_is_true("EnableOscInputControl");
        let row = self.spec.rows[i].clone();
        let st = &mut self.state[i];
        match row {
            Row::Combo { prop, .. } => {
                let text = cx.get(item, prop).as_text();
                st.index = st
                    .items
                    .iter()
                    .position(|t| *t == text)
                    .map(|p| p as i32)
                    .unwrap_or(-1);
            }
            Row::Spin {
                prop,
                offset,
                load: true,
                ..
            } => {
                st.int = bound(st.min, cx.get(item, prop).as_int() + offset, st.max);
            }
            Row::Check {
                prop,
                gate,
                load: true,
                ..
            } => match gate {
                Gate::Always => st.on = cx.get(item, prop).as_bool(),
                Gate::OscDisables => {
                    st.enabled = osc;
                    st.on = osc && cx.get(item, prop).as_bool();
                }
                Gate::OscHides => {
                    st.visible = osc;
                    st.on = osc && cx.get(item, prop).as_bool();
                }
            },
            Row::Ratio { prop, .. } => {
                st.int = bound(
                    st.min,
                    int_from_float_arg(cx.get(item, prop).as_float() * 100.0),
                    st.max,
                );
            }
            Row::Rotation { prop, .. } => {
                let rotation = cx.get(item, prop).as_float();
                st.int = bound(st.min, int_from_float_arg(rotation * 100.0), st.max);
                st.float = round_decimals((rotation as f64).clamp(-360.0, 360.0), 2);
            }
            Row::Text { prop, .. } | Row::Color { prop, .. } => {
                st.text = cx.get(item, prop).as_text();
            }
            Row::AutoLoop { .. } => {
                st.on = cx.get(item, "autoLoop").as_bool();
                st.int = bound(st.min, cx.get(item, "autoLoopDelay").as_int(), st.max);
            }
            _ => {}
        }
    }

    /// `setPositionValues`: ranges from the resolution, then the values.
    fn set_positions(&mut self, cx: &Ctx, item: ItemId) {
        for i in 0..self.spec.rows.len() {
            if let Row::Scaled {
                prop, axis, lo, hi, ..
            } = self.spec.rows[i]
            {
                let res = match axis {
                    Axis::Width => self.width,
                    Axis::Height => self.height,
                };
                let st = &mut self.state[i];
                st.min = lo * res;
                st.max = hi * res;
                let value = cx.get(item, prop).as_float() * res as f32;
                st.int = bound(st.min, int_from_float_arg(value), st.max);
            }
        }
    }

    /// The format of `channel` on `device`, if the device is known and has it.
    fn resolution(cx: &Ctx, device: &str, channel: i32) -> Option<Option<(i32, i32)>> {
        let formats = cx.channel_formats(device)?;
        if channel < 1 || channel as usize > formats.len() {
            return Some(None);
        }
        let format = cx.host.format(&formats[channel as usize - 1]);
        Some(Some((format.width, format.height)))
    }

    fn load_unscaled(&mut self, cx: &Ctx, item: ItemId) {
        // The C++ sets every slider from the command on each load
        // (InspectorChromaWidget::rundownItemSelected): a chroma slider left
        // apart from its value follows it again.
        for st in &mut self.state {
            st.detached = None;
        }
        for i in 0..self.spec.rows.len() {
            if !matches!(self.spec.rows[i], Row::Scaled { .. }) {
                self.load_row(cx, item, i);
            }
        }
    }

    /// The Auto-Loop row's box (`switch`) or delay spin box.
    fn write_auto_loop(&mut self, cx: &mut Ctx, i: usize, switch: bool) {
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        let Row::AutoLoop { multi } = self.spec.rows[i] else {
            return;
        };
        let st = &self.state[i];
        let (prop, value) = if switch {
            ("autoLoop", Value::Bool(st.on))
        } else {
            ("autoLoopDelay", Value::Int(st.int))
        };
        if multi {
            cx.apply(item, prop, value);
        } else {
            cx.set(item, prop, value);
        }
    }

    fn write(&mut self, cx: &mut Ctx, i: usize) {
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        let row = self.spec.rows[i].clone();
        let st = self.state[i].clone();
        let set = |cx: &mut Ctx, prop: &str, value: Value, multi: bool| {
            if multi {
                cx.apply(item, prop, value);
            } else {
                cx.set(item, prop, value);
            }
        };
        match row {
            Row::Combo {
                prop,
                multi,
                preview,
                ..
            } => {
                let text = usize::try_from(st.index)
                    .ok()
                    .and_then(|i| st.items.get(i))
                    .cloned()
                    .unwrap_or_default();
                set(cx, prop, Value::Text(text.clone()), multi);
                if self.spec.quirk == Quirk::FileRecorder && prop == "codec" {
                    let output = cx.get(item, "output").as_text();
                    if let Some((output, preset)) = file_recorder_codec(&text, &output) {
                        // setText fires textChanged, which writes both back.
                        self.state[0].text = output.clone();
                        self.state[2].text = preset.to_string();
                        cx.set(item, "output", Value::Text(output));
                        cx.set(item, "preset", Value::Text(preset.to_string()));
                    }
                }
                if preview {
                    cx.preview();
                }
            }
            Row::Spin {
                prop,
                offset,
                multi,
                preview,
                ..
            } => {
                set(cx, prop, Value::Int(st.int - offset), multi);
                if preview {
                    cx.preview();
                }
            }
            Row::Check { prop, multi, .. } => set(cx, prop, Value::Bool(st.on), multi),
            Row::Ratio {
                prop, via_double, ..
            } => {
                let value = if via_double {
                    ((st.int as f32) as f64 / 100.0) as f32
                } else {
                    st.int as f32 / 100.0
                };
                cx.set(item, prop, Value::Float(value));
                cx.preview();
            }
            Row::Scaled { prop, axis, .. } => {
                let res = match axis {
                    Axis::Width => self.width,
                    Axis::Height => self.height,
                };
                cx.set(item, prop, Value::Float(st.int as f32 / res as f32));
                cx.preview();
            }
            Row::Text { prop, .. } | Row::Color { prop, .. } => {
                cx.set(item, prop, Value::Text(st.text))
            }
            Row::AutoLoop { .. } => self.write_auto_loop(cx, i, true),
            Row::Rotation { .. } => {}
        }
    }

    fn row_ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx, i: usize, layout: &section::FormLayout) {
        let row = self.spec.rows[i].clone();
        let id = (self.spec.kind, i);
        let enabled_base = self.state[i].enabled;
        let mut changed = false;
        let (mut switch_changed, mut delay_changed) = (false, false);
        match &row {
            Row::Combo { .. } => {
                let st = &mut self.state[i];
                let items = st.items.clone();
                changed = layout.wide(ui, |ui| {
                    section::combo(ui, id, &items, &mut st.index, enabled_base).is_some()
                });
            }
            Row::Spin { unit, suffix, .. } => {
                let mut enabled = enabled_base;
                if self.spec.quirk == Quirk::Shell && row.label() == "Give up after" {
                    enabled = self.state.iter().zip(&self.spec.rows).any(|(s, r)| {
                        matches!(
                            r,
                            Row::Check {
                                prop: "waitForFinish",
                                ..
                            }
                        ) && s.on
                    });
                }
                let st = &mut self.state[i];
                let spin = |ui: &mut egui::Ui| {
                    section::spin(ui, &mut st.int, st.min, st.max, suffix, enabled)
                };
                if unit.is_empty() {
                    changed = layout.wide(ui, spin);
                } else {
                    changed = layout.field(ui, spin);
                    ui.label(*unit);
                }
            }
            Row::Check { label, .. } => {
                let st = &mut self.state[i];
                if self.spec.quirk == Quirk::Shell && *label == "Wait for it" {
                    let response = ui
                        .add_enabled(st.enabled, caspar_widgets::CheckBox::new(&mut st.on, "hold the rundown until it exits"))
                        .on_hover_text("The client stops responding until the program exits or the timeout runs out.");
                    crate::undo::probe(ui, &response);
                    changed = response.changed();
                } else {
                    changed = section::check(ui, &mut st.on, "", st.enabled);
                }
            }
            Row::Ratio { .. } | Row::Scaled { .. } => {
                // The chroma key's sliders drive their spin boxes from
                // sliderMoved only: a click on the groove, a key or the wheel
                // moves the slider and leaves the value (item 399).
                let chroma = self.spec.kind == ItemKind::Chroma;
                let st = &mut self.state[i];
                layout.wide(ui, |ui| {
                    let (slider_w, spin_w) = slider_split(ui, layout.field_w + layout.unit_span);
                    ui.spacing_mut().slider_width = slider_w;
                    if chroma {
                        let mut at = match st.detached {
                            Some((at, left)) if left == st.int => at,
                            _ => st.int,
                        };
                        let (slid, moved) =
                            section::slider_moved(ui, &mut at, st.min, st.max, true);
                        if moved {
                            changed |= at != st.int;
                            st.int = at;
                            st.detached = None;
                        } else if slid {
                            st.detached = Some((at, st.int));
                        }
                    } else {
                        changed |= section::slider(ui, &mut st.int, st.min, st.max, true);
                    }
                    section::field_of_width(ui, spin_w, |ui| {
                        if section::spin(ui, &mut st.int, st.min, st.max, "", true) {
                            changed = true;
                            st.detached = None;
                        }
                    });
                });
            }
            Row::Rotation { prop, .. } => {
                let st = &mut self.state[i];
                let mut slider_moved = false;
                let mut spin_moved = false;
                layout.wide(ui, |ui| {
                    let (slider_w, spin_w) = slider_split(ui, layout.field_w + layout.unit_span);
                    ui.spacing_mut().slider_width = slider_w;
                    // singleStep 100, pageStep 1000 (InspectorRotationWidget.ui).
                    slider_moved =
                        section::slider_steps(ui, &mut st.int, (st.min, st.max), (100, 1000));
                    section::field_of_width(ui, spin_w, |ui| {
                        spin_moved =
                            section::double_spin(ui, &mut st.float, -360.0, 360.0, 2, 1.0, "");
                    });
                });
                if let Some(item) = cx.alive(self.item) {
                    if slider_moved {
                        cx.set(item, prop, Value::Float(st.int as f32 / 100.0));
                        st.float = round_decimals((st.int as f32 / 100.0) as f64, 2);
                        cx.preview();
                    } else if spin_moved {
                        cx.set(item, prop, Value::Float(st.float as f32));
                        st.int = bound(st.min, (st.float * 100.0) as i32, st.max);
                        cx.preview();
                    }
                }
            }
            Row::Text {
                warn_empty,
                hint,
                tooltip,
                prop,
                ..
            } => {
                let st = &mut self.state[i];
                // Html and OSC test isEmpty(); the shell command line tests trimmed().isEmpty().
                let empty = if *prop == "commandLine" {
                    st.text.trim().is_empty()
                } else {
                    st.text.is_empty()
                };
                let warn = (*warn_empty && empty).then_some(FIREBRICK);
                let tip = if self.spec.quirk == Quirk::OscOutput && *prop == "path" {
                    osc_filters()
                } else {
                    tooltip.to_string()
                };
                let response = layout.wide(ui, |ui| {
                    section::line_edit(ui, &mut st.text, true, warn, hint)
                });
                let response = if tip.is_empty() {
                    response
                } else {
                    response.on_hover_text(tip)
                };
                changed = response.changed();
            }
            Row::Color { .. } => {
                let st = &mut self.state[i];
                let button_w = ui.spacing().interact_size.x;
                let edit_w =
                    layout.field_w + layout.unit_span - button_w - ui.spacing().item_spacing.x;
                changed = section::field_of_width(ui, edit_w, |ui| {
                    section::line_edit(ui, &mut st.text, true, None, "").changed()
                });
                let (a, r, g, b) =
                    crate::widget_values::parse_argb_hex(&st.text).unwrap_or((255, 255, 255, 255));
                let mut colour = egui::Color32::from_rgba_unmultiplied(r, g, b, a);
                let response = egui::color_picker::color_edit_button_srgba(
                    ui,
                    &mut colour,
                    egui::color_picker::Alpha::OnlyBlend,
                );
                crate::undo::probe(ui, &response);
                if response.changed() {
                    let [r, g, b, a] = colour.to_srgba_unmultiplied();
                    st.text = crate::widget_values::argb_hex(a, r, g, b);
                    changed = true;
                }
            }
            Row::AutoLoop { .. } => {
                let st = &mut self.state[i];
                layout.wide(ui, |ui| {
                    switch_changed = section::check(ui, &mut st.on, "", true);
                    // What the tick box really took (it is at least the field's height).
                    let rest = ui.available_width();
                    section::field_of_width(ui, rest, |ui| {
                        delay_changed =
                            section::spin(ui, &mut st.int, st.min, st.max, " sec", true);
                    });
                });
            }
        }
        if changed && !matches!(row, Row::Rotation { .. }) {
            self.write(cx, i);
        }
        // The box and the delay are two slots in the C++ widget
        // (`autoLoopChanged` / `autoLoopDelayChanged`): each writes only its
        // own property, so a new delay never sets the switch again (which
        // would restart a running loop's countdown).
        if switch_changed {
            self.write_auto_loop(cx, i, true);
        }
        if delay_changed {
            self.write_auto_loop(cx, i, false);
        }
    }
}

impl Section for FormSection {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        if !self.lists_loaded {
            self.load_lists(cx);
        }
        self.item = None;
        for st in &mut self.state {
            st.detached = None;
        }
        let Some(sel) = cx.selection.cloned() else {
            return;
        };
        self.device = sel.library.device_name.clone();
        if self.spec.quirk == Quirk::Shell {
            // Read every time: the setting can change in another window.
            self.shell_allowed = cx.config_is_true("AllowShellCommands");
        }
        if sel.kind != self.spec.kind {
            return;
        }
        self.item = Some(sel.item);
        if self.spec.quirk == Quirk::Resolution {
            let channel = cx.get(sel.item, "channel").as_int();
            // The C++ indexes the format list without a check here and crashes on
            // a channel the server does not have; the port leaves the rows as they are.
            if let Some(Some((w, h))) = Self::resolution(cx, &self.device, channel) {
                self.width = w;
                self.height = h;
                self.set_positions(cx, sel.item);
            }
        }
        self.load_unscaled(cx, sel.item);
    }

    fn device_changed(&mut self, cx: &mut Ctx, device: &str) {
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        match self.spec.quirk {
            Quirk::Resolution => {
                let channel = cx.get(item, "channel").as_int();
                match Self::resolution(cx, device, channel) {
                    // Device unknown: the other rows still reload.
                    None => {}
                    // The C++ returns here, past the rest of the reload.
                    Some(None) => return,
                    Some(Some((w, h))) => {
                        self.width = w;
                        self.height = h;
                        self.set_positions(cx, item);
                    }
                }
                self.load_unscaled(cx, item);
            }
            Quirk::RouteChannelMax if !device.is_empty() => {
                let count = cx.channel_formats(device).map(|f| f.len()).unwrap_or(1) as i32;
                if let Some(st) = self.state.first_mut() {
                    st.max = count;
                    st.min = st.min.min(count);
                    st.int = bound(st.min, st.int, st.max);
                }
            }
            _ => {}
        }
    }

    fn channel_changed(&mut self, cx: &mut Ctx, channel: i32) {
        if self.spec.quirk != Quirk::Resolution {
            return;
        }
        let Some(item) = cx.alive(self.item) else {
            return;
        };
        let device = cx
            .selection
            .map(|s| s.library.device_name.clone())
            .unwrap_or_default();
        if let Some(Some((w, h))) = Self::resolution(cx, &device, channel) {
            self.width = w;
            self.height = h;
            self.set_positions(cx, item);
        }
        self.load_unscaled(cx, item);
    }

    fn osc_output_changed(&mut self, cx: &mut Ctx) {
        if self.spec.quirk == Quirk::OscOutput {
            self.reload_osc_outputs(cx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        if self.spec.quirk == Quirk::Shell && !self.shell_allowed {
            ui.colored_label(
                FIREBRICK,
                "Shell commands are turned off. Settings \u{2192} General \u{2192} Rundown.",
            );
        }
        let output_warn = self.spec.quirk == Quirk::OscOutput && {
            let st = &self.state[0];
            usize::try_from(st.index)
                .ok()
                .and_then(|i| st.items.get(i))
                .map(|s| s.is_empty())
                .unwrap_or(true)
        };
        let shown = || {
            self.spec
                .rows
                .iter()
                .zip(&self.state)
                .filter(|(_, st)| st.visible)
                .map(|(row, _)| row)
        };
        let unit_w = shown()
            .map(|row| match row {
                Row::Spin { unit, .. } => section::text_width(ui, unit),
                _ => 0.0,
            })
            .fold(0.0, f32::max);
        let layout = section::FormLayout::new(ui, shown().map(|row| row.label()), unit_w);
        // Rows rather than an egui Grid: a row without a unit stretches over
        // the unit column, as the .ui files' fields do.
        ui.vertical(|ui| {
            for i in 0..self.spec.rows.len() {
                if !self.state[i].visible {
                    continue;
                }
                let label = self.spec.rows[i].label();
                let label_enabled = self.state[i].enabled;
                let check_row = matches!(self.spec.rows[i], Row::Check { .. });
                ui.horizontal(|ui| {
                    if check_row {
                        // A label beside a lone tick box is a 20 px QLabel in
                        // a grid 6 apart: 26 px a row, against 28 for fields.
                        ui.set_min_height(CHECK_LABEL_ROW);
                    }
                    if output_warn && i == 0 {
                        layout.label(ui, egui::RichText::new(label).color(FIREBRICK), true);
                    } else if let Some(tip) = label_tip(self.spec.kind, label) {
                        layout
                            .label(ui, label, label_enabled)
                            .on_hover_text(tip)
                            .on_disabled_hover_text(tip);
                    } else {
                        layout.label(ui, label, label_enabled);
                    }
                    self.row_ui(ui, cx, i, &layout);
                });
            }
        });
        let _ = InspectorEvent::Preview;
    }
}

/// A slider and the spin box beside it sharing a field `width` wide: the
/// spin box as wide as the .ui files make it, the slider the rest.
fn slider_split(ui: &egui::Ui, width: f32) -> (f32, f32) {
    let spin_w = 64.0;
    let slider_w = (width - spin_w - ui.spacing().item_spacing.x).max(40.0);
    (slider_w, spin_w)
}

/// The tooltip a field label carries in the .ui file, where it has one.
pub fn label_tip(kind: ItemKind, label: &str) -> Option<&'static str> {
    match (kind, label) {
        (ItemKind::Movie, "Seek") => Some("Start playback at this frame"),
        (ItemKind::Movie, "Length") => {
            Some("Stop playback at this frame relative to the seek frame")
        }
        _ => None,
    }
}

#[cfg(test)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movie_seek_and_length_labels_carry_their_tooltips() {
        let specs = specs();
        let movie = specs.iter().find(|s| s.kind == ItemKind::Movie).unwrap();
        let tips: Vec<_> = movie
            .rows
            .iter()
            .filter_map(|r| label_tip(movie.kind, r.label()))
            .collect();
        assert_eq!(
            tips,
            [
                "Start playback at this frame",
                "Stop playback at this frame relative to the seek frame"
            ]
        );
    }

    #[test]
    fn every_form_kind_is_unique() {
        let specs = specs();
        let mut kinds: Vec<ItemKind> = specs.iter().map(|s| s.kind).collect();
        kinds.sort_by_key(|k| format!("{k:?}"));
        kinds.dedup();
        assert_eq!(kinds.len(), specs.len());
    }

    #[test]
    fn codec_renames_the_output_and_sets_the_preset() {
        assert_eq!(
            file_recorder_codec("h264", "folder/take.mxf"),
            Some(("take.mp4".to_string(), H264_PRESET))
        );
        assert_eq!(
            file_recorder_codec("dnxhd", "take.mp4"),
            Some(("take.mxf".to_string(), DNXHD_PRESET))
        );
        assert_eq!(file_recorder_codec("prores", "take.mov"), None);
    }

    #[test]
    fn osc_filters_list_item_then_rundown_control() {
        let text = osc_filters();
        assert!(text.starts_with("Item Control\n/control/#UID#/stop\n"));
        assert!(text.contains("\n\nRundown Control\n/control/up\n/control/down\n"));
        assert!(text.ends_with("/control/playnowifchannel"));
    }

    fn fill_section() -> FormSection {
        FormSection::new(
            specs()
                .into_iter()
                .find(|s| s.kind == ItemKind::Fill)
                .unwrap(),
        )
    }

    /// Runs `f` with a context for `selection` on `host`.
    fn with_cx<R>(
        host: &mut crate::mock::MockHost,
        selection: &crate::section::Selection,
        f: impl FnOnce(&mut Ctx) -> R,
    ) -> R {
        let mut out = Vec::new();
        let mut cx = Ctx {
            host,
            selection: Some(selection),
            out: &mut out,
        };
        f(&mut cx)
    }

    // difference: panel-inspector/out-range-channel-lookups-guarded
    #[test]
    fn a_channel_past_the_servers_formats_is_no_format() {
        let mut host = crate::mock::MockHost::new();
        // Studio has two channels; the item is on channel 5.
        let id = host.add(
            ItemKind::Fill,
            "FILL",
            "f",
            &[
                ("channel", Value::Int(5)),
                ("positionX", Value::Float(0.25)),
            ],
        );
        let selection = host.select(id);
        let mut section = fill_section();
        with_cx(&mut host, &selection, |cx| {
            assert_eq!(FormSection::resolution(cx, "Studio", 5), Some(None));
            assert_eq!(FormSection::resolution(cx, "Studio", 0), Some(None));
            assert_eq!(FormSection::resolution(cx, "Nowhere", 1), None);
            section.rundown_item_selected(cx);
            section.device_changed(cx, "Studio");
        });
        // No format: the rows are not measured.
        assert_eq!((section.width, section.height), (0, 0));
    }

    // difference: panel-inspector/devicechanged-no-longer-leaves-signals-blocked
    #[test]
    fn an_unknown_server_does_not_leave_the_section_dead() {
        let mut host = crate::mock::MockHost::new();
        let id = host.add(
            ItemKind::Fill,
            "FILL",
            "f",
            &[("useMipmap", Value::Bool(true))],
        );
        host.devices[1].channel_formats = "720p5000".into();
        let selection = host.select(id);
        let mut section = fill_section();
        with_cx(&mut host, &selection, |cx| {
            section.rundown_item_selected(cx);
            assert_eq!((section.width, section.height), (1920, 1080));
            cx.set(id, "useMipmap", Value::Bool(false));
            section.device_changed(cx, "Nowhere");
            // The other rows still reloaded.
            let mipmap = section
                .spec
                .rows
                .iter()
                .position(|r| r.label() == "Use Mipmapping")
                .unwrap();
            assert!(!section.state[mipmap].on);
            // And the section still follows the next change.
            section.device_changed(cx, "Backup");
            assert_eq!((section.width, section.height), (1280, 720));
        });
    }

    // difference: panel-inspector/resolution-0-writes-inf-into-width
    #[test]
    fn a_resolution_of_zero_writes_inf() {
        let mut host = crate::mock::MockHost::new();
        let id = host.add(ItemKind::Fill, "FILL", "f", &[("channel", Value::Int(9))]);
        let selection = host.select(id);
        let mut section = fill_section();
        with_cx(&mut host, &selection, |cx| {
            section.rundown_item_selected(cx);
            assert_eq!(section.width, 0);
            section.state[0].int = 100;
            section.write(cx, 0);
        });
        use crate::host::InspectorHost;
        assert_eq!(host.get(id, "positionX"), Value::Float(f32::INFINITY));
    }

    // difference: panel-inspector/solidcolor-fadetoblack-never-load-use-auto
    #[test]
    fn solid_colour_and_fade_to_black_never_load_use_auto() {
        for kind in [ItemKind::SolidColor, ItemKind::FadeToBlack] {
            let mut host = crate::mock::MockHost::new();
            let id = host.add(kind, "", "x", &[("useAuto", Value::Bool(true))]);
            let selection = host.select(id);
            let mut section =
                FormSection::new(specs().into_iter().find(|s| s.kind == kind).unwrap());
            let row = section
                .spec
                .rows
                .iter()
                .position(|r| r.label() == "Use auto")
                .unwrap();
            with_cx(&mut host, &selection, |cx| {
                section.rundown_item_selected(cx)
            });
            assert!(!section.state[row].on, "{kind:?}");
        }
        // Other kinds load it.
        let mut host = crate::mock::MockHost::new();
        let id = host.add(
            ItemKind::Still,
            "STILL",
            "x",
            &[("useAuto", Value::Bool(true))],
        );
        let selection = host.select(id);
        let mut section = FormSection::new(
            specs()
                .into_iter()
                .find(|s| s.kind == ItemKind::Still)
                .unwrap(),
        );
        let row = section
            .spec
            .rows
            .iter()
            .position(|r| r.label() == "Use auto")
            .unwrap();
        with_cx(&mut host, &selection, |cx| {
            section.rundown_item_selected(cx)
        });
        assert!(section.state[row].on);
    }
}
