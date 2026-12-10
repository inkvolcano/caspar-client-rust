//! Differential check (item 168): random (seeded) inputs in the shapes the
//! caspar-common rules take, answered by the original C++ and by the port.
//!
//! `oracle/common_differential/gen_cases.py` writes the cases and
//! `oracle/common_differential/build.sh <client>` the original's answers, into
//! `tests/golden/differential/`:
//!
//! - `rules.txt.gz`: batch A (timing, versions, triggers, as-run, auto-save,
//!   undo, inspector keys, find/replace, drop, frozen, standing failures,
//!   shotbox), in `common_rules.txt`'s format, replayed by the same code as
//!   `oracle_common_rules.rs`.
//! - `answers.jsonl.gz`: batch B (Qt JSON, clip window, NDI input, presenter
//!   output, reference image, media info, OGraf library, template preview and
//!   scan, reference capture) checked here, and batch C (layout presets,
//!   client releases, log lines, server config XML and schema values, server
//!   releases) in `batch_c.jsonl.gz`'s record shapes, checked by the same code
//!   as `oracle_batch_c.rs`.
//!
//! Those two files are included as modules, so their own tests also run in
//! this binary.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;

use caspar_common::qt_json;
use caspar_common::{
    clip_window, media_info_summary, ndi_input_rules, ograf_library, presenter_output_rules,
    reference_capture_rules, reference_image, template_preview_data, template_scan,
};
use serde_json::{json, Value};

#[path = "oracle_batch_c.rs"]
mod batch_c;
#[path = "oracle_common_rules.rs"]
mod rules;

fn gunzip(name: &str) -> String {
    let path = format!(
        "{}/tests/golden/differential/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut text = String::new();
    flate2::read::GzDecoder::new(file)
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("a string: {v}"))
}

fn int(v: &Value) -> i32 {
    v.as_i64().unwrap_or_else(|| panic!("an integer: {v}")) as i32
}

fn bits(v: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(s(v), 16).unwrap())
}

fn hex(v: f64) -> String {
    format!("{:x}", v.to_bits())
}

