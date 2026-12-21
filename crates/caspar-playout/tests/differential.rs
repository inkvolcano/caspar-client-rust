//! Differential test: random rundown item properties through the port's
//! playout code and through the original's, compiled from the C++ client:
//!
//! - media (`oracle/playout/playout_oracle.cpp`): the embedded transforms
//!   every media item applies, template data (XML and JSON, stored data,
//!   uppercase keys, newline handling), solid colour premultiplying and the
//!   NDI input command;
//! - mixer and control items (`oracle/playout-control/control_oracle.cpp`):
//!   what each of the 18 mixer items sends for Play Now, a shadow server,
//!   Preview, Stop and both clears, the custom command item, the OSC output
//!   item's value conversion and the shell command item's
//!   `QProcess::splitCommand`.
//!
//! The fixed cases are in `golden.rs` and `control_golden.rs`; these are new
//! ones every run, with floats on Qt's `%g` edge cases, unicode, quotes,
//! backslashes, empty fields and channel/layer extremes.
//!
//! ```text
//! oracle/differential_amcp/build.sh /path/to/casparcg-client
//! PLAYOUT_ORACLE=oracle/differential_amcp/build/playout_oracle \
//! CONTROL_ORACLE=oracle/differential_amcp/build/control_oracle \
//!     cargo test -p caspar-playout --test differential
//! ```
//!
//! `DIFF_CASES` (default 500 for each of the two), `DIFF_SEED` and
//! `DIFF_REQUIRE_ORACLE=1` work as in caspar-amcp's `tests/differential.rs`.
//!
//! The case files limit what a field can hold: no `|` or newline anywhere,
//! none of `; , =` inside a transform, no `=`/`~` in template data keys, no
//! `~` in values, no space in a control item's fields (the oracle splits on
//! them; an empty field cannot be written). The rest of the line after the
//! fields (custom command, OSC message, shell command) takes anything but a
//! newline. Like caspar-amcp's test, text never holds `%` followed by a
//! digit or `L` (the deliberate `%N` difference, see `no_arg_markers`).

mod transform_differences;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use caspar_amcp::commands::Corners;
use caspar_playout::control::*;
use caspar_playout::media::Context;
use caspar_playout::media::{ndi_input, solid_color, template, transform};
use caspar_playout::{DeviceTarget, Effect, PlayoutType, Targets};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

const PREVIEW_CHANNEL: i32 = 5;

// ---------------------------------------------------------------------------
// Generators

fn int() -> impl Strategy<Value = i32> {
    prop_oneof![
        6 => 0..=30i32,
        1 => Just(-1),
        1 => Just(i32::MIN),
        1 => Just(i32::MAX),
        2 => any::<i32>(),
    ]
}

/// Floats on Qt's `%g` edges (see caspar-amcp's differential test).
fn float() -> impl Strategy<Value = f32> {
    let edges = vec![
        0.0f32,
        -0.0,
        1.0,
        -1.0,
        0.5,
        0.1,
        1.0 / 3.0,
        0.000_1,
        0.000_099_999_99,
        1e-5,
        9.999_99e-5,
        99_999.95,
        999_999.5,
        1_000_000.0,
        123_456.5,
        1.000_000_5,
        0.123_456_5,
        1e10,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        1e-45,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    prop_oneof![
        3 => prop::sample::select(edges),
        3 => -2.0f32..2.0,
        1 => -1000.0f32..1000.0,
        2 => (100_000i32..1_000_000, -8i32..8).prop_map(|(m, e)| {
            ((f64::from(m) + 0.5) * 10f64.powi(e - 5)) as f32
        }),
        2 => any::<f32>(),
    ]
}

fn bit() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec!["0", "1"])
}

