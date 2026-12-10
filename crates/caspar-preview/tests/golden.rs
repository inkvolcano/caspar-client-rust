//! Every string the preview panels build, compared with what the original
//! C++ produces for the same input.
//!
//! `tests/golden/preview.golden` is written by `oracle/preview/build.sh`,
//! which compiles the original's own headers against Qt 6 and prints one case
//! a line: function, JSON arguments, JSON result.

use caspar_common::stream_command;
use caspar_preview::services::{
    loudness_meter, ndi_input_rules, presenter_output_rules, reference_capture_rules as capture,
    reference_image, template_preview_data as template,
};
use qtcompat::size as qt;
use serde_json::Value;

fn text(value: &Value) -> &str {
    value.as_str().expect("a string argument")
}

fn int(value: &Value) -> i32 {
    value.as_i64().expect("an integer argument") as i32
}

fn flag(value: &Value) -> bool {
    value.as_bool().expect("a boolean argument")
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("a list")
        .iter()
        .map(|v| text(v).to_string())
        .collect()
}

fn run(function: &str, a: &[Value]) -> String {
    match function {
        "dataString" => {
            let fields: Vec<(String, String)> = a[0]
                .as_array()
                .unwrap()
                .iter()
                .map(|pair| (text(&pair[0]).to_string(), text(&pair[1]).to_string()))
                .collect();
            template::data_string(&fields, flag(&a[1]), flag(&a[2]), int(&a[3]))
        }
        "debugDataAsJson" => template::debug_data_as_json(text(&a[0])),
        "jsString" => template::js_string(text(&a[0])),
        "fitScript" => {
            let fit = template::fit(int(&a[0]), int(&a[1]), int(&a[2]), int(&a[3]));
            template::fit_script(&fit, int(&a[2]), int(&a[3]))
        }
        "hostForUrl" => presenter_output_rules::host_for_url(text(&a[0])),
        "pageUrl" => presenter_output_rules::page_url(text(&a[0]), int(&a[1]), text(&a[2])),
        "playCommand" => presenter_output_rules::play_command(int(&a[0]), int(&a[1]), text(&a[2])),
        "clearCommand" => presenter_output_rules::clear_command(int(&a[0]), int(&a[1])),
        "plan" => {
            let setting = [
                capture::Setting::Automatic,
                capture::Setting::Ndi,
                capture::Setting::Server,
            ][int(&a[0]) as usize];
            let bits = int(&a[1]);
            let situation = capture::Situation {
                channel: 2,
                server: "Main".to_string(),
                config_read: bits & 1 != 0,
                ndi_declared: bits & 2 != 0,
                ndi_available: bits & 4 != 0,
                media_folder_set: bits & 8 != 0,
                ndi_name: if bits & 16 != 0 {
                    "Channel 2".to_string()
                } else {
                    String::new()
                },
                ndi_source: if bits & 32 != 0 {
                    "PLAYOUT-1 (Channel 2)".to_string()
                } else {
                    String::new()
                },
            };
            let plan = capture::plan(setting, &situation);
            let route = match plan.route {
                capture::Route::None => 0,
                capture::Route::Ndi => 1,
                capture::Route::Server => 2,
            };
            format!("{route}|{}", plan.why)
        }
        "findSource" => capture::find_source(&strings(&a[0]), text(&a[1])),
        "stillCommand" => capture::still_command(
            int(&a[0]),
            &capture::still_name(text(&a[1]).parse().unwrap()),
        ),
        "settingRoundTrip" => capture::setting_text(capture::setting_from(text(&a[0]))).to_string(),
        "hoverSize" => {
            let (w, h) = reference_image::hover_size(Some((int(&a[0]), int(&a[1]))));
            format!("{w}x{h}")
        }
        "fitSize480" => {
            let (w, h) = qt::scaled_keep_aspect(int(&a[0]), int(&a[1]), 480, 480);
            format!("{w}x{h}")
        }
        "parseList" => ndi_input_rules::parse_list(text(&a[0])).join("|"),
        "replyComplete" => ndi_input_rules::reply_complete(text(&a[0])).to_string(),
        "loudnessText" => match &a[0] {
            Value::String(_) => loudness_meter::text(loudness_meter::none()),
            number => loudness_meter::text(number.as_f64().unwrap()),
        },
        "startStream" => stream_command::build_add(
            int(&a[0]),
            int(&a[1]),
            &stream_command::parameters_for(
                text(&a[4]),
                int(&a[2]),
                flag(&a[3]),
                int(&a[5]),
                int(&a[6]),
            ),
        ),
        "stopStream" => stream_command::build_remove(int(&a[0]), int(&a[1])),
        other => panic!("the golden file has a function this test does not know: {other}"),
    }
}

/// Cases where the port answers differently on purpose. Each is listed in
/// DIFFERENCES.md with its reason.
fn deliberate(function: &str, arguments: &[Value]) -> bool {
    // The original's XML builder puts a field's key and value in with chained
    // QString::arg-like substitution in one call, so no case differs there;
    // nothing is excluded today. Kept so an exclusion is a visible, reviewed line.
    let _ = (function, arguments);
    false
}

#[test]
fn every_case_matches_the_original() {
    let golden = include_str!("golden/preview.golden");
    let mut checked = 0;
    let mut failures = Vec::new();

    for line in golden.lines().filter(|l| !l.is_empty()) {
        let mut parts = line.splitn(3, '\t');
        let function = parts.next().unwrap();
        let arguments: Vec<Value> =
            serde_json::from_str(parts.next().expect("arguments")).expect("arguments are JSON");
        let expected: String = serde_json::from_str(parts.next().expect("a result"))
            .expect("the result is a JSON string");

        if deliberate(function, &arguments) {
            continue;
        }
        let actual = run(function, &arguments);
        checked += 1;
        if actual != expected {
            failures.push(format!(
                "{function} {arguments:?}\n   original: {expected:?}\n       port: {actual:?}"
            ));
        }
    }

    assert!(
        checked > 500,
        "the golden file is all there ({checked} cases)"
    );
    assert!(
        failures.is_empty(),
        "{} of {checked} cases differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
