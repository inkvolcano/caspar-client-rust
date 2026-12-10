//! Replays `tests/golden/batch_c.jsonl.gz`, which `oracle/common_batch_c/build.sh`
//! writes by running the original C++ (`src/Common` headers compiled against
//! Qt 6) over a spread of inputs. Every record holds the inputs and what the
//! original produced; the port must produce exactly the same.
//!
//! Records, by `k`: `hsl` (QColor::fromHslF().name()), `badge`
//! (ChannelBadge::style and ChannelColor::hue), `css` (WidgetHeaderCSS),
//! `sanitise`/`serialise`/`deserialise` (LayoutPreset), `release`/`source`/
//! `sha` (ClientRelease), `loglines` (LogLines), `xml`/`xml-damaged`
//! (ServerConfigXml parse and write), `fields`/`value`/`version`/`check`/`item`
//! (ServerConfigSchema), `carry`/`tag`/`size` (ServerReleases).

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};

use caspar_common::global::{channel_color, color_cache};
use caspar_common::server_config_schema::{self as schema, Version};
use caspar_common::server_config_xml::{self as xml, Document, NodePtr};
use caspar_common::{channel_badge, client_release, layout_preset, log_lines, server_releases};
use serde_json::{json, Value};

fn bits(v: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(v.as_str().unwrap(), 16).unwrap())
}

fn hex(v: f64) -> String {
    format!("{:x}", v.to_bits())
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap()
}

fn document_json(d: &Document) -> Value {
    json!({
        "ok": d.ok,
        "error": d.error,
        "line": d.error_line,
        "written": if d.ok { xml::write(d) } else { String::new() },
    })
}

fn version_of(n: i64) -> Version {
    match n {
        0 => Version::V24,
        1 => Version::V25,
        _ => Version::Master,
    }
}

/// Every element of a parsed document, breadth first, as the oracle lists them.
fn all_elements(document: &Document) -> Vec<NodePtr> {
    let mut all: Vec<NodePtr> = document.root.iter().cloned().collect();
    let mut i = 0;
    while i < all.len() {
        let children = xml::elements(Some(&all[i]), "");
        all.extend(children);
        i += 1;
    }
    all
}