fn piece() -> impl Strategy<Value = String> {
    let fixed: Vec<&str> = vec![
        " ",
        "  ",
        "\"",
        "\"\"",
        "\\",
        "\r",
        "\n",
        "\r\n",
        "\t",
        "'",
        "%",
        "%1",
        "%L1",
        "#",
        "&",
        "<",
        ">",
        "{",
        "}",
        ":",
        "=",
        "~",
        ";",
        ",",
        "/",
        "\u{0}",
        "\u{7f}",
        "é",
        "straße",
        "中文",
        "🎬",
        "👩‍👩‍👧",
        "e\u{301}",
        "\u{200b}",
        "\u{2028}",
        "\u{feff}",
        "\u{fffd}",
        "שלום",
        "İ",
        "ß",
        "MIX",
        "CUT",
        "Linear",
        "EaseInOutSine",
        "EaseOutBounce",
        "LEFT",
        "RIGHT",
        "Screen",
        "Normal",
        "Green",
        "None",
        "PLAY 1-10 AMB",
        "true",
        "TRUE",
        "1e400",
        "-inf",
        "nan",
        "+7",
        "0x10",
        "2147483648",
        "3.5",
        " 42 ",
        "1,5",
        "C:\\Program Files\\x.exe",
    ];
    prop_oneof![
        4 => prop::sample::select(fixed).prop_map(String::from),
        3 => "[a-zA-Z0-9_.-]{1,8}",
        1 => any::<char>().prop_map(String::from),
    ]
}

/// Text with every character in `forbidden` replaced by `_`.
fn text(forbidden: &'static [char]) -> impl Strategy<Value = String> {
    prop_oneof![
        1 => Just(String::new()),
        6 => prop::collection::vec(piece(), 1..6).prop_map(|p| p.concat()),
    ]
    .prop_map(move |s| {
        let s: String = s
            .chars()
            .map(|c| if forbidden.contains(&c) { '_' } else { c })
            .collect();
        no_arg_markers(&s)
    })
}

/// `%` followed by a digit or `L` becomes `%_`: the original runs the item's
/// text through chained `QString::arg` calls, so such a `%N` is replaced by a
/// later argument; the port deliberately sends it as written (PORTING.md,
/// *Deliberate differences*; caspar-amcp `golden/commands.divergent`).
fn no_arg_markers(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        out.push(ch);
        if ch == '%' && chars.peek().is_some_and(|n| *n == 'L' || n.is_numeric()) {
            out.push('_');
        }
    }
    out
}

/// A non-empty field without spaces, for the control oracle.
fn token() -> impl Strategy<Value = String> {
    text(&[' ', '\n', '|']).prop_map(|s| if s.is_empty() { "_".into() } else { s })
}

fn float_text(v: f32) -> String {
    if v.is_nan() {
        "nan".into()
    } else if v.is_infinite() {
        if v > 0.0 { "inf" } else { "-inf" }.into()
    } else {
        format!("{:e}", f64::from(v))
    }
}

fn floats(n: usize) -> impl Strategy<Value = String> {
    prop::collection::vec(float().prop_map(float_text), n).prop_map(|v| v.join(","))
}

/// `QString::toFloat`: the text as a double, then `convertDoubleToFloat`
/// (beyond the float range is infinity).
fn qt_float(text: &str) -> f32 {
    let d: f64 = text.parse().expect("a generated float");
    if d.is_finite() && d.abs() > f64::from(f32::MAX) {
        if d < 0.0 {
            f32::NEG_INFINITY
        } else {
            f32::INFINITY
        }
    } else {
        d as f32
    }
}

/// The media oracle's escapes, `\r \n \t \\`.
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

const TRANSFORM_FORBIDDEN: &[char] = &['|', '\n', ';', ',', '='];

fn transform_part() -> BoxedStrategy<String> {
    let scalar = prop::sample::select(vec![
        "opacity",
        "rotation",
        "brightness",
        "contrast",
        "saturation",
        "volume",
    ]);
    let property = prop_oneof![
        3 => prop::sample::select(vec![
            "opacity", "rotation", "brightness", "contrast", "saturation", "volume",
        ])
        .prop_map(String::from),
        1 => text(TRANSFORM_FORBIDDEN),
    ];
    prop_oneof![
        (floats(4), bit()).prop_map(|(f, b)| format!("fill={f},{b}")),
        floats(4).prop_map(|f| format!("clip={f}")),
        floats(4).prop_map(|f| format!("crop={f}")),
        floats(2).prop_map(|f| format!("anchor={f}")),
        (floats(8), bit()).prop_map(|(f, b)| format!("perspective={f},{b}")),
        (scalar, floats(1)).prop_map(|(n, f)| format!("{n}={f}")),
        floats(5).prop_map(|f| format!("levels={f}")),
        prop_oneof![-3i32..40, int()].prop_map(|b| format!("blend={b}")),
        bit().prop_map(|b| format!("keyer={b}")),
        (property, floats(2), int(), text(TRANSFORM_FORBIDDEN))
            .prop_map(|(p, f, d, t)| format!("entrance={p},{f},{d},{t}")),
    ]
    .boxed()
}

