//! The port against the original, case by case. tests/golden/updater_cases.txt
//! holds the inputs; updater_cases.golden is what the original C++ returned
//! for each (oracle/caspar-updater/updater_oracle.cpp, compiled against Qt 6).
//! This computes every line again with the Rust port and requires the same
//! text.

use caspar_common::bug_report_rules as br;
use caspar_common::client_release as cr;
use caspar_common::server_releases as sr;
use caspar_updater::process_control as pc;

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn yes(v: bool) -> String {
    if v { "true" } else { "false" }.to_string()
}

fn version(v: &cr::Version) -> String {
    format!(
        "{} {} {} {} {} [{}]",
        yes(v.valid),
        v.major,
        v.minor,
        v.revision,
        v.build,
        v.text
    )
}

fn build(b: &sr::Build) -> String {
    let date = match b.date {
        None => "invalid".to_string(),
        Some(d) if b.kind == sr::Kind::Nightly => d.format("%Y-%m-%d %H:%M").to_string(),
        // GitHub dates are kept as UTC.
        Some(d) => d.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
    };
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        sr::kind_text(b.kind),
        b.version,
        b.title,
        b.branch,
        b.commit,
        date,
        b.size,
        b.url,
        b.sha256,
        b.notes
    )
}

fn run(f: &[String]) -> String {
    let a = |i: usize| f.get(i).cloned().unwrap_or_default();
    let date = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();

    match f[0].as_str() {
        "parse" => version(&cr::parse(&a(1))),
        "describe" => cr::describe(&cr::parse(&a(1))),
        "isNewer" => yes(cr::is_newer(&cr::parse(&a(1)), &cr::parse(&a(2)))),
        "choiceLabel" => cr::choice_label(&cr::parse(&a(1)), &cr::parse(&a(2)), a(3) == "1"),
        "normaliseSource" => cr::normalise_source(&a(1)),
        // The original's list, whatever CASPAR_UPDATE_SOURCE this was built with.
        "isAllowedSource" => yes(cr::is_allowed_source_in(&a(1), &[cr::ORIGINAL_SOURCE])),
        "assetFor" => {
            let names: Vec<String> = a(2).split('|').map(str::to_string).collect();
            cr::asset_for(&a(1), &names).unwrap_or_default().to_string()
        }
        "sha256For" => cr::sha256_for(&a(1), &a(2)).unwrap_or_default(),
        "isPlainFileName" => yes(cr::is_plain_file_name(&a(1))),
        "isSha256Hex" => yes(cr::is_sha256_hex(&a(1))),
        "parseRecord" => {
            let r = cr::parse_record(&a(1));
            format!(
                "{}|{}|{}|{}|{}|{}",
                yes(r.valid),
                r.tag,
                r.asset,
                r.sha256,
                r.size,
                r.when
            )
        }
        "recordText" => cr::record_text(&cr::DownloadRecord {
            valid: true,
            tag: a(1),
            asset: a(2),
            sha256: a(3),
            size: a(4).parse().unwrap(),
            when: a(5),
        }),
        "whatsNew" => cr::whats_new(&a(1)),
        "whatsNewSince" => {
            let releases: Vec<cr::PublishedNotes> = f[3..]
                .chunks(2)
                .filter(|p| p.len() == 2)
                .map(|p| cr::PublishedNotes {
                    version: cr::parse(&p[0]),
                    notes: p[1].clone(),
                })
                .collect();
            cr::whats_new_since(&releases, &cr::parse(&a(1)), &cr::parse(&a(2)))
        }
        "versionFromTag" => sr::version_from_tag(&a(1)),
        "isNewerVersion" => yes(sr::is_newer_version(&a(1), &a(2))),
        "listingSize" => sr::listing_size(&a(1)).to_string(),
        "parseNightlyBranches" => sr::parse_nightly_branches(&a(1)).join("|"),
        "orderBranches" => {
            sr::order_branches(a(1).split('|').map(str::to_string).collect()).join("|")
        }
        "isRelativeConfigPath" => yes(sr::is_relative_config_path(&a(1))),
        "configBackupName" => sr::config_backup_name(date(&a(1))),
        "carryConfig" => {
            let c = sr::carry_config(&a(1), &a(2));
            format!("{}\n--\n{}", c.xml, c.changed.join("\n"))
        }
        "parseNightlyIndex" => {
            sr::parse_nightly_index(&a(1), &a(2), &a(3), sr::NIGHTLIES_PER_BRANCH)
                .iter()
                .map(|b| format!("{} folder={}", build(b), sr::folder_name(b)))
                .collect::<Vec<_>>()
                .join("\n")
        }
        "parseGitHubReleases" => {
            let builds = sr::parse_github_releases(a(1).as_bytes());
            let mut out: Vec<String> = builds
                .iter()
                .map(|b| format!("{} folder={}", build(b), sr::folder_name(b)))
                .collect();
            out.push(format!("newest={}", sr::newest_stable(&builds).version));
            out.join("\n")
        }
        "isSecretSetting" => yes(br::is_secret_setting(&a(1))),
        "logFileNames" => br::log_file_names(date(&a(1))).join("|"),
        "reportFolderName" => br::report_folder_name(
            chrono::NaiveDateTime::parse_from_str(&a(1), "%Y-%m-%d %H:%M").unwrap(),
        ),
        "isClientCrashFolder" => yes(br::is_client_crash_folder(&a(1))),
        "isClientEvent" => yes(br::is_client_event(&a(1))),
        "isClientDump" => yes(br::is_client_dump(&a(1))),
        "samePath" => yes(pc::same_path(&a(1), &a(2))),
        "availabilityFor" => {
            let s = pc::availability_for(
                &a(1),
                a(2) == "1",
                a(3) == "1",
                a(4).parse().unwrap(),
                a(5).parse().unwrap(),
            );
            format!("{} {} {}", yes(s.can_start), yes(s.can_stop), s.note)
        }
        "jsonCompact" => {
            let mut object = serde_json::Map::new();
            for pair in f[1..].chunks(2).filter(|p| p.len() == 2) {
                object.insert(pair[0].clone(), serde_json::Value::String(pair[1].clone()));
            }
            caspar_updater::repo_publisher::qt_compact_json(&serde_json::Value::Object(object))
        }
        other => panic!("unknown case {other}"),
    }
}