pub(crate) fn actual(
    record: &Value,
    parsed: &mut HashMap<String, (Document, Vec<NodePtr>)>,
) -> Value {
    let r = record;
    match s(&r["k"]) {
        "hsl" => json!(channel_badge::hsl_f_name(bits(&r["h"]), bits(&r["s"]), bits(&r["l"]))),
        "badge" => {
            channel_color::set_angle(bits(&r["angle"]));
            channel_color::set_offset(bits(&r["offset"]));
            channel_color::set_saturation(bits(&r["saturation"]));
            channel_color::set_lightness(bits(&r["lightness"]));
            let channel = r["channel"].as_i64().unwrap() as i32;
            json!({
                "hue": hex(channel_color::hue(channel)),
                "out": channel_badge::style(channel, r["big"].as_bool().unwrap()),
            })
        }
        "css" => {
            let v = &r["in"];
            let mut cache = color_cache::ColorCache {
                header_line_master: s(&v["headerLineMaster"]).into(),
                header_block_master: s(&v["headerBlockMaster"]).into(),
                header_text_master: s(&v["headerTextMaster"]).into(),
                header_line_rundown: s(&v["headerLineRundown"]).into(),
                header_block_rundown: s(&v["headerBlockRundown"]).into(),
                header_text_rundown: s(&v["headerTextRundown"]).into(),
                library_section_line: s(&v["librarySectionLine"]).into(),
                customize_headers: v["customizeHeaders"].as_bool().unwrap(),
                ..Default::default()
            };
            for o in v["overrides"].as_array().unwrap() {
                let panel = s(&o[0]);
                cache.set_line_override(panel, s(&o[1]));
                cache.set_block_override(panel, s(&o[2]));
                cache.set_text_override(panel, s(&o[3]));
            }
            json!(color_cache::widget_header_css(&cache))
        }
        "sanitise" => json!(layout_preset::sanitise_name(s(&r["in"]))),
        "serialise" => {
            let values: BTreeMap<String, String> = r["in"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), s(v).to_string()))
                .collect();
            json!(layout_preset::serialise(&values))
        }
        "deserialise" => json!(layout_preset::deserialise(s(&r["in"]), s(&r["scope"]))),
        "release" => {
            let v = client_release::parse(s(&r["in"]));
            json!({
                "valid": v.valid, "major": v.major, "minor": v.minor, "revision": v.revision,
                "build": v.build, "text": v.text, "describe": client_release::describe(&v),
            })
        }
        "source" => json!({
            "out": client_release::normalise_source(s(&r["in"])),
            "allowed": client_release::is_allowed_source_in(s(&r["in"]), &[client_release::ORIGINAL_SOURCE]),
        }),
        "sha" => json!(client_release::sha256_for("app.zip", s(&r["in"])).unwrap_or_default()),
        "asset" => {
            let names: Vec<String> = r["in"].as_array().unwrap().iter().map(|n| s(n).to_string()).collect();
            json!(client_release::asset_for(s(&r["platform"]), &names).unwrap_or_default())
        }
        "label" => json!(client_release::choice_label(
            &client_release::parse(s(&r["in"])),
            &client_release::parse(s(&r["running"])),
            r["newest"].as_bool().unwrap(),
        )),
        "record" => {
            let d = client_release::parse_record(s(&r["in"]));
            json!({
                "valid": d.valid, "tag": d.tag, "asset": d.asset, "sha256": d.sha256,
                "size": d.size.to_string(), "when": d.when,
            })
        }
        "loglines" => Value::Array(
            log_lines::parse(s(&r["in"]))
                .iter()
                .map(|e| {
                    json!({
                        "time": e.time, "level": e.level.to_string(), "text": e.text,
                        "format": log_lines::format(e),
                    })
                })
                .collect(),
        ),
        "xml" | "xml-damaged" => document_json(&xml::parse(s(&r["in"]))),
        "fields" => Value::Array(
            schema::fields_for(s(&r["in"]))
                .iter()
                .map(|f| {
                    json!({
                        "path": f.path, "type": format!("{:?}", f.ty), "default": f.default_text,
                        "values": f.values, "since": f.since as i32, "label": f.label, "help": f.help,
                        "required": f.required, "keepGroups": f.keep_groups,
                        "caseSensitive": f.case_sensitive, "section": f.section,
                    })
                })
                .collect(),
        ),
        "value" => {
            let fields = schema::fields_for(s(&r["kind"]));
            let field = fields.iter().find(|f| f.path == s(&r["path"])).unwrap();
            json!(schema::value_problem(field, s(&r["in"]), &["my1080"]).unwrap_or_default())
        }
        "version" => json!(schema::version_from_text(s(&r["in"])) as i32),
        "check" => {
            let document = xml::parse(s(&r["in"]));
            let problems = schema::check(
                &document,
                version_of(r["version"].as_i64().unwrap()),
                r["windows"].as_bool().unwrap(),
            );
            Value::Array(
                problems
                    .iter()
                    .map(|p| json!({"stops": p.stops_server, "where": p.where_, "text": p.text}))
                    .collect(),
            )
        }
        "item" => {
            let config = s(&r["config"]).to_string();
            let (document, all) = parsed.entry(config.clone()).or_insert_with(|| {
                let d = xml::parse(&config);
                let all = all_elements(&d);
                (d, all)
            });
            let index = r["index"].as_i64().unwrap() as usize;
            let kind = s(&r["kind"]);
            let element = &all[index];
            let item = schema::new_item(kind, document.root.as_ref(), Some(element));
            let single = Document {
                ok: true,
                root: Some(item),
                ..Document::default()
            };
            json!({
                "title": schema::item_title(element, kind, index as i32),
                "new": xml::write(&single),
            })
        }
        "carry" => {
            let carried = server_releases::carry_config(s(&r["in"]), s(&r["folder"]));
            json!({"xml": carried.xml, "changed": carried.changed})
        }
        "tag" => json!(server_releases::version_from_tag(s(&r["in"]))),
        "size" => json!(server_releases::listing_size(s(&r["in"])).to_string()),
        "github-releases" => server_releases::parse_github_releases(s(&r["in"]).as_bytes())
            .into_iter()
            .map(|b| {
                json!({
                    "kind": if b.kind == server_releases::Kind::PreRelease { "pre" } else { "stable" },
                    "version": b.version,
                    "title": b.title,
                    "date": b.date.map(|d| d.format("%Y-%m-%dT%H:%M:%SZ").to_string()).unwrap_or_default(),
                    "size": b.size.to_string(),
                    "url": b.url,
                    "notes": b.notes,
                    "sha256": b.sha256,
                })
            })
            .collect(),
        other => panic!("unknown record kind {other}"),
    }
}