fn color_text() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => (prop::sample::select(vec!["#", "", "##", " #", "#0x", "#-"]), "[0-9a-fA-F]{0,10}")
            .prop_map(|(p, h)| format!("{p}{h}")),
        1 => "#[0-9a-zA-Z]{0,9}",
        1 => text(&['|', '\n']),
    ]
}

/// One line for the media oracle.
fn media_line() -> BoxedStrategy<String> {
    let template_key = text(&['|', '\n', '=', '~']);
    let template_value = text(&['|', '\n', '~']);
    let pair = prop_oneof![
        6 => (template_key, template_value).prop_map(|(k, v)| format!("{}={}", escape(&k), escape(&v))),
        1 => text(&['|', '\n', '=', '~']).prop_map(|k| escape(&k)),
    ];
    let raw = || text(&['|', '\n']);
    prop_oneof![
        3 => (int(), int(), prop::collection::vec(transform_part(), 0..6))
            .prop_map(|(c, l, p)| format!("transform|{c}|{l}|{}", p.join(";"))),
        2 => (bit(), bit(), bit(), prop_oneof![4 => 0i32..4, 1 => int()], prop::collection::vec(pair, 0..5))
            .prop_map(|(s, j, u, n, p)| format!("templateData|{s}|{j}|{u}|{n}|{}", p.join("~"))),
        1 => color_text().prop_map(|c| format!("color|{}", escape(&c))),
        2 => (
            prop_oneof![3 => prop::sample::select(vec!["PLAY", "LOADBG", "LOAD"]).prop_map(String::from), 1 => raw()],
            int(),
            int(),
            text(&['|', '\n']),
            raw(),
            int(),
            raw(),
            raw(),
            bit(),
        )
            .prop_map(|(v, c, l, s, t, d, w, dir, low)| {
                format!("ndi|{v}|{c}|{l}|{}|{t}|{d}|{w}|{dir}|{low}", escape(&s))
            }),
    ]
    .boxed()
}

