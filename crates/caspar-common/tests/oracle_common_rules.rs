//! Replays `tests/golden/common_rules.txt`, which `oracle/common_rules/run.sh`
//! writes by running the original C++ rules headers (compiled against Qt 6)
//! over `oracle/common_rules/cases.txt`. Every answer the port gives must be
//! the original's, field for field.
//!
//! Each golden line is a function, its arguments, `=>`, then the answer's
//! fields, tab-separated and escaped (`\\ \t \n \r \u{HEX}`). Doubles are
//! written with `%.17g` and compared as numbers.
//!
//! A Rust string cannot hold half of a surrogate pair. Where the original's
//! answer does (an excerpt cut through an emoji), the port gives U+FFFD in its
//! place, which is also what Qt writes when such a string is encoded as UTF-8;
//! the comparison reads the golden file that way.

use caspar_common::{
    as_run_log, auto_save_naming, check_in_target, drop_rules, find_replace_rules, frozen_rules,
    inspector_undo_rules, live_run_sheet_rules, readiness_rules, run_sheet_rules, rundown_timing,
    rundown_versions, shotbox_rules, standing_failures, time_trigger_rules, undo_snapshot,
};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

const GOLDEN: &str = include_str!("golden/common_rules.txt");

fn unescape(field: &str) -> String {
    let mut out = String::new();
    let mut chars = field.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('u') if chars.peek() == Some(&'{') => {
                chars.next();
                let hex: String = chars.by_ref().take_while(|&c| c != '}').collect();
                let code = u32::from_str_radix(&hex, 16).expect("a hex code point");
                out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn yes(value: bool) -> String {
    if value { "true" } else { "false" }.to_string()
}

fn int(text: &str) -> i64 {
    text.parse()
        .unwrap_or_else(|_| panic!("an integer: {text}"))
}

fn double(text: &str) -> f64 {
    text.parse().unwrap_or_else(|_| panic!("a number: {text}"))
}

fn date_time(text: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.3f")
        .unwrap_or_else(|_| panic!("a date-time: {text}"))
}

fn date_time_text(value: Option<NaiveDateTime>) -> String {
    match value {
        Some(value) => value.format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
        None => "invalid".to_string(),
    }
}

fn time(text: &str) -> Option<NaiveTime> {
    if text == "invalid" {
        None
    } else {
        Some(NaiveTime::parse_from_str(text, "%H:%M:%S").unwrap())
    }
}

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn options(match_case: &str, whole_words: &str) -> find_replace_rules::Options {
    find_replace_rules::Options {
        match_case: match_case == "true",
        whole_words: whole_words == "true",
    }
}

/// A number answer: the port's double, to be compared as a number.
struct Number(f64);

enum Answer {
    Text(Vec<String>),
    Numbers(Vec<String>, Number),
    /// The rundown an original's packed step must unpack to.
    Packed(String),
}

/// Cases where the port deliberately answers differently, and why. Each must
/// still differ, so a change on either side is noticed.
fn deliberate(name: &str, args: &[String]) -> Option<&'static str> {
    match name {
        // QString::arg chained three times substitutes "%1".."%3" found inside
        // the label; PORTING.md, "Deliberate differences".
        "readiness.check" if args.iter().any(|a| a.contains('%')) => Some("chained QString::arg"),
        _ => None,
    }
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn text(fields: impl IntoIterator<Item = impl Into<String>>) -> Answer {
    Answer::Text(fields.into_iter().map(Into::into).collect())
}

fn one(field: impl Into<String>) -> Answer {
    Answer::Text(vec![field.into()])
}

fn run(name: &str, a: &[String]) -> Answer {
    use rundown_timing as timing;
    use time_trigger_rules as triggers;

    match name {
        "timing.parseHardOut" => one(timing::parse_hard_out(&a[0]).to_string()),
        "timing.formatTimeOfDay" => one(timing::format_time_of_day(int(&a[0]) as i32)),
        "timing.formatLength" => one(timing::format_length(double(&a[0]))),
        "timing.overBy" => Answer::Numbers(
            vec![],
            Number(timing::over_by(
                int(&a[0]) as i32,
                double(&a[1]),
                int(&a[2]) as i32,
            )),
        ),
        "timing.clipSeconds" => Answer::Numbers(
            vec![],
            Number(timing::clip_seconds(
                double(&a[0]),
                int(&a[1]) as i32,
                int(&a[2]) as i32,
                double(&a[3]),
            )),
        ),
        "timing.durationSeconds" => Answer::Numbers(
            vec![],
            Number(timing::duration_seconds(
                int(&a[0]) as i32,
                a[1] == "true",
                double(&a[2]),
            )),
        ),
        "timing.hardOutIn" => one(timing::hard_out_in(&a[0])),

        "versions.folderFor" => one(rundown_versions::folder_for(&a[0])),
        "versions.versionName" => one(rundown_versions::version_name(&a[0], date_time(&a[1]))),
        "versions.versionTime" => one(date_time_text(rundown_versions::version_time(&a[0], &a[1]))),
        "versions.versionsAmong" => text(rundown_versions::versions_among(&a[0], &a[1..])),
        "versions.beyondKept" => text(rundown_versions::beyond_kept(
            &a[0],
            &a[2..],
            int(&a[1]) as usize,
        )),

        "triggers.parse" => one(match triggers::parse(&a[0]) {
            Some(t) => t.format("%H:%M:%S").to_string(),
            None => "invalid".to_string(),
        }),
        "triggers.normalised" => one(triggers::normalised(&a[0])),
        // The oracle runs in UTC; tests/locale_time in caspar-ui covers zones.
        "triggers.next" => one(date_time_text(Some(
            triggers::next(time(&a[0]), &date_time(&a[1]).and_utc()).naive_utc(),
        ))),
        "triggers.due" => {
            let last = (a[1] != "invalid").then(|| date_time(&a[1]).and_utc());
            one(yes(triggers::due(
                time(&a[0]),
                last.as_ref(),
                &date_time(&a[2]).and_utc(),
            )))
        }
        "triggers.countdown" => one(triggers::countdown(
            time(&a[0]),
            &date_time(&a[1]).and_utc(),
        )),

        "asrun.words" => text(as_run_log::words(&a[0])),
        "asrun.fromCommand" => match as_run_log::from_command(&a[0]) {
            Some(e) => text([
                "yes".to_string(),
                e.channel.to_string(),
                e.layer.to_string(),
                e.action,
                e.what,
            ]),
            None => one("no"),
        },
        "asrun.csvField" => one(as_run_log::csv_field(&a[0])),
        "asrun.csvLine" => {
            let entry = as_run_log::from_command(&a[2]).unwrap_or_default();
            one(as_run_log::csv_line(date_time(&a[0]), &a[1], &entry, &a[2]))
        }
        "asrun.fileName" => one(as_run_log::file_name(date(&a[0]))),
        "asrun.dateOf" => one(match as_run_log::date_of(&a[0]) {
            Some(d) => d.format("%Y-%m-%d").to_string(),
            None => "invalid".to_string(),
        }),
        "asrun.expired" => text(as_run_log::expired(&a[2..], date(&a[0]), int(&a[1]))),

        "autosave.stemFor" => one(auto_save_naming::stem_for(&a[0])),
        "autosave.markerLineFor" => {
            // The oracle hands the line back as Latin-1, a character a byte.
            let line = auto_save_naming::marker_line_for(&a[0]);
            one(line.iter().map(|&b| b as char).collect::<String>())
        }
        "autosave.originalPathFromLine" => {
            let bytes: Vec<u8> = a[0].chars().map(|c| c as u32 as u8).collect();
            one(match auto_save_naming::original_path_from_line(&bytes) {
                Some(path) => format!("path:{path}"),
                None => "null".to_string(),
            })
        }

        // The original's packed bytes are not compared (see undo_snapshot.rs);
        // what must hold is that the port unpacks the original's step to the
        // same rundown. The answer is checked in `undo_pack_is_compatible`.
        "undo.pack" => Answer::Packed(a[0].clone()),
        "undo.withoutPictures" => one(undo_snapshot::without_pictures(&a[0])),
        "undo.roundTrip" => one(undo_snapshot::unpack(&undo_snapshot::pack(&a[0]))),

        "inspector.keyCanEdit" => {
            let key = i32::from_str_radix(a[0].trim_start_matches("0x"), 16).unwrap();
            one(yes(inspector_undo_rules::key_can_edit(key)))
        }

        "find.matches" => text(
            find_replace_rules::matches(&a[0], &a[1], &options(&a[2], &a[3]))
                .iter()
                .map(ToString::to_string),
        ),
        "find.replaced" => one(find_replace_rules::replaced(
            &a[0],
            &a[1],
            &a[2],
            &options(&a[3], &a[4]),
        )),
        "find.excerpt" => one(find_replace_rules::excerpt(
            &a[0],
            &a[1],
            &options(&a[2], &a[3]),
            int(&a[4]) as usize,
        )),

        "drop.placeFor" => {
            let (top, height) = (int(&a[2]) as i32, int(&a[3]) as i32);
            let place = drop_rules::place_for(
                a[0] == "true",
                int(&a[1]) as i32,
                top,
                height,
                a[4] == "true",
                a[5] == "true",
            );
            text([
                format!("{place:?}"),
                drop_rules::indicator_y(place, top, top + height - 1).to_string(),
                drop_rules::paste_offset(place).to_string(),
            ])
        }

        "frozen.isFrozen" => one(yes(frozen_rules::is_frozen(
            int(&a[0]),
            int(&a[1]),
            double(&a[2]),
            double(&a[3]),
            a[4] == "true",
            a[5] == "true",
            int(&a[6]),
        ))),

        "readiness.check" => {
            let items: Vec<readiness_rules::Item> = a
                .iter()
                .map(|spec| {
                    let p: Vec<&str> = spec.split(',').collect();
                    readiness_rules::Item {
                        id: int(p[0]) as i32,
                        label: p[1].into(),
                        device: p[2].into(),
                        channel: int(p[3]) as i32,
                        disabled: p[4] == "true",
                    }
                })
                .collect();
            let mut asked = Vec::new();
            let findings = readiness_rules::check(&items, |name| {
                asked.push(name.to_string());
                let mut server = readiness_rules::Server {
                    known: name.starts_with('K'),
                    connected: name.contains('C'),
                    ..Default::default()
                };
                if name.contains('L') {
                    server.locked_channels.insert(2);
                }
                server
            });
            let mut out = vec![format!("asked:{}", asked.join("|"))];
            out.extend(
                findings
                    .iter()
                    .map(|f| format!("{:?}:{}:{}", f.kind, f.item, f.text)),
            );
            out.push(readiness_rules::summary(&findings));
            text(out)
        }
        "readiness.summary" => {
            use readiness_rules::{Finding, Kind};
            let mut findings = Vec::new();
            for (kind, count) in [Kind::Server, Kind::Locked, Kind::Media, Kind::Sheet]
                .iter()
                .zip(a)
            {
                for _ in 0..int(count) {
                    findings.push(Finding {
                        kind: *kind,
                        item: 0,
                        text: String::new(),
                    });
                }
            }
            one(readiness_rules::summary(&findings))
        }

        "standing.commandOf" => one(standing_failures::command_of(&a[0])),

        "runsheet.starts" => {
            let lengths: Vec<f64> = a[1..].iter().map(|l| double(l)).collect();
            Answer::Numbers(
                run_sheet_rules::starts(&lengths, int(&a[0]) as i32),
                Number(run_sheet_rules::total(&lengths)),
            )
        }

        "live.liveState" => {
            let live = live_run_sheet_rules::live_state(
                a[0] == "true",
                double(&a[1]),
                double(&a[2]),
                a[3] == "true",
                int(&a[4]),
                double(&a[5]),
                int(&a[6]),
            );
            Answer::Numbers(
                vec![live_run_sheet_rules::state_text(live.state).to_string()],
                Number(live.remaining),
            )
        }
        "live.pick" => {
            let rows: Vec<live_run_sheet_rules::Pick> = a[1..]
                .iter()
                .map(|spec| {
                    let p: Vec<&str> = spec.split(',').collect();
                    live_run_sheet_rules::Pick {
                        on_air: p[0] == "true",
                        disabled: p[1] == "true",
                        remaining: double(p[2]),
                        fired_at: int(p[3]),
                    }
                })
                .collect();
            text([
                live_run_sheet_rules::primary_on_air(&rows).to_string(),
                live_run_sheet_rules::next_item(&rows, int(&a[0]) as i32).to_string(),
            ])
        }

        "shotbox.accepts" => one(yes(shotbox_rules::accepts(&a[0]))),
        "shotbox.room" => one(shotbox_rules::room(int(&a[0]) as i32).to_string()),
        "shotbox.moveTarget" => {
            one(
                shotbox_rules::move_target(int(&a[0]) as i32, int(&a[1]) as i32, int(&a[2]) as i32)
                    .to_string(),
            )
        }
        "shotbox.dropNotice" => one(shotbox_rules::drop_notice(
            int(&a[0]) as i32,
            int(&a[1]) as i32,
            int(&a[2]) as i32,
        )),

        "checkin.decide" => {
            let d = check_in_target::decide(a[0] == "true", &a[1], &a[2], &a[3], &a[4]);
            text([yes(d.send), d.url, d.token, d.reason])
        }
        "checkin.reportFor" => one(format!(
            "{:?}",
            check_in_target::report_for(&a[0], &a[1], int(&a[2]), int(&a[3]) as i32)
        )),
        "checkin.endpointFor" => one(check_in_target::endpoint_for(&a[0])),

        other => panic!("no Rust counterpart for {other}"),
    }
}

/// The golden field as the port can give it: half a surrogate pair becomes
/// U+FFFD.
fn as_rust(field: &str) -> String {
    let mut out = String::new();
    let mut rest = field;
    while let Some(at) = rest.find("\\u{D") {
        let close = rest[at..].find('}').map(|close| close + at);
        let code = close.and_then(|close| u32::from_str_radix(&rest[at + 3..close], 16).ok());
        match (close, code) {
            (Some(close), Some(code))
                if (0xD800..=0xDFFF).contains(&code) && !rest[..at].ends_with('\\') =>
            {
                out.push_str(&rest[..at]);
                out.push('\u{FFFD}');
                rest = &rest[close + 1..];
            }
            _ => {
                out.push_str(&rest[..at + 3]);
                rest = &rest[at + 3..];
            }
        }
    }
    out.push_str(rest);
    unescape(&out)
}

fn same_number(golden: &str, actual: f64) -> bool {
    let wanted: f64 = match golden {
        "nan" | "-nan" => f64::NAN,
        other => double(other),
    };
    (wanted.is_nan() && actual.is_nan()) || wanted == actual
}

#[test]
fn every_answer_is_the_originals() {
    replay(GOLDEN, 700);
}

/// Random (seeded) run sheet start times, live run sheet states and picks, and
/// relay check-in decisions, from `oracle/sheets/gen_cases.py` (item 176).
#[test]
fn random_run_sheet_and_check_in_answers_are_the_originals() {
    replay(include_str!("golden/common_rules_sheets_random.txt"), 400);
}

pub(crate) fn replay(golden: &str, at_least: usize) {
    let mut checked = 0;
    let mut failures = Vec::new();

    for (number, line) in golden.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let arrow = fields
            .iter()
            .position(|&f| f == "=>")
            .expect("every case has an answer");
        let name = fields[0];
        let args: Vec<String> = fields[1..arrow].iter().map(|f| unescape(f)).collect();
        let mut wanted: Vec<String> = fields[arrow + 1..].iter().map(|f| as_rust(f)).collect();
        if let Some(windows) = on_windows(name, &args) {
            wanted = vec![windows.to_string()];
        } else if let Some(same) = as_windows_reads(name, &args) {
            let Answer::Text(windows) = run(name, &same) else {
                unreachable!("path rules answer with text")
            };
            wanted = windows;
        }

        let reason = deliberate(name, &args);
        let ok = match run(name, &args) {
            Answer::Text(got) => {
                let ok = got == wanted;
                if let Some(reason) = reason {
                    assert!(
                        !ok,
                        "line {}: expected to differ ({reason}) but agrees",
                        number + 1
                    );
                    checked += 1;
                    continue;
                }
                if !ok {
                    failures.push(format!("line {}: {line}\n    got {got:?}", number + 1));
                }
                ok
            }
            Answer::Packed(xml) => {
                // Register the step's pictures, as packing it here would.
                undo_snapshot::without_pictures(&xml);
                let theirs = undo_snapshot::unpack(&hex(&wanted[0]));
                let ours = undo_snapshot::unpack(&undo_snapshot::pack(&xml));
                let ok = theirs == xml && ours == xml;
                if !ok {
                    failures.push(format!(
                        "line {}: {line}\n    the original's step unpacks to {theirs:?}, ours to {ours:?}",
                        number + 1
                    ));
                }
                ok
            }
            Answer::Numbers(rest, value) => {
                // Doubles first for starts (the total), last for the others.
                let (number_field, text_fields): (&String, Vec<String>) =
                    if name == "runsheet.starts" {
                        (&wanted[0], wanted[1..].to_vec())
                    } else {
                        (wanted.last().unwrap(), wanted[..wanted.len() - 1].to_vec())
                    };
                let ok = same_number(number_field, value.0) && rest == text_fields;
                if !ok {
                    failures.push(format!(
                        "line {}: {line}\n    got {rest:?} and {}",
                        number + 1,
                        value.0
                    ));
                }
                ok
            }
        };
        let _ = ok;
        checked += 1;
    }

    assert!(
        checked > at_least,
        "the golden file holds the cases ({checked})"
    );
    assert!(
        failures.is_empty(),
        "{} of {checked} answers differ from the original:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The golden file comes from Qt on Linux, where `\\` and a drive prefix are
/// ordinary file-name characters. On Windows - where the C++ client actually
/// runs - QFileInfo treats `\\` as a separator and `X:` as a drive, so its
/// answers for these paths differ, and the port (qt::file_name) follows the
/// platform it runs on, as Qt does. These are Qt-on-Windows' answers.
///
/// For the random cases [`as_windows_reads`] gives the path in the spelling
/// that Linux and Windows read alike.
fn on_windows(name: &str, args: &[String]) -> Option<&'static str> {
    if !cfg!(windows) {
        return None;
    }
    match (name, args.first().map(String::as_str)) {
        ("versions.versionName", Some("C:\\x\\y.xml")) => Some("y 2026-11-16 143205.xml"),
        ("autosave.stemFor", Some("..\\..\\evil.xml")) => Some("evil"),
        ("autosave.stemFor", Some("a:b:c.xml")) => Some("b_c"),
        ("autosave.stemFor", Some("C:Tonight.xml")) => Some("Tonight"),
        _ => None,
    }
}

/// On Windows, the arguments with the path (the first) spelled so that both
/// systems read it as QFileInfo on Windows does: `/` for `\\`, and no drive in
/// front of a bare name. `None` when it is spelled so already, and the golden
/// answer holds. (`versions.folderFor` only adds to the path as given.)
fn as_windows_reads(name: &str, args: &[String]) -> Option<Vec<String>> {
    if !cfg!(windows)
        || name == "versions.folderFor"
        || !(name.starts_with("versions.") || name == "autosave.stemFor")
    {
        return None;
    }
    let mut path = args.first()?.replace('\\', "/");
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && !path.contains('/')
    {
        path = path[2..].to_string();
    }
    (path != args[0]).then(|| {
        let mut same = args.to_vec();
        same[0] = path;
        same
    })
}