/// Server config inputs where the port writes something else on purpose
/// (DIFFERENCES.md, "Server config whitespace in values" and "Server config
/// namespaces"): the input, the original's text and the port's text in its
/// `written` output.
const DELIBERATE_XML: &[(&str, &str, &str)] = &[
    (
        "<a b=\"x\ty\nz\r\nw &#10; &amp;\"/>",
        "b=\"x y z w \n &amp;\"",
        "b=\"x y z w &#10; &amp;\"",
    ),
    (
        "<a xmlns=\"u\" xmlns:p=\"v\" p:c=\"1\" d=\"2\"><p:e/></a>",
        "<a p:c=\"1\" d=\"2\">\n    <e />",
        "<a xmlns=\"u\" xmlns:p=\"v\" p:c=\"1\" d=\"2\">\n    <p:e />",
    ),
];

/// What the original wrote for a record, in the shape [`actual`] returns.
pub(crate) fn expected(r: &Value) -> Value {
    if matches!(s(&r["k"]), "xml" | "xml-damaged") {
        if let Some((_, original, port)) = DELIBERATE_XML
            .iter()
            .find(|(input, ..)| *input == s(&r["in"]))
        {
            let mut out = r["out"].clone();
            let written = s(&out["written"]);
            assert!(written.contains(original), "golden changed: {written}");
            out["written"] = json!(written.replace(original, port));
            return out;
        }
    }
    match s(&r["k"]) {
        "badge" => json!({"hue": r["hue"], "out": r["out"]}),
        "release" => json!({
            "valid": r["valid"], "major": r["major"], "minor": r["minor"], "revision": r["revision"],
            "build": r["build"], "text": r["text"], "describe": r["describe"],
        }),
        "source" => json!({"out": r["out"], "allowed": r["allowed"]}),
        "record" => json!({
            "valid": r["valid"], "tag": r["tag"], "asset": r["asset"], "sha256": r["sha256"],
            "size": r["size"], "when": r["when"],
        }),
        "item" => json!({"title": r["title"], "new": r["new"]}),
        "carry" => json!({"xml": r["xml"], "changed": r["changed"]}),
        _ => r["out"].clone(),
    }
}

/// Qt's JSON writer escapes half of a surrogate pair as `\\uXXXX` on its own,
/// which serde_json refuses. A Rust string cannot hold one either: the port
/// gives U+FFFD in its place, as Qt does when the text is written as UTF-8.
pub(crate) fn lone_surrogates_to_fffd(line: &str) -> String {
    let surrogate = |s: &str| {
        u16::from_str_radix(s, 16)
            .ok()
            .filter(|u| (0xD800..0xE000).contains(u))
    };
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'u' {
                let code = &line[i + 2..i + 6];
                if let Some(u) = surrogate(code) {
                    let pair = (0xD800..0xDC00).contains(&u)
                        && line.get(i + 6..i + 8) == Some("\\u")
                        && line
                            .get(i + 8..i + 12)
                            .and_then(surrogate)
                            .is_some_and(|low| low >= 0xDC00);
                    if pair {
                        out.push_str(&line[i..i + 12]);
                        i += 12;
                    } else {
                        out.push_str("\\ufffd");
                        i += 6;
                    }
                    continue;
                }
            }
            out.push_str(&line[i..i + 2]);
            i += 2;
            continue;
        }
        let c = line[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

#[test]
fn batch_c_matches_the_original() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/batch_c.jsonl.gz");
    let file = std::fs::File::open(path).expect("golden file");
    let reader = BufReader::new(flate2::read::GzDecoder::new(file));

    let mut parsed = HashMap::new();
    let mut counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut shown = 0;
    for line in reader.lines() {
        let line = line.unwrap();
        let record: Value = serde_json::from_str(&lone_surrogates_to_fffd(&line)).unwrap();
        let kind = s(&record["k"]).to_string();
        let want = expected(&record);
        let got = actual(&record, &mut parsed);
        let entry = counts.entry(kind).or_default();
        entry.0 += 1;
        if got != want {
            entry.1 += 1;
            if shown < 30 || std::env::var_os("ORACLE_SHOW_ALL").is_some() {
                shown += 1;
                eprintln!("MISMATCH {line}\n  got {got}\n");
            }
        }
    }
    let failed: usize = counts.values().map(|c| c.1).sum();
    for (kind, (total, bad)) in &counts {
        eprintln!("{kind}: {total} records, {bad} differ");
    }
    assert!(counts.len() >= 20, "golden file is missing record kinds");
    assert_eq!(failed, 0, "port differs from the original");
}