/// One line for the control oracle.
fn control_line() -> BoxedStrategy<String> {
    let f = || float().prop_map(float_text);
    let i = int;
    let b = bit;
    let head = (
        prop::sample::select(vec![
            "Brightness",
            "Contrast",
            "Saturation",
            "Opacity",
            "Rotation",
            "Volume",
            "Anchor",
            "BlendMode",
            "Chroma",
            "Clip",
            "Crop",
            "Commit",
            "Fill",
            "Grid",
            "Keyer",
            "Levels",
            "Perspective",
            "Reset",
            "Custom",
            "Osc",
        ]),
        int(),
        int(),
        int(),
    );
    let floats_sp =
        |n: usize| prop::collection::vec(float().prop_map(float_text), n).prop_map(|v| v.join(" "));
    let osc_type = prop_oneof![
        5 => prop::sample::select(vec!["Boolean", "Double", "Float", "Integer", "String"]).prop_map(String::from),
        1 => token(),
    ];
    let osc_message = prop_oneof![
        2 => f(),
        1 => i().prop_map(|v| v.to_string()),
        1 => (any::<f64>()).prop_map(|v| v.to_string()),
        2 => text(&['\n']),
    ];
    let control = head.prop_flat_map(move |(item, c, l, d)| {
        let prefix = format!("{item} {c} {l} {d}");
        let fields: BoxedStrategy<String> = match item {
            "Brightness" | "Contrast" | "Saturation" | "Opacity" | "Rotation" | "Volume" => {
                (f(), i(), token(), b())
                    .prop_map(|(v, t, w, x)| format!("{v} {t} {w} {x}"))
                    .boxed()
            }
            "Anchor" => (floats_sp(2), i(), token(), b())
                .prop_map(|(v, t, w, x)| format!("{v} {t} {w} {x}"))
                .boxed(),
            "BlendMode" => token().boxed(),
            "Chroma" => (token(), floats_sp(3))
                .prop_map(|(k, v)| format!("{k} {v}"))
                .boxed(),
            "Clip" | "Crop" => (floats_sp(4), i(), token(), b())
                .prop_map(|(v, t, w, x)| format!("{v} {t} {w} {x}"))
                .boxed(),
            "Commit" | "Reset" => Just(String::new()).boxed(),
            "Fill" => (floats_sp(4), i(), token(), b(), b())
                .prop_map(|(v, t, w, x, m)| format!("{v} {t} {w} {x} {m}"))
                .boxed(),
            // The grid's Stop clears grid x grid layers: kept small.
            "Grid" => (-3i32..12, i(), token(), b())
                .prop_map(|(g, t, w, x)| format!("{g} {t} {w} {x}"))
                .boxed(),
            "Keyer" => b().prop_map(String::from).boxed(),
            "Levels" => (floats_sp(5), i(), token(), b())
                .prop_map(|(v, t, w, x)| format!("{v} {t} {w} {x}"))
                .boxed(),
            "Perspective" => (floats_sp(8), i(), token(), b(), b())
                .prop_map(|(v, t, w, x, m)| format!("{v} {t} {w} {x} {m}"))
                .boxed(),
            "Custom" => text(&['\n']).boxed(),
            "Osc" => (osc_type.clone(), osc_message.clone())
                .prop_map(|(t, m)| format!("{t} {m}"))
                .boxed(),
            other => unreachable!("{other}"),
        };
        fields.prop_map(move |rest| {
            if rest.is_empty() && !matches!(item, "Custom") {
                prefix.clone()
            } else {
                format!("{prefix} {rest}")
            }
        })
    });
    prop_oneof![
        6 => control,
        1 => text(&['\n']).prop_map(|t| format!("Split {t}")),
    ]
    .boxed()
}

// ---------------------------------------------------------------------------
// Running both sides

/// The oracle's output, one block per case line: the lines written under it.
fn original(oracle: &Path, lines: &[String]) -> Vec<Vec<String>> {
    let mut file = tempfile::NamedTempFile::new().expect("temp file");
    let mut text = String::new();
    for l in lines {
        text.push_str(l);
        text.push('\n');
    }
    std::io::Write::write_all(&mut file, text.as_bytes()).expect("write cases");
    let output = Command::new(oracle)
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
    let mut blocks: Vec<Vec<String>> = Vec::new();
    let mut rest = stdout.as_str();
    for l in lines {
        // Each block starts with the case line as read, then indented output.
        let echo = format!("{l}\n");
        assert!(
            rest.starts_with(&echo),
            "the oracle echoed {l:?}, got {:?}",
            &rest[..rest.len().min(200)]
        );
        rest = &rest[echo.len()..];
        let mut written = Vec::new();
        while rest.starts_with("  ") {
            let end = rest.find('\n').expect("a whole line");
            written.push(rest[..end].to_string());
            rest = &rest[end + 1..];
        }
        blocks.push(written);
    }
    assert!(rest.is_empty(), "oracle printed more: {rest:?}");
    blocks
}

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

/// Generate, run both sides, shrink the first difference and report.
fn differential(
    what: &str,
    var: &str,
    strategy: BoxedStrategy<String>,
    port: fn(&str) -> Vec<String>,
    // The deliberate differences, applied to what the original sends.
    changed: fn(&str, Vec<String>) -> Vec<String>,
) {
    let Some(oracle) = oracle_path(var) else {
        return;
    };
    let seed = seed();
    let count = case_count();
    let mut runner = runner(seed);
    let mut trees = Vec::with_capacity(count);
    for _ in 0..count {
        trees.push(strategy.new_tree(&mut runner).expect("a case"));
    }
    let lines: Vec<String> = trees.iter().map(ValueTree::current).collect();
    let originals: Vec<Vec<String>> = original(&oracle, &lines)
        .into_iter()
        .zip(&lines)
        .map(|(o, l)| changed(l, o))
        .collect();
    let failing: Vec<usize> = (0..count)
        .filter(|&n| port(&lines[n]) != originals[n])
        .collect();
    if failing.is_empty() {
        eprintln!("{count} random {what} match the original (DIFF_SEED={seed})");
        return;
    }

    let mut tree = trees.swap_remove(failing[0]);
    let want = |l: &String| changed(l, original(&oracle, std::slice::from_ref(l)).remove(0));
    let differs = |l: &String| port(l) != want(l);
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
        "{} of {count} random {what} differ from the original (DIFF_SEED={seed} DIFF_CASES={count}).\n",
        failing.len()
    );
    let mut add = |l: &String, original: &[String]| {
        let _ = writeln!(
            report,
            "\n{l}\n original:\n{}\n port:\n{}",
            original.join("\n"),
            port(l).join("\n")
        );
    };
    let shrunk = want(&smallest);
    add(&smallest, &shrunk);
    for &n in failing.iter().take(20) {
        add(&lines[n], &originals[n]);
    }
    panic!("{report}");
}

