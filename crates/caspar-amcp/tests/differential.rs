//! Differential test: random arguments for every AMCP command builder, run
//! through the port and through the original's own `CasparDevice`
//! (`oracle/amcp_oracle.cpp`, `commands` mode), which must write the same
//! text for each.
//!
//! The golden test (`golden.rs`) checks a fixed list of hand-picked cases;
//! this one generates new ones every run: floats on Qt's `%g` edge cases
//! (six significant digits, exponent switch, ties, `-0`, subnormals, the
//! float limits, NaN and infinities), unicode names, quotes, backslashes,
//! control characters, empty fields and channel/layer extremes.
//!
//! It needs the compiled oracle; without one it says so and passes:
//!
//! ```text
//! oracle/differential_amcp/build.sh /path/to/casparcg-client
//! AMCP_ORACLE=oracle/differential_amcp/build/amcp_oracle \
//!     cargo test -p caspar-amcp --test differential
//! ```
//!
//! `DIFF_CASES` sets the number of cases (default 500; the nightly run uses
//! 10,000), `DIFF_SEED` replays a run (it is printed on failure) and
//! `DIFF_REQUIRE_ORACLE=1` turns a missing oracle into a failure (CI).
//!
//! Strings never hold `|` (the case file's separator), and never `%`
//! followed by a digit or `L`: the original substitutes such a `%N` in a name
//! with a later argument, which the port deliberately does not (PORTING.md,
//! *Deliberate differences*; pinned in `golden/commands.divergent`). Nor do
//! they start with U+FEFF, which the oracle's `QString::fromUtf8` drops while
//! reading the case file (the client itself never decodes a name).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use caspar_amcp::commands::{self as c, Corners};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

/// One argument of a builder, in the type the original's method takes.
#[derive(Clone, Debug)]
enum Arg {
    I(i32),
    F(f32),
    S(String),
    B(bool),
}

/// A call: the oracle's method name and its arguments.
#[derive(Clone, Debug)]
struct Case {
    method: &'static str,
    args: Vec<Arg>,
}

/// Every method `amcp_oracle commands` knows, with its argument kinds
/// (I int, F float, S string, B bool) as the oracle reads them.
const METHODS: &[(&str, &str)] = &[
    ("refreshData", ""),
    ("refreshMedia", ""),
    ("refreshTemplate", ""),
    ("refreshChannels", ""),
    ("refreshThumbnail", ""),
    ("refreshFlashVersion", ""),
    ("refreshServerVersion", ""),
    ("refreshTemplateHostVersion", ""),
    ("retrieveThumbnail", "S"),
    ("sendCommand", "S"),
    ("clearChannel", "I"),
    ("clearMixerChannel", "I"),
    ("clearVideolayer", "II"),
    ("clearMixerVideolayer", "II"),
    ("pause", "II"),
    ("resume", "II"),
    ("stop", "II"),
    ("play", "II"),
    ("print", "IS"),
    ("loadRouteChannel", "III"),
    ("loadRouteChannelDelay", "IIII"),
    ("playRouteChannel", "III"),
    ("playRouteChannelDelay", "IIII"),
    ("loadRouteVideolayer", "IIII"),
    ("loadRouteVideolayerDelay", "IIIII"),
    ("playRouteVideolayer", "IIII"),
    ("playRouteVideolayerDelay", "IIIII"),
    ("addTemplate", "IIISB"),
    ("addTemplateData", "IIISBS"),
    ("invokeTemplate", "IIIS"),
    ("nextTemplate", "III"),
    ("playTemplate", "III"),
    ("playTemplateName", "IIIS"),
    ("playTemplateData", "IIISS"),
    ("removeTemplate", "III"),
    ("stopTemplate", "III"),
    ("updateTemplate", "IIIS"),
    ("playHtml", "IISSISSB"),
    ("loadHtml", "IISSISSBB"),
    ("playMovie", "IISSISSIIBB"),
    ("loadMovie", "IISSISSIIBBB"),
    ("playAudio", "IISSISSBB"),
    ("loadAudio", "IISSISSBB"),
    ("playColor", "IISSISSB"),
    ("loadColor", "IISSISSB"),
    ("playStill", "IISSISSB"),
    ("loadStill", "IISSISSB"),
    ("startFileRecorder", "ISSB"),
    ("stopFileRecorder", "IS"),
    ("startStream", "IIIBSII"),
    ("stopStream", "II"),
    ("playDeviceInput", "IIIS"),
    ("loadDeviceInput", "IIIS"),
    ("playImageScroll", "IISIIBB"),
    ("loadImageScroll", "IISIIBB"),
    ("setCommit", "I"),
    ("setReset", "II"),
    ("setChroma", "IISFFF"),
    ("setBlendMode", "IIS"),
    ("setGrid", "IIISB"),
    ("setKeyer", "IIIB"),
    ("setVolume", "IIFB"),
    ("setVolumeTween", "IIFISB"),
    ("setOpacity", "IIFB"),
    ("setOpacityTween", "IIFISB"),
    ("setBrightness", "IIFB"),
    ("setBrightnessTween", "IIFISB"),
    ("setContrast", "IIFB"),
    ("setContrastTween", "IIFISB"),
    ("setSaturation", "IIFB"),
    ("setSaturationTween", "IIFISB"),
    ("setRotation", "IIFB"),
    ("setRotationTween", "IIFISB"),
    ("setLevels", "IIFFFFFB"),
    ("setLevelsTween", "IIFFFFFISB"),
    ("setFill", "IIFFFFBB"),
    ("setFillTween", "IIFFFFISBB"),
    ("setClipping", "IIFFFFB"),
    ("setClippingTween", "IIFFFFISB"),
    ("setCrop", "IIFFFFB"),
    ("setCropTween", "IIFFFFISB"),
    ("setPerspective", "IIFFFFFFFFBB"),
    ("setPerspectiveTween", "IIFFFFFFFFISBB"),
    ("setAnchor", "IIFFB"),
    ("setAnchorTween", "IIFFISB"),
    ("setMasterVolume", "IF"),
    ("setLoop", "IIB"),
];

