//! The mixer and control items against the original.
//!
//! `golden/control.cases` lists items; `oracle/control_oracle.cpp` makes the
//! CasparDevice calls each widget makes for each action, compiled from the
//! C++ client, and wrote `golden/control.golden`. This test runs the same
//! items through the port and prints them the same way.

use caspar_playout::control::*;
use caspar_playout::media::Context;
use caspar_playout::{DeviceTarget, Effect, PlayoutType, Targets};

const PREVIEW_CHANNEL: i32 = 5;

/// Every character that could hide in a golden file made visible, as the
/// oracle's `show`.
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
    let ctx = |targets| Context {
        targets,
        channel_fps: Some(&[25.0]),
        delay_type: "Frames",
        mark_used_items: false,
    };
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
        // QString::toFloat on these plain decimals agrees with Rust's parse.
        self.0[4 + i].parse().unwrap()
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

fn case(text: &str) -> Vec<String> {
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
            let ctx = Context {
                targets: &targets,
                channel_fps: Some(&[25.0]),
                delay_type: "Frames",
                mark_used_items: false,
            };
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

#[test]
fn control_items_match_the_original() {
    let cases = include_str!("golden/control.cases");
    let golden = include_str!("golden/control.golden");

    let mut produced = Vec::new();
    for text in cases.lines() {
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        produced.push(text.to_string());
        produced.extend(case(text));
    }
    let expected: Vec<&str> = golden.lines().collect();
    for (i, (got, want)) in produced.iter().zip(&expected).enumerate() {
        assert_eq!(got, want, "golden line {}", i + 1);
    }
    assert_eq!(produced.len(), expected.len(), "number of golden lines");
}