#[test]
fn random_media_properties_send_what_the_original_sends() {
    differential(
        "media cases",
        "PLAYOUT_ORACLE",
        media_line(),
        media_port,
        media_changed,
    );
}

#[test]
fn random_control_items_send_what_the_original_sends() {
    differential(
        "control items",
        "CONTROL_ORACLE",
        control_line(),
        control_port,
        |_, lines| lines,
    );
}

/// Every generated line runs through the port without a panic (no oracle
/// needed), and the generators reach every kind of case.
#[test]
fn generated_cases_run_through_the_port() {
    let mut runner = runner(3);
    let (media, control) = (media_line(), control_line());
    let mut kinds = std::collections::BTreeSet::new();
    for _ in 0..3_000 {
        let m = media.new_tree(&mut runner).unwrap().current();
        assert!(!m.contains('\n'));
        media_port(&m);
        kinds.insert(m.split('|').next().unwrap().to_string());
        let c = control.new_tree(&mut runner).unwrap().current();
        assert!(!c.contains('\n'));
        control_port(&c);
        kinds.insert(c.split(' ').next().unwrap().to_string());
    }
    assert_eq!(kinds.len(), 4 + 21, "{kinds:?}");
}

// ---------------------------------------------------------------------------
// The port, reading the case lines as the golden tests do (copied from
// control_golden.rs and golden.rs, with floats read as `QString::toFloat`).

/// The oracles' `show`.
fn show(text: &str) -> String {
    let mut shown = String::from("[");
    for c in text.chars() {
        match c {
            '\\' => shown.push_str("\\\\"),
            '\r' => shown.push_str("\\r"),
            '\n' => shown.push_str("\\n"),
            '\t' => shown.push_str("\\t"),
            c => shown.push(c),
        }
    }
    shown.push(']');
    shown
}

fn line(name: &str, effects: &[Effect]) -> String {
    let sent: Vec<String> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::Send(s) => Some(show(&s.command)),
            _ => None,
        })
        .collect();
    if sent.is_empty() {
        format!("  {name}")
    } else {
        format!("  {name} {}", sent.join(" "))
    }
}

/// What every mixer item answers: the original's executePlay to its own
/// server and to a shadow, a preview, a stop and both clears.
trait Item {
    fn run(&self, kind: PlayoutType, ctx: &Context) -> Vec<Effect>;
}

macro_rules! item {
    ($($ty:ty),*) => {$(
        impl Item for $ty {
            fn run(&self, kind: PlayoutType, ctx: &Context) -> Vec<Effect> {
                self.execute(kind, ctx)
            }
        }
    )*};
}
item!(
    anchor::AnchorItem,
    blend_mode::BlendModeItem,
    brightness::BrightnessItem,
    chroma::ChromaItem,
    clip::ClipItem,
    commit::CommitItem,
    contrast::ContrastItem,
    crop::CropItem,
    fill::FillItem,
    grid::GridItem,
    keyer::KeyerItem,
    levels::LevelsItem,
    opacity::OpacityItem,
    perspective::PerspectiveItem,
    reset::ResetItem,
    rotation::RotationItem,
    saturation::SaturationItem,
    volume::VolumeItem
);