/// The port's answer to a batch B case, in the shape differential.cpp writes.
fn batch_b(r: &Value) -> Option<Value> {
    use ndi_input_rules as ndi;
    use presenter_output_rules as presenter;
    use reference_image as image;
    use template_preview_data as preview;
    let input = || s(&r["in"]);
    Some(match s(&r["k"]) {
        "json" => json!(match qt_json::parse(input().as_bytes()) {
            Ok(doc) => qt_json::to_compact(&doc),
            Err(e) => format!("error: {}", e.error_string()),
        }),
        "clip" => {
            let a: Vec<f64> = r["in"].as_array().unwrap().iter().map(bits).collect();
            let w = clip_window::from(a[0], a[1], a[2], a[3]);
            json!([w.r#in, w.out, w.length, w.elapsed, w.remaining].map(hex))
        }
        "ndi-command" => json!(ndi::command(
            s(&r["action"]),
            int(&r["channel"]),
            int(&r["layer"]),
            s(&r["source"]),
            s(&r["transition"]),
            int(&r["duration"]),
            s(&r["tween"]),
            s(&r["direction"]),
            r["low"].as_bool().unwrap(),
        )),
        "ndi-list" => json!(ndi::parse_list(input())),
        "ndi-complete" => json!(ndi::reply_complete(input())),
        "presenter-host" => json!(presenter::host_for_url(input())),
        "presenter-url" => json!(presenter::page_url(
            s(&r["host"]),
            int(&r["port"]),
            s(&r["token"])
        )),
        "presenter-play" => json!(presenter::play_command(
            int(&r["channel"]),
            int(&r["layer"]),
            s(&r["url"])
        )),
        "presenter-clear" => json!(presenter::clear_command(
            int(&r["channel"]),
            int(&r["layer"])
        )),
        "image-file" => json!(image::is_image_file(input())),
        "image-hover" => {
            let (w, h) = image::hover_size(Some((int(&r["w"]), int(&r["h"]))));
            json!(format!("{w}x{h}"))
        }
        "image-note" => json!(image::hover_html("", s(&r["note"]))),
        "image-hint" => json!(image::hover_with_hint("", s(&r["note"]), s(&r["hint"]))),
        "mediainfo" => json!([
            media_info_summary::summarize(input().as_bytes(), false),
            media_info_summary::summarize(input().as_bytes(), true),
        ]),
        "mediainfo-rate" => json!(media_info_summary::rate_text(bits(&r["in"]))),
        "mediainfo-length" => json!(media_info_summary::length_text(bits(&r["in"]))),
        "ograf-library" => json!([
            ograf_library::item_name_for(s(&r["path"])),
            ograf_library::display_name_for(s(&r["name"]), s(&r["path"])),
        ]),
        "preview-data" => {
            let fields: Vec<(String, String)> = r["fields"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| (s(&f[0]).to_string(), s(&f[1]).to_string()))
                .collect();
            json!(preview::data_string(
                &fields,
                r["json"].as_bool().unwrap(),
                r["upper"].as_bool().unwrap(),
                int(&r["nl"]),
            ))
        }
        "preview-js" => json!(preview::js_string(input())),
        "preview-debug" => json!(preview::debug_data_as_json(input())),
        "preview-fit" => {
            let (dw, dh) = (int(&r["dw"]), int(&r["dh"]));
            let fit = preview::fit(int(&r["pw"]), int(&r["ph"]), dw, dh);
            json!(preview::fit_script(&fit, dw, dh))
        }
        "scan-notice" => json!(template_scan::skipped_notice(r["in"].as_i64().unwrap())),
        "scan-strip" => json!(String::from_utf8_lossy(
            &template_scan::without_base64_payloads(input().as_bytes())
        )),
        "capture-find" => {
            let sources: Vec<String> = r["sources"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| s(v).to_string())
                .collect();
            json!(reference_capture_rules::find_source(
                &sources,
                s(&r["name"])
            ))
        }
        "capture-still" => json!(reference_capture_rules::still_command(
            int(&r["channel"]),
            &reference_capture_rules::still_name(r["stamp"].as_i64().unwrap()),
        )),
        _ => return None,
    })
}

/// Whether JSON text escapes half of a surrogate pair on its own.
fn has_lone_surrogate_escape(text: &str) -> bool {
    let unit = |at: usize| {
        text.get(at..at + 6)
            .and_then(|e| e.strip_prefix("\\u"))
            .and_then(|h| u16::from_str_radix(h, 16).ok())
    };
    let mut at = 0;
    while let Some(found) = text[at..].find("\\u") {
        let i = at + found;
        match unit(i) {
            Some(0xD800..=0xDBFF) => {
                if !matches!(unit(i + 6), Some(0xDC00..=0xDFFF)) {
                    return true;
                }
                at = i + 12;
            }
            Some(0xDC00..=0xDFFF) => return true,
            _ => at = i + 2,
        }
    }
    false
}

/// Inputs where the port answers differently on purpose, with the reason
/// (crates/caspar-common/DIFFERENCES.md). Each must still differ.
fn deliberate(record: &Value) -> Option<&'static str> {
    let input = record["in"].as_str().unwrap_or_default();
    match s(&record["k"]) {
        // A Rust string cannot hold half of a surrogate pair; the port gives
        // U+FFFD where Qt keeps the lone `\uD8xx` (qt_json module docs).
        "json" if has_lone_surrogate_escape(input) => Some("lone surrogate"),
        _ => None,
    }
}

/// Batch A lines `rules::replay` must not see, with why. Returns the lines it
/// should see and the set-aside lines with their reason.
fn set_aside(golden: &str) -> (String, Vec<(&'static str, String)>) {
    // The commands the original's fromCommand refused (its own answer, from
    // the same file). The client writes an as-run line only after fromCommand
    // accepted the command (AsRunLogWriter.cpp:69), but the oracle calls
    // csvLine regardless, with the channel a refused parse left half-filled;
    // the port has no half-filled entry to give.
    let refused: std::collections::HashSet<&str> = golden
        .lines()
        .filter_map(|l| l.strip_prefix("asrun.fromCommand\t"))
        .filter_map(|l| l.strip_suffix("\t=>\tno"))
        .collect();
    let mut kept = String::new();
    let mut aside = Vec::new();
    for line in golden.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let reason = match fields[0] {
            "asrun.csvLine" if refused.contains(fields[3]) => {
                Some("csvLine after a refused fromCommand")
            }
            "timing.formatLength" if fields[1] == "inf" => Some("qRound64(inf)"),
            _ => None,
        };
        match reason {
            Some(reason) => aside.push((reason, line.to_string())),
            None => {
                kept.push_str(line);
                kept.push('\n');
            }
        }
    }
    (kept, aside)
}

// difference: common/format-length-infinite
// difference: common/as-run-line-refused-command-not-compared
#[test]
fn random_batch_a_answers_are_the_originals() {
    let (kept, aside) = set_aside(&gunzip("rules.txt.gz"));
    for (reason, line) in &aside {
        if *reason == "qRound64(inf)" {
            // DIFFERENCES.md, "An infinite length": qRound64(inf) is undefined
            // behaviour in C++; x86 builds of the original show 0:00.
            assert!(line.ends_with("=>\t0:00"), "{line}");
            assert_ne!(
                caspar_common::rundown_timing::format_length(f64::INFINITY),
                "0:00"
            );
        }
    }
    assert!(aside.len() < 400, "set aside {} lines", aside.len());
    rules::replay(&kept, 9000);
}

// difference: common/server-config-error-wording
// difference: common/presets-releases-read-qt-json
#[test]
fn random_batch_b_and_c_answers_are_the_originals() {
    let mut parsed = HashMap::new();
    let mut counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut shown = 0;
    let mut agreeing_deliberate = Vec::new();
    let mut wording = Vec::new();
    for line in gunzip("answers.jsonl.gz").lines() {
        let record: Value = serde_json::from_str(&batch_c::lone_surrogates_to_fffd(line)).unwrap();
        let kind = s(&record["k"]).to_string();
        let (got, want) = match batch_b(&record) {
            Some(got) => (got, record["out"].clone()),
            None => (
                batch_c::actual(&record, &mut parsed),
                batch_c::expected(&record),
            ),
        };
        let entry = counts.entry(kind.clone()).or_default();
        entry.0 += 1;
        let same = got == want;
        // DIFFERENCES.md, "Server config error wording": on a malformed file
        // both refuse, but for rarer malformations the port's message (or
        // line) is not Qt's. Whether it is refused, and the file written
        // back when it is not, must always agree.
        if kind == "xml" && !same && want["ok"] == false && got["ok"] == false {
            wording.push(format!(
                "{line}\n  got  {}\n  want {}",
                got["error"], want["error"]
            ));
            continue;
        }
        if let Some(reason) = deliberate(&record) {
            if same {
                agreeing_deliberate.push(format!("{reason}: {line}"));
            }
            continue;
        }
        if !same {
            entry.1 += 1;
            if shown < 40 || std::env::var_os("ORACLE_SHOW_ALL").is_some() {
                shown += 1;
                eprintln!("MISMATCH {line}\n  got  {got}\n  want {want}\n");
            }
        }
    }
    let failed: usize = counts.values().map(|c| c.1).sum();
    for (kind, (total, bad)) in &counts {
        eprintln!("{kind}: {total} cases, {bad} differ");
    }
    eprintln!("xml: {} refusals worded differently", wording.len());
    if std::env::var_os("ORACLE_SHOW_ALL").is_some() {
        eprintln!("{}", wording.join("\n"));
    }
    // A ratchet: lower it when the reader learns more of Qt's wording.
    assert!(
        wording.len() <= 47,
        "more refusals worded differently than before"
    );
    assert!(counts.len() >= 35, "the golden file is missing kinds");
    assert!(
        agreeing_deliberate.is_empty(),
        "deliberate differences that now agree:\n{}",
        agreeing_deliberate.join("\n")
    );
    assert_eq!(failed, 0, "the port differs from the original");
}