// ---------------------------------------------------------------------------
// Generators

/// Channels, layers, durations, ports: small values most of the time, and
/// the extremes a typed-in or corrupted rundown can hold.
fn int() -> impl Strategy<Value = i32> {
    prop_oneof![
        6 => 0..=30i32,
        1 => Just(-1),
        1 => Just(i32::MIN),
        1 => Just(i32::MAX),
        1 => prop::sample::select(vec![9999, 10000, 65535, 65536, -2, 999_999, 1_000_000]),
        2 => any::<i32>(),
    ]
}

/// Floats where Qt's `QString::number(f)` (`%g`, six significant digits) is
/// most likely to differ from a careless port.
fn float() -> impl Strategy<Value = f32> {
    let edges = vec![
        0.0f32,
        -0.0,
        1.0,
        -1.0,
        0.5,
        0.1,
        1.0 / 3.0,
        2.0 / 3.0,
        0.000_1,
        0.000_099_999_99,
        0.000_01,
        1e-5,
        9.999_99e-5,
        0.000_100_000_5,
        99_999.95,
        999_999.0,
        999_999.5,
        1_000_000.0,
        1_234_567.0,
        123_456.5,
        123_456.45,
        1.000_000_5,
        2.5e-6,
        0.123_456_5,
        1e10,
        1e-10,
        -1e-38,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        f32::EPSILON,
        1e-45, // the smallest subnormal
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    prop_oneof![
        3 => prop::sample::select(edges),
        3 => -2.0f32..2.0,
        1 => -1000.0f32..1000.0,
        // Values printed with exactly six significant digits and a tie at
        // the seventh: n.nnnnn5 x 10^e.
        2 => (100_000i32..1_000_000, -8i32..8).prop_map(|(m, e)| {
            ((f64::from(m) + 0.5) * 10f64.powi(e - 5)) as f32
        }),
        2 => any::<f32>(),
    ]
}

/// A piece of a string: plain words, and every kind of character a name in
/// a rundown can hold that AMCP has to quote or escape.
fn piece() -> impl Strategy<Value = String> {
    let fixed: Vec<&str> = vec![
        " ",
        "  ",
        "\"",
        "\\",
        "\\\\",
        "\r",
        "\n",
        "\r\n",
        "\t",
        "'",
        "%",
        "%%",
        "% ",
        "%a",
        "%-",
        "#",
        "{",
        "}",
        "[",
        "]",
        ":",
        "=",
        "/",
        ".",
        ",",
        ";",
        "&",
        "<",
        ">",
        "\u{0}",
        "\u{1}",
        "\u{7f}",
        "é",
        "straße",
        "Ünïcödé",
        "中文",
        "日本語",
        "🎬",
        "👩‍👩‍👧",
        "e\u{301}",
        "\u{200b}",
        "\u{200f}",
        "\u{2028}",
        "\u{feff}",
        "\u{fffd}",
        "שלום",
        "ﬁ",
        "İ",
        "ß",
        "\u{10ffff}",
        "MIX",
        "CUT",
        "PUSH",
        "SLIDE",
        "WIPE",
        "Linear",
        "EaseInOutSine",
        "EaseOutInBack",
        "EaseInExponential",
        "LEFT",
        "RIGHT",
        "AMB",
        "CG",
        "PLAY",
        "1-10",
        "LOOP",
        "SEEK",
        "LENGTH",
        "-1",
        "0",
        "1.5",
        "C:\\Media\\clip.mov",
        "folder/clip",
        "<templateData/>",
        "{\"f0\":\"x\"}",
    ];
    prop_oneof![
        4 => prop::sample::select(fixed).prop_map(String::from),
        3 => "[a-zA-Z0-9_]{1,8}",
        1 => any::<char>().prop_map(String::from),
    ]
}

/// A string argument, kept to what the case file can carry (no `|`) and
/// free of `%N`/`%LN` (see the module notes).
fn text() -> impl Strategy<Value = String> {
    prop_oneof![
        1 => Just(String::new()),
        6 => prop::collection::vec(piece(), 1..6).prop_map(|p| p.concat()),
    ]
    .prop_map(|s| clean(&s))
}

/// Remove what the case file cannot carry and the `%N` difference. A
/// leading U+FEFF is also dropped: the oracle reads each field through
/// `QString::fromUtf8`, which strips it, whereas a name in the client's item
/// model keeps it.
fn clean(s: &str) -> String {
    let s = s
        .strip_prefix('\u{feff}')
        .map_or_else(|| s.to_string(), |r| format!("_{r}"));
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '|' => out.push('!'),
            '%' if chars.peek().is_some_and(|n| *n == 'L' || n.is_numeric()) => out.push_str("%_"),
            other => out.push(other),
        }
    }
    out
}