fn mixer_lines(item: &dyn Item) -> Vec<String> {
    let own = Targets {
        primary: Some(DeviceTarget::new("main", true, PREVIEW_CHANNEL)),
        shadows: Vec::new(),
    };
    let shadow = Targets {
        primary: None,
        shadows: vec![DeviceTarget::new("backup", true, PREVIEW_CHANNEL)],
    };
    let ctx = |targets| Context::new(targets, Some(&[25.0]));
    vec![
        line("PlayNow", &item.run(PlayoutType::PlayNow, &ctx(&own))),
        line("Shadow", &item.run(PlayoutType::PlayNow, &ctx(&shadow))),
        line("Preview", &item.run(PlayoutType::Preview, &ctx(&own))),
        line("Stop", &item.run(PlayoutType::Stop, &ctx(&own))),
        line(
            "ClearVideoLayer",
            &item.run(PlayoutType::ClearVideoLayer, &ctx(&own)),
        ),
        line(
            "ClearChannel",
            &item.run(PlayoutType::ClearChannel, &ctx(&own)),
        ),
    ]
}

struct Fields<'a>(Vec<&'a str>);

impl Fields<'_> {
    fn f(&self, i: usize) -> f32 {
        qt_float(self.0[4 + i])
    }
    fn i(&self, i: usize) -> i32 {
        self.0[4 + i].parse().unwrap()
    }
    fn s(&self, i: usize) -> String {
        self.0[4 + i].to_string()
    }
    fn b(&self, i: usize) -> bool {
        self.0[4 + i] == "1"
    }
}

