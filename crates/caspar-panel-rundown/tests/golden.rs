//! Every line of `golden/view.golden`, written by the original's own code
//! (`oracle/panel_rundown`), computed again by the port.

use caspar_panel_rundown::animation::{active_color, flash_color};
use caspar_panel_rundown::format;
use caspar_panel_rundown::palette::channel_color::ChannelColorSettings;

fn settings(args: &[&str]) -> ChannelColorSettings {
    ChannelColorSettings {
        angle: args[0].parse().unwrap(),
        offset: args[1].parse().unwrap(),
        saturation: args[2].parse().unwrap(),
        lightness: args[3].parse().unwrap(),
    }
}

fn rgba(c: caspar_panel_rundown::qt::Rgba) -> String {
    format!("{},{},{},{}", c.r, c.g, c.b, c.a)
}

fn compute(function: &str, args: &str) -> String {
    let a: Vec<&str> = args.split(' ').collect();
    match function {
        "channelColor" => settings(&a).channel_color(a[4].parse().unwrap()).name(),
        "activeColor" => rgba(active_color(a[4].parse().unwrap(), "", &settings(&a))),
        "activeColorCustom" => rgba(active_color(
            a[1].parse().unwrap(),
            a[0],
            &ChannelColorSettings::default(),
        )),
        "badgeText" => format::badge_text(a[0].parse().unwrap(), a[1].parse().unwrap()),
        "formatTimecode" => format::format_timecode(a[0].parse().unwrap()),
        "humanReadableDuration" => format::human_readable_duration(a[0].parse().unwrap()),
        "formatDelay" => {
            format::format_delay(a[2].parse().unwrap(), a[0], a[1], a[3].parse().unwrap())
        }
        "formatDuration" => {
            format::format_duration(a[2].parse().unwrap(), a[0], a[1], a[3].parse().unwrap())
        }
        "timecodeToSeconds" => format::timecode_to_seconds(args).to_string(),
        "groupDuration" => format::group_duration_text(a[0].parse().unwrap(), a[1] == "1"),
        "flash" => {
            let colors = ChannelColorSettings::default();
            let c = flash_color(
                a[1].parse().unwrap(),
                colors.active_channel_color(a[0].parse().unwrap()),
            );
            format!("background-color: rgb({},{},{});", c.r, c.g, c.b)
        }
        other => panic!("no port for {other}"),
    }
}

#[test]
fn matches_the_original() {
    let golden = include_str!("golden/view.golden");
    let mut failures = Vec::new();
    let mut count = 0;
    for line in golden.lines() {
        let mut parts = line.splitn(3, '\t');
        let (function, args, expected) = (
            parts.next().unwrap(),
            parts.next().unwrap(),
            parts.next().unwrap(),
        );
        let expected = &expected[1..expected.len() - 1];
        let got = compute(function, args);
        let same = if function == "timecodeToSeconds" {
            got.parse::<f64>().unwrap() == expected.parse::<f64>().unwrap()
        } else {
            got == expected
        };
        if !same {
            failures.push(format!(
                "{function} {args}: original [{expected}], port [{got}]"
            ));
        }
        count += 1;
    }
    assert!(count > 700, "the golden file is all there");
    assert!(
        failures.is_empty(),
        "{} of {count} differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