#[test]
fn every_case_matches_the_original() {
    // Nightly listings are read as local time, and the golden file was
    // written in UTC.
    std::env::set_var("TZ", "UTC");

    let golden = include_str!("golden/updater_cases.golden");
    let mut failures = Vec::new();
    let mut count = 0;
    for line in golden.lines() {
        let (input, wanted) = line.split_once("\t=>\t").expect("a golden line");
        let fields: Vec<String> = input.split('\t').map(unescape).collect();
        let got = escape(&run(&fields));
        count += 1;
        if got != wanted {
            failures.push(format!(
                "{input}\n    original: {wanted}\n    port:     {got}"
            ));
        }
    }
    assert!(count > 150, "the golden file was read ({count} cases)");
    assert!(
        failures.is_empty(),
        "{} of {count} cases differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn the_golden_file_covers_every_case() {
    let cases = include_str!("golden/updater_cases.txt")
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .count();
    let golden = include_str!("golden/updater_cases.golden").lines().count();
    assert_eq!(
        cases, golden,
        "regenerate with oracle/caspar-updater/build.sh"
    );
}

// difference: updater/non-ascii-digits-release-tags-separators
#[test]
fn only_ascii_digits_are_digits_in_a_tag() {
    // U+0662 U+0665 U+0661: "251" in Arabic-Indic digits. As Qt's \d (and
    // not the Rust regex default), they are not digits.
    assert_eq!(sr::version_numbers("CasparCG 2.5.1"), Some((2, 5, 1)));
    assert_eq!(
        sr::version_numbers("CasparCG \u{662}.\u{665}.\u{661}"),
        None
    );
    assert_eq!(sr::version_numbers("2.\u{665}.1"), None);
    assert_eq!(sr::version_numbers("2.5.\u{661}"), Some((2, 5, 0)));
}