fn control_port(text: &str) -> Vec<String> {
    if let Some(command) = text.strip_prefix("Split ") {
        let parts: Vec<String> = shell_command::split_command(command)
            .iter()
            .map(|p| show(p))
            .collect();
        return vec![if parts.is_empty() {
            "  split".to_string()
        } else {
            format!("  split {}", parts.join(" "))
        }];
    }

    let f = Fields(text.split(' ').filter(|s| !s.is_empty()).collect());
    let base = ItemBase {
        channel: f.0[1].parse().unwrap(),
        videolayer: f.0[2].parse().unwrap(),
        delay: 0,
        duration: f.0[3].parse().unwrap(),
        disabled: false,
    };
    // The rest of the line after the first `n` space-separated fields, as
    // QString::section(' ', n) gives it.
    let rest = |n: usize| text.splitn(n + 1, ' ').nth(n).unwrap_or("").to_string();

    let item: Box<dyn Item> = match f.0[0] {
        name @ ("Brightness" | "Contrast" | "Saturation" | "Opacity" | "Rotation" | "Volume") => {
            let (value, td, tween, defer) = (f.f(0), f.i(1), f.s(2), f.b(3));
            match name {
                "Brightness" => Box::new(brightness::BrightnessItem {
                    base,
                    brightness: value,
                    transition_duration: td,
                    tween,
                    defer,
                }),
                "Contrast" => Box::new(contrast::ContrastItem {
                    base,
                    contrast: value,
                    transition_duration: td,
                    tween,
                    defer,
                }),
                "Saturation" => Box::new(saturation::SaturationItem {
                    base,
                    saturation: value,
                    transition_duration: td,
                    tween,
                    defer,
                }),
                "Opacity" => Box::new(opacity::OpacityItem {
                    base,
                    opacity: value,
                    transition_duration: td,
                    tween,
                    trigger_on_next: false,
                    defer,
                }),
                "Rotation" => Box::new(rotation::RotationItem {
                    base,
                    rotation: value,
                    transition_duration: td,
                    tween,
                    trigger_on_next: false,
                    defer,
                }),
                _ => Box::new(volume::VolumeItem {
                    base,
                    volume: value,
                    transition_duration: td,
                    tween,
                    defer,
                }),
            }
        }
        "Anchor" => Box::new(anchor::AnchorItem {
            base,
            position_x: f.f(0),
            position_y: f.f(1),
            transition_duration: f.i(2),
            tween: f.s(3),
            trigger_on_next: false,
            defer: f.b(4),
        }),
        "BlendMode" => Box::new(blend_mode::BlendModeItem {
            base,
            blend_mode: f.s(0),
        }),
        "Chroma" => Box::new(chroma::ChromaItem {
            base,
            key: f.s(0),
            threshold: f.f(1),
            spread: f.f(2),
            spill: f.f(3),
        }),
        "Clip" => Box::new(clip::ClipItem {
            base,
            left: f.f(0),
            top: f.f(1),
            width: f.f(2),
            height: f.f(3),
            transition_duration: f.i(4),
            tween: f.s(5),
            defer: f.b(6),
        }),
        "Crop" => Box::new(crop::CropItem {
            base,
            left: f.f(0),
            top: f.f(1),
            right: f.f(2),
            bottom: f.f(3),
            transition_duration: f.i(4),
            tween: f.s(5),
            defer: f.b(6),
        }),
        "Commit" => Box::new(commit::CommitItem { base }),
        "Fill" => Box::new(fill::FillItem {
            base,
            position_x: f.f(0),
            position_y: f.f(1),
            scale_x: f.f(2),
            scale_y: f.f(3),
            transition_duration: f.i(4),
            tween: f.s(5),
            trigger_on_next: false,
            defer: f.b(6),
            use_mipmap: f.b(7),
        }),
        "Grid" => Box::new(grid::GridItem {
            base,
            grid: f.i(0),
            transition_duration: f.i(1),
            tween: f.s(2),
            defer: f.b(3),
        }),
        "Keyer" => Box::new(keyer::KeyerItem {
            base,
            defer: f.b(0),
        }),
        "Levels" => Box::new(levels::LevelsItem {
            base,
            min_in: f.f(0),
            max_in: f.f(1),
            gamma: f.f(2),
            min_out: f.f(3),
            max_out: f.f(4),
            transition_duration: f.i(5),
            tween: f.s(6),
            defer: f.b(7),
        }),
        "Perspective" => Box::new(perspective::PerspectiveItem {
            base,
            upper_left_x: f.f(0),
            upper_left_y: f.f(1),
            upper_right_x: f.f(2),
            upper_right_y: f.f(3),
            lower_right_x: f.f(4),
            lower_right_y: f.f(5),
            lower_left_x: f.f(6),
            lower_left_y: f.f(7),
            transition_duration: f.i(8),
            tween: f.s(9),
            trigger_on_next: false,
            defer: f.b(10),
            use_mipmap: f.b(11),
        }),
        "Reset" => Box::new(reset::ResetItem { base }),
        "Custom" => {
            let item = custom_command::CustomCommandItem {
                base,
                play_command: rest(4),
                ..Default::default()
            };
            let targets = Targets {
                primary: Some(DeviceTarget::new("main", true, PREVIEW_CHANNEL)),
                shadows: Vec::new(),
            };
            let ctx = Context::new(&targets, Some(&[25.0]));
            return vec![line("PlayNow", &item.execute(PlayoutType::PlayNow, &ctx))];
        }
        "Osc" => {
            use osc_output::OscValue;
            let shown = match osc_output::value(&f.s(0), &rest(5)) {
                Some(OscValue::Bool(b)) => format!("bool {}", i32::from(b)),
                Some(OscValue::Double(d)) => format!("double {}", qtcompat::fmt_g_precision(d, 17)),
                Some(OscValue::Float(v)) => {
                    format!("float {}", qtcompat::fmt_g_precision(f64::from(v), 9))
                }
                Some(OscValue::Int(i)) => format!("int {i}"),
                Some(OscValue::String(s)) => format!("string {}", show(&s)),
                None => "none".into(),
            };
            return vec![format!("  value {shown}")];
        }
        other => panic!("unknown item {other}"),
    };
    mixer_lines(item.as_ref())
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            let replacement = match chars.peek() {
                Some('r') => Some('\r'),
                Some('n') => Some('\n'),
                Some('t') => Some('\t'),
                Some('\\') => Some('\\'),
                _ => None,
            };
            if let Some(r) = replacement {
                chars.next();
                out.push(r);
                continue;
            }
        }
        out.push(ch);
    }
    out
}

/// `QString::toFloat` on the case's numbers.
fn f(text: &str) -> f32 {
    qt_float(text)
}

