//! The port against the original, compiled: `oracle/playout/playout_oracle.cpp`
//! ran the C++ client's own `TransformData`, `TemplateCommand`,
//! `SolidColorCommand` and `NdiInputRules` over `golden/media.cases` and wrote
//! what they produced to `golden/media.golden`. These tests run the Rust port
//! over the same cases and require the same output, character for character.
//!
//! Embedded transforms differ on purpose in two places; `transform_differences`
//! applies those to the golden lines first.
//!
//! Regenerate with `oracle/playout/build.sh /path/to/casparcg-client`.

use caspar_amcp::commands::Corners;
use caspar_playout::media::{ndi_input, solid_color, template, transform};

mod transform_differences;

const CASES: &str = include_str!("golden/media.cases");
const GOLDEN: &str = include_str!("golden/media.golden");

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

/// The oracle's `unescape`.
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
    text.parse().unwrap()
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

fn run(line: &str) -> Vec<String> {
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

/// The golden file with the deliberate differences applied, case by case.
fn wanted() -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = GOLDEN.lines().peekable();
    while let Some(case) = lines.next() {
        out.push(case.to_string());
        let mut sent = Vec::new();
        while let Some(line) = lines.next_if(|l| l.starts_with("  ")) {
            sent.push(line.to_string());
        }
        let a: Vec<&str> = case.split('|').collect();
        if a[0] == "transform" {
            sent = transform_differences::port_lines(
                &parse_transform(a[3]),
                a[1].parse().unwrap(),
                a[2].parse().unwrap(),
                ("  [", "]"),
                sent,
            );
        }
        out.extend(sent);
    }
    out
}

// difference: playout/rotation-stays-in-place
// difference: playout/entrance-starts-from-its-from-value
#[test]
fn media_matches_the_original() {
    let mut got = String::new();
    for line in CASES.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        got.push_str(line);
        got.push('\n');
        for result in run(line) {
            got.push_str("  ");
            got.push_str(&show(&result));
            got.push('\n');
        }
    }
    let wanted = wanted();
    for (n, (g, want)) in got.lines().zip(&wanted).enumerate() {
        assert_eq!(g, want, "golden line {}", n + 1);
    }
    assert_eq!(got.lines().count(), wanted.len());
}
