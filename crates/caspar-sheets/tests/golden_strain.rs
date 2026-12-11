//! `strain.golden`: quota accounting and the strain report, against the original.

mod support;

use caspar_common::qt_json;
use caspar_sheets::connection::TemplateSheetConnection;
use caspar_sheets::project::{SheetsProject, SheetsProjectRegistry};
use caspar_sheets::resolver::{quota_limit, ResolverState};
use caspar_sheets::{MemorySettings, Settings};
use regex::Regex;
use support::*;

/// The oracle's scrub: who, when, and how long ago.
pub fn scrub(text: &str) -> String {
    let before = text.to_string();
    let mut t = Regex::new(r#""(at|newest)": ?"[^"]*""#)
        .unwrap()
        .replace_all(text, "\"$1\": \"<time>\"")
        .into_owned();
    t = Regex::new(r#""ageSeconds": ?[-0-9.e+]+"#)
        .unwrap()
        .replace_all(&t, "\"ageSeconds\": <age>")
        .into_owned();
    t = Regex::new(r#""(host|os)": ?"[^"]*""#)
        .unwrap()
        .replace_all(&t, "\"$1\": \"<$1>\"")
        .into_owned();
    if t != before {
        t = Regex::new(r"Content-Length: \d+")
            .unwrap()
            .replace_all(&t, "Content-Length: <scrubbed>")
            .into_owned();
    }
    t
}

// difference: sheets/ordering-where-qt-left-hash
#[test]
fn strain_is_counted_and_reported_as_the_original_does() {
    replay_strain("strain");
}

/// Random cases from `oracle/sheets/gen_cases.py` (item 176).
#[test]
fn strain_is_counted_and_reported_as_the_original_does_on_random_cases() {
    replay_strain("random/strain");
}

fn replay_strain(mode: &str) {
    let settings = MemorySettings::new();
    let mut projects = Vec::new();
    let mut state = ResolverState::new();
    let mut out = String::new();
    let now = 1_765_000_000_000i64;

    for line in cases(mode) {
        let a: Vec<&str> = line.split('|').collect();
        out += &format!("case {}\n", shows(&line));
        let registry = SheetsProjectRegistry::with_projects(projects.clone());
        match a[0] {
            "env" => settings.set(a[1], a[2]),
            "project" => projects.push(SheetsProject {
                name: a[1].into(),
                spreadsheet_id: a[2].into(),
                api_key: a[3].into(),
                proxy_url: a.get(4).unwrap_or(&"").to_string(),
                ..Default::default()
            }),
            "client" => state.note_client_read(a[1], now),
            "templateread" => state.note_template_read(a[1], now),
            "play" => {
                let c = TemplateSheetConnection {
                    tab: a[3].into(),
                    declared: true,
                    ..Default::default()
                };
                state
                    .connection_cache
                    .insert(format!("{}|{}", a[1], a[2]), c);
                state.note_template_played(&registry, a[1], a[2], 30, now);
                out += &format!("  warmQueue {}\n", state.warm_queue_length());
            }
            "proxyread" => state.note_proxy_read(a[1], now),
            "external" => {
                let report = qt_json::parse_object(&unescape(a[1]));
                let r = state.accept_external_report(&report, now);
                out += &format!(
                    "  {} [{}]\n",
                    r.is_ok() as i32,
                    shows(&r.err().unwrap_or_default())
                );
            }
            "report" => {
                let report =
                    state.strain_report(&registry, quota_limit(&settings), "me", "now", now);
                out += &format!("  {}\n", shows(&scrub(&qt_json::to_indented(&report))));
            }
            "usage" => {
                for u in state.quota_usage_by_key(&registry, now) {
                    out += &format!(
                        "  key [{}] project [{}] client {} template {} external {}\n",
                        u.key_id,
                        shows(&u.project),
                        u.client_reads,
                        u.template_reads,
                        u.external_reads
                    );
                }
                let q = state.quota_usage(&registry, now);
                out += &format!(
                    "  worst client {} template {} external {} [{}]\n",
                    q.client_calls,
                    q.template_calls,
                    q.external_calls,
                    shows(&q.busiest_project)
                );
                out += &format!("  limit {}\n", quota_limit(&settings));
            }
            other => panic!("unknown case {other}"),
        }
    }
    assert_golden(mode, &out);
}