fn parse_transform(spec: &str) -> transform::TransformData {
    let mut t = transform::TransformData::default();
    for part in spec.split(';').filter(|p| !p.is_empty()) {
        let (name, values) = part.split_once('=').unwrap();
        let v: Vec<&str> = values.split(',').collect();
        let b = |n: usize| v[n] == "1";
        match name {
            "fill" => {
                t.fill = Some(transform::Fill {
                    x: f(v[0]),
                    y: f(v[1]),
                    scale_x: f(v[2]),
                    scale_y: f(v[3]),
                    mipmap: b(4),
                })
            }
            "clip" => {
                t.clip = Some(transform::Clip {
                    x: f(v[0]),
                    y: f(v[1]),
                    width: f(v[2]),
                    height: f(v[3]),
                })
            }
            "crop" => {
                t.crop = Some(transform::Crop {
                    left: f(v[0]),
                    top: f(v[1]),
                    right: f(v[2]),
                    bottom: f(v[3]),
                })
            }
            "anchor" => {
                t.anchor = Some(transform::Anchor {
                    x: f(v[0]),
                    y: f(v[1]),
                })
            }
            "perspective" => {
                t.perspective = Some(transform::Perspective {
                    corners: Corners {
                        upper_left: (f(v[0]), f(v[1])),
                        upper_right: (f(v[2]), f(v[3])),
                        lower_right: (f(v[4]), f(v[5])),
                        lower_left: (f(v[6]), f(v[7])),
                    },
                    mipmap: b(8),
                })
            }
            "opacity" => t.opacity = Some(f(v[0])),
            "rotation" => t.rotation = Some(f(v[0])),
            "brightness" => t.brightness = Some(f(v[0])),
            "contrast" => t.contrast = Some(f(v[0])),
            "saturation" => t.saturation = Some(f(v[0])),
            "volume" => t.volume = Some(f(v[0])),
            "levels" => {
                t.levels = Some(transform::Levels {
                    min_in: f(v[0]),
                    max_in: f(v[1]),
                    gamma: f(v[2]),
                    min_out: f(v[3]),
                    max_out: f(v[4]),
                })
            }
            "blend" => t.blend_mode = Some(v[0].parse().unwrap()),
            "keyer" => t.keyer = Some(b(0)),
            "entrance" => {
                t.entrance = Some(transform::Entrance {
                    property: v[0].into(),
                    from: f(v[1]),
                    to: f(v[2]),
                    duration: v[3].parse().unwrap(),
                    tween: v[4].into(),
                })
            }
            other => panic!("unknown transform property {other}"),
        }
    }
    t
}

fn media_port(line: &str) -> Vec<String> {
    media_results(line)
        .iter()
        .map(|r| format!("  {}", show(r)))
        .collect()
}

/// The original's lines for a media case as the port means to send them.
fn media_changed(line: &str, original: Vec<String>) -> Vec<String> {
    let a: Vec<&str> = line.split('|').collect();
    if a[0] != "transform" {
        return original;
    }
    transform_differences::port_lines(
        &parse_transform(a[3]),
        a[1].parse().unwrap(),
        a[2].parse().unwrap(),
        ("  [", "]"),
        original,
    )
}

fn media_results(line: &str) -> Vec<String> {
    let a: Vec<&str> = line.split('|').collect();
    match a[0] {
        "transform" => {
            let channel = a[1].parse().unwrap();
            let videolayer = a[2].parse().unwrap();
            parse_transform(a[3]).wrap_play(channel, videolayer, Vec::new())
        }
        "templateData" => {
            let models = a[5]
                .split('~')
                .filter(|p| !p.is_empty())
                .map(|pair| {
                    let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                    (unescape(k), unescape(v))
                })
                .collect();
            let data = template::TemplateData {
                models,
                use_stored_data: a[1] == "1",
                send_as_json: a[2] == "1",
                use_uppercase_data: a[3] == "1",
                newline_behavior: template::NewlineBehavior::from_index(a[4].parse().unwrap()),
            };
            vec![data.text()]
        }
        "color" => vec![solid_color::premultiplied_color(&unescape(a[1]))],
        "ndi" => vec![ndi_input::command(
            a[1],
            a[2].parse().unwrap(),
            a[3].parse().unwrap(),
            &unescape(a[4]),
            a[5],
            a[6].parse().unwrap_or(0),
            a[7],
            a[8],
            a[9] == "1",
        )],
        other => panic!("unknown case kind {other}"),
    }
}