fn arg(kind: char) -> BoxedStrategy<Arg> {
    match kind {
        'I' => int().prop_map(Arg::I).boxed(),
        'F' => float().prop_map(Arg::F).boxed(),
        'S' => text().prop_map(Arg::S).boxed(),
        'B' => any::<bool>().prop_map(Arg::B).boxed(),
        other => unreachable!("kind {other}"),
    }
}

fn case() -> impl Strategy<Value = Case> {
    (0..METHODS.len()).prop_flat_map(|index| {
        let (method, kinds) = METHODS[index];
        kinds
            .chars()
            .map(arg)
            .collect::<Vec<_>>()
            .prop_map(move |args| Case { method, args })
    })
}

// ---------------------------------------------------------------------------
// The case file, as the oracle reads it

/// A float written so that `QString::toFloat` reads back exactly this value:
/// the shortest decimal of the value as a double, which converts to float
/// without rounding (a float's own shortest decimal can read back as a
/// double above `FLT_MAX`, which Qt turns into infinity).
fn float_text(v: f32) -> String {
    if v.is_nan() {
        "nan".into()
    } else if v.is_infinite() {
        if v > 0.0 { "inf" } else { "-inf" }.into()
    } else {
        format!("{:e}", f64::from(v))
    }
}

/// The oracle's escapes: `\r \n \t \\` (and `\xNN`, which a doubled
/// backslash keeps from ever being formed).
fn escape(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn line(case: &Case) -> String {
    let mut line = case.method.to_string();
    for a in &case.args {
        line.push('|');
        match a {
            Arg::I(v) => line.push_str(&v.to_string()),
            Arg::F(v) => line.push_str(&float_text(*v)),
            Arg::S(v) => line.push_str(&escape(v)),
            Arg::B(v) => line.push(if *v { '1' } else { '0' }),
        }
    }
    line
}

/// The oracle's `show`.
fn show(text: &str) -> String {
    let mut shown = String::from("[");
    for ch in text.chars() {
        match ch {
            '\\' => shown.push_str("\\\\"),
            '\r' => shown.push_str("\\r"),
            '\n' => shown.push_str("\\n"),
            '\t' => shown.push_str("\\t"),
            other => shown.push(other),
        }
    }
    shown.push(']');
    shown
}

// ---------------------------------------------------------------------------
// The port

fn port(case: &Case) -> Vec<String> {
    let a = &case.args;
    let i = |n: usize| match a[n - 1] {
        Arg::I(v) => v,
        ref other => panic!("argument {n} is {other:?}"),
    };
    let f = |n: usize| match a[n - 1] {
        Arg::F(v) => v,
        ref other => panic!("argument {n} is {other:?}"),
    };
    let s = |n: usize| match &a[n - 1] {
        Arg::S(v) => v.clone(),
        other => panic!("argument {n} is {other:?}"),
    };
    let b = |n: usize| match a[n - 1] {
        Arg::B(v) => v,
        ref other => panic!("argument {n} is {other:?}"),
    };
    let corners = |n: usize| Corners {
        upper_left: (f(n), f(n + 1)),
        upper_right: (f(n + 2), f(n + 3)),
        lower_right: (f(n + 4), f(n + 5)),
        lower_left: (f(n + 6), f(n + 7)),
    };
    let one = |m: String| vec![m];

    match case.method {
        "refreshData" => one(c::refresh_data()),
        "refreshMedia" => one(c::refresh_media()),
        "refreshTemplate" => one(c::refresh_template()),
        "refreshChannels" => one(c::refresh_channels()),
        "refreshThumbnail" => one(c::refresh_thumbnail()),
        "refreshFlashVersion" => one(c::refresh_flash_version()),
        "refreshServerVersion" => one(c::refresh_server_version()),
        "refreshTemplateHostVersion" => one(c::refresh_template_host_version()),
        "retrieveThumbnail" => one(c::retrieve_thumbnail(&s(1))),
        "sendCommand" => one(c::send_command(&s(1))),
        "clearChannel" => one(c::clear_channel(i(1))),
        "clearMixerChannel" => one(c::clear_mixer_channel(i(1))),
        "clearVideolayer" => one(c::clear_videolayer(i(1), i(2))),
        "clearMixerVideolayer" => one(c::clear_mixer_videolayer(i(1), i(2))),
        "pause" => one(c::pause(i(1), i(2))),
        "resume" => one(c::resume(i(1), i(2))),
        "stop" => one(c::stop(i(1), i(2))),
        "play" => one(c::play(i(1), i(2))),
        "print" => one(c::print(i(1), &s(2))),
        "loadRouteChannel" => one(c::load_route_channel(i(1), i(2), i(3))),
        "loadRouteChannelDelay" => one(c::load_route_channel_delay(i(1), i(2), i(3), i(4))),
        "playRouteChannel" => one(c::play_route_channel(i(1), i(2), i(3))),
        "playRouteChannelDelay" => one(c::play_route_channel_delay(i(1), i(2), i(3), i(4))),
        "loadRouteVideolayer" => one(c::load_route_videolayer(i(1), i(2), i(3), i(4))),
        "loadRouteVideolayerDelay" => {
            one(c::load_route_videolayer_delay(i(1), i(2), i(3), i(4), i(5)))
        }
        "playRouteVideolayer" => one(c::play_route_videolayer(i(1), i(2), i(3), i(4))),
        "playRouteVideolayerDelay" => {
            one(c::play_route_videolayer_delay(i(1), i(2), i(3), i(4), i(5)))
        }
        "addTemplate" => one(c::add_template(i(1), i(2), i(3), &s(4), b(5))),
        "addTemplateData" => one(c::add_template_data(i(1), i(2), i(3), &s(4), b(5), &s(6))),
        "invokeTemplate" => one(c::invoke_template(i(1), i(2), i(3), &s(4))),
        "nextTemplate" => one(c::next_template(i(1), i(2), i(3))),
        "playTemplate" => one(c::play_template(i(1), i(2), i(3))),
        "playTemplateName" => one(c::play_template_name(i(1), i(2), i(3), &s(4))),
        "playTemplateData" => one(c::play_template_data(i(1), i(2), i(3), &s(4), &s(5))),
        "removeTemplate" => one(c::remove_template(i(1), i(2), i(3))),
        "stopTemplate" => one(c::stop_template(i(1), i(2), i(3))),
        "updateTemplate" => one(c::update_template(i(1), i(2), i(3), &s(4))),
        "playHtml" => one(c::play_html(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
        )),
        "loadHtml" => one(c::load_html(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
            b(9),
        )),
        "playMovie" => one(c::play_movie(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            i(8),
            i(9),
            b(10),
            b(11),
        )),
        "loadMovie" => one(c::load_movie(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            i(8),
            i(9),
            b(10),
            b(11),
            b(12),
        )),
        "playAudio" => one(c::play_audio(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
            b(9),
        )),
        "loadAudio" => one(c::load_audio(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
            b(9),
        )),
        "playColor" => one(c::play_color(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
        )),
        "loadColor" => one(c::load_color(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
        )),
        "playStill" => one(c::play_still(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
        )),
        "loadStill" => one(c::load_still(
            i(1),
            i(2),
            &s(3),
            &s(4),
            i(5),
            &s(6),
            &s(7),
            b(8),
        )),
        "startFileRecorder" => one(c::start_file_recorder(i(1), &s(2), &s(3), b(4))),
        "stopFileRecorder" => one(c::stop_file_recorder(i(1), &s(2))),
        "startStream" => one(c::start_stream(i(1), i(2), i(3), b(4), &s(5), i(6), i(7))),
        "stopStream" => one(c::stop_stream(i(1), i(2))),
        "playDeviceInput" => one(c::play_device_input(i(1), i(2), i(3), &s(4))),
        "loadDeviceInput" => one(c::load_device_input(i(1), i(2), i(3), &s(4))),
        "playImageScroll" => one(c::play_image_scroll(
            i(1),
            i(2),
            &s(3),
            i(4),
            i(5),
            b(6),
            b(7),
        )),
        "loadImageScroll" => one(c::load_image_scroll(
            i(1),
            i(2),
            &s(3),
            i(4),
            i(5),
            b(6),
            b(7),
        )),
        "setCommit" => one(c::set_commit(i(1))),
        "setReset" => one(c::set_reset(i(1), i(2))),
        "setChroma" => one(c::set_chroma(i(1), i(2), &s(3), f(4), f(5), f(6))),
        "setBlendMode" => one(c::set_blend_mode(i(1), i(2), &s(3))),
        "setGrid" => one(c::set_grid(i(1), i(2), i(3), &s(4), b(5))),
        "setKeyer" => one(c::set_keyer(i(1), i(2), i(3), b(4))),
        "setVolume" => one(c::set_volume(i(1), i(2), f(3), b(4))),
        "setVolumeTween" => one(c::set_volume_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setOpacity" => one(c::set_opacity(i(1), i(2), f(3), b(4))),
        "setOpacityTween" => one(c::set_opacity_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setBrightness" => one(c::set_brightness(i(1), i(2), f(3), b(4))),
        "setBrightnessTween" => one(c::set_brightness_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setContrast" => one(c::set_contrast(i(1), i(2), f(3), b(4))),
        "setContrastTween" => one(c::set_contrast_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setSaturation" => one(c::set_saturation(i(1), i(2), f(3), b(4))),
        "setSaturationTween" => one(c::set_saturation_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setRotation" => one(c::set_rotation(i(1), i(2), f(3), b(4))),
        "setRotationTween" => one(c::set_rotation_tween(i(1), i(2), f(3), i(4), &s(5), b(6))),
        "setLevels" => one(c::set_levels(
            i(1),
            i(2),
            f(3),
            f(4),
            f(5),
            f(6),
            f(7),
            b(8),
        )),
        "setLevelsTween" => one(c::set_levels_tween(
            i(1),
            i(2),
            f(3),
            f(4),
            f(5),
            f(6),
            f(7),
            i(8),
            &s(9),
            b(10),
        )),
        "setFill" => c::set_fill(i(1), i(2), f(3), f(4), f(5), f(6), b(7), b(8)).to_vec(),
        "setFillTween" => {
            c::set_fill_tween(i(1), i(2), f(3), f(4), f(5), f(6), i(7), &s(8), b(9), b(10)).to_vec()
        }
        "setClipping" => one(c::set_clipping(i(1), i(2), f(3), f(4), f(5), f(6), b(7))),
        "setClippingTween" => one(c::set_clipping_tween(
            i(1),
            i(2),
            f(3),
            f(4),
            f(5),
            f(6),
            i(7),
            &s(8),
            b(9),
        )),
        "setCrop" => one(c::set_crop(i(1), i(2), f(3), f(4), f(5), f(6), b(7))),
        "setCropTween" => one(c::set_crop_tween(
            i(1),
            i(2),
            f(3),
            f(4),
            f(5),
            f(6),
            i(7),
            &s(8),
            b(9),
        )),
        "setPerspective" => c::set_perspective(i(1), i(2), corners(3), b(11), b(12)).to_vec(),
        "setPerspectiveTween" => {
            c::set_perspective_tween(i(1), i(2), corners(3), i(11), &s(12), b(13), b(14)).to_vec()
        }
        "setAnchor" => one(c::set_anchor(i(1), i(2), f(3), f(4), b(5))),
        "setAnchorTween" => one(c::set_anchor_tween(
            i(1),
            i(2),
            f(3),
            f(4),
            i(5),
            &s(6),
            b(7),
        )),
        "setMasterVolume" => one(c::set_master_volume(i(1), f(2))),
        "setLoop" => one(c::set_loop(i(1), i(2), b(3))),
        other => panic!("no Rust counterpart for {other}"),
    }
}

/// What the port writes for a case, as the oracle prints it.
fn port_lines(case: &Case) -> Vec<String> {
    port(case)
        .iter()
        .map(|w| format!("  {}", show(w)))
        .collect()
}

// ---------------------------------------------------------------------------
// The original

/// Runs the oracle over the cases and returns, per case, the lines it wrote.
fn original(oracle: &Path, cases: &[Case]) -> Vec<Vec<String>> {
    let mut file = tempfile::NamedTempFile::new().expect("temp file");
    let mut text = String::new();
    for case in cases {
        text.push_str(&line(case));
        text.push('\n');
    }
    std::io::Write::write_all(&mut file, text.as_bytes()).expect("write cases");

    let output = Command::new(oracle)
        .arg("commands")
        .arg(file.path())
        .env("QT_QPA_PLATFORM", "offscreen")
        .output()
        .expect("run the oracle");
    assert!(
        output.status.success(),
        "oracle failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("oracle prints UTF-8");

    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    for l in stdout.split('\n') {
        if l.is_empty() {
            continue;
        }
        if l.starts_with("  ") {
            blocks
                .last_mut()
                .expect("a case before its output")
                .1
                .push(l.to_string());
        } else {
            blocks.push((l.to_string(), Vec::new()));
        }
    }
    assert_eq!(blocks.len(), cases.len(), "one block per case");
    blocks
        .into_iter()
        .zip(cases)
        .map(|((echo, written), case)| {
            assert_eq!(echo, line(case), "the oracle read the case as written");
            written
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Running

fn oracle_path(var: &str) -> Option<PathBuf> {
    match std::env::var_os(var) {
        Some(p) => Some(PathBuf::from(p)),
        None if std::env::var("DIFF_REQUIRE_ORACLE").is_ok_and(|v| v == "1") => {
            panic!("{var} is not set and DIFF_REQUIRE_ORACLE=1")
        }
        None => {
            eprintln!(
                "skipped: set {var} (oracle/differential_amcp/build.sh builds it) to compare with the original"
            );
            None
        }
    }
}

fn case_count() -> usize {
    std::env::var("DIFF_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(500)
}

fn seed() -> u64 {
    std::env::var("DIFF_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0)
        })
}

fn runner(seed: u64) -> TestRunner {
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&seed.to_le_bytes());
    TestRunner::new_with_rng(
        Config::default(),
        TestRng::from_seed(RngAlgorithm::ChaCha, &bytes),
    )
}

#[test]
fn random_commands_are_the_text_the_original_sends() {
    let Some(oracle) = oracle_path("AMCP_ORACLE") else {
        return;
    };
    let seed = seed();
    let count = case_count();
    let mut runner = runner(seed);
    let strategy = case();

    let mut trees = Vec::with_capacity(count);
    for _ in 0..count {
        trees.push(strategy.new_tree(&mut runner).expect("a case"));
    }
    let cases: Vec<Case> = trees.iter().map(ValueTree::current).collect();
    let originals = original(&oracle, &cases);

    let failing: Vec<usize> = (0..count)
        .filter(|&n| port_lines(&cases[n]) != originals[n])
        .collect();
    if failing.is_empty() {
        eprintln!("{count} random commands match the original (DIFF_SEED={seed})");
        return;
    }

    // Shrink the first failure, one oracle run per step.
    let mut tree = trees.swap_remove(failing[0]);
    let differs =
        |case: &Case| port_lines(case) != original(&oracle, std::slice::from_ref(case))[0];
    // proptest's shrinking protocol: simplify while it still differs, step
    // back (complicate) when a simpler value passes.
    let mut smallest = tree.current();
    for _ in 0..400 {
        if differs(&tree.current()) {
            smallest = tree.current();
            if !tree.simplify() {
                break;
            }
        } else if !tree.complicate() {
            break;
        }
    }

    let mut report = format!(
        "{} of {count} random commands differ from the original (DIFF_SEED={seed} DIFF_CASES={count}).\n",
        failing.len()
    );
    let shrunk = original(&oracle, std::slice::from_ref(&smallest)).remove(0);
    let _ = writeln!(
        report,
        "\nsmallest:\n{}\n  original:\n{}\n  port:\n{}",
        line(&smallest),
        shrunk.join("\n"),
        port_lines(&smallest).join("\n")
    );
    for &n in failing.iter().take(20) {
        let _ = writeln!(
            report,
            "\n{}\n  original:\n{}\n  port:\n{}",
            line(&cases[n]),
            originals[n].join("\n"),
            port_lines(&cases[n]).join("\n")
        );
    }
    panic!("{report}");
}

/// The generators reach what they are meant to: every method, and the
/// float and string edge cases. Runs without the oracle.
#[test]
fn generators_cover_every_method_and_the_edge_cases() {
    let mut runner = runner(1);
    let strategy = case();
    let mut methods = std::collections::BTreeSet::new();
    let (mut nan, mut negzero, mut quote, mut backslash, mut newline, mut empty, mut wide) =
        (false, false, false, false, false, false, false);
    for _ in 0..20_000 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        methods.insert(case.method);
        for a in &case.args {
            match a {
                Arg::F(v) if v.is_nan() => nan = true,
                Arg::F(v) if *v == 0.0 && v.is_sign_negative() => negzero = true,
                Arg::S(s) => {
                    quote |= s.contains('"');
                    backslash |= s.contains('\\');
                    newline |= s.contains('\n');
                    empty |= s.is_empty();
                    wide |= s.chars().any(|c| c as u32 > 0xffff);
                    assert!(!s.contains('|'));
                }
                _ => {}
            }
        }
        // Every case survives the trip through the case file.
        assert!(!line(&case).contains('\n'));
    }
    assert_eq!(methods.len(), METHODS.len());
    assert!(nan && negzero && quote && backslash && newline && empty && wide);
}

/// `float_text` gives `QString::toFloat` (double parse, then
/// `convertDoubleToFloat`) exactly the generated value.
#[test]
fn floats_survive_the_case_file() {
    for v in [
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        1e-45,
        -0.0,
        0.1,
        123_456.5,
    ] {
        let back: f64 = float_text(v).parse().unwrap();
        assert!(back.abs() <= f64::from(f32::MAX));
        assert_eq!((back as f32).to_bits(), v.to_bits(), "{v}");
    }
}
