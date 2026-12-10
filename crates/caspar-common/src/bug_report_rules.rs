//! `Common/BugReportRules.h`: what a bug report contains and what it must
//! never contain.
//!
//! Help > Collect a Bug Report gathers the log, a copy of the database, the
//! Windows crash record, the newest WER report and a page about the build. The
//! database holds the relay, push and update tokens and every Sheets API key,
//! so the copy is redacted before it is written anywhere an operator will zip
//! and email.

use chrono::{Duration, NaiveDate, NaiveDateTime};

fn lower(text: &str) -> String {
    text.to_lowercase()
}

/// `QString::startsWith(prefix, Qt::CaseInsensitive)`.
fn starts_with_ci(text: &str, prefix: &str) -> bool {
    let mut chars = text.chars().flat_map(char::to_lowercase);
    prefix
        .chars()
        .flat_map(char::to_lowercase)
        .all(|p| chars.next() == Some(p))
}

/// `QString::endsWith(suffix, Qt::CaseInsensitive)`.
fn ends_with_ci(text: &str, suffix: &str) -> bool {
    let mut chars = text.chars().rev().flat_map(char::to_lowercase);
    suffix
        .chars()
        .rev()
        .flat_map(char::to_lowercase)
        .all(|p| chars.next() == Some(p))
}

/// `BugReportRules::isSecretSetting`: matched on the name, the way the
/// redaction SQL matches, so the two cannot disagree. "Key" alone is not
/// enough (HotkeyPreview is a keyboard shortcut), so it is ApiKey.
pub fn is_secret_setting(name: &str) -> bool {
    let lower = lower(name);
    ["token", "apikey", "password", "secret"]
        .iter()
        .any(|word| lower.contains(word))
}

/// `BugReportRules::redactionStatements`: run on the copy, never on the live
/// database.
pub fn redaction_statements() -> Vec<&'static str> {
    vec![
        "UPDATE Configuration SET Value = '<redacted>' WHERE Name LIKE '%Token%' \
         OR Name LIKE '%ApiKey%' OR Name LIKE '%Password%' OR Name LIKE '%Secret%'",
        "UPDATE Device SET Username = '', Password = ''",
    ]
}

/// `BugReportRules::logFileNames`: today's log and yesterday's, since a crash
/// just after midnight is in the one that closed a minute ago.
pub fn log_file_names(today: NaiveDate) -> [String; 2] {
    [
        format!("Client_{}.log", today.format("%Y-%m-%d")),
        format!(
            "Client_{}.log",
            (today - Duration::days(1)).format("%Y-%m-%d")
        ),
    ]
}

/// `BugReportRules::reportFolderName`.
pub fn report_folder_name(when: NaiveDateTime) -> String {
    format!("casparcg-bugreport-{}", when.format("%Y%m%d-%H%M"))
}

/// `BugReportRules::isClientCrashFolder`: the folders Windows Error Reporting
/// keeps for this client.
pub fn is_client_crash_folder(folder_name: &str) -> bool {
    starts_with_ci(folder_name, "AppCrash_casparcg-client")
}

/// `BugReportRules::isClientEvent`: whether one wevtutil event block is about
/// this client.
pub fn is_client_event(event_text: &str) -> bool {
    lower(event_text).contains("casparcg")
}

/// `BugReportRules::isClientDump`: `casparcg-client.exe.14952.dmp`.
pub fn is_client_dump(file_name: &str) -> bool {
    starts_with_ci(file_name, "casparcg-client.exe.") && ends_with_ci(file_name, ".dmp")
}

/// `BugReportRules::DumpFile`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DumpFile {
    /// Name.
    pub name: String,
    /// Size.
    pub size: i64,
    /// `None` is an invalid `QDateTime`.
    pub modified: Option<NaiveDateTime>,
}

/// Dumps kept.
pub const DUMPS_KEPT: usize = 3;
/// Dump max days.
pub const DUMP_MAX_DAYS: i64 = 14;
/// Dump max bytes.
pub const DUMP_MAX_BYTES: i64 = 300 * 1024 * 1024;

/// `BugReportRules::chooseDumps`: the client's dumps from the last two weeks,
/// newest first, at most three, none over 300 MB. The rest are named in
/// `skipped` with the reason.
///
/// Files with the same time keep their order (the original's `std::sort` left
/// that unspecified); an invalid time sorts last, as Qt orders it first.
pub fn choose_dumps(
    mut files: Vec<DumpFile>,
    now: NaiveDateTime,
    mut skipped: Option<&mut Vec<String>>,
) -> Vec<DumpFile> {
    files.sort_by_key(|f| std::cmp::Reverse(f.modified));

    let mut chosen = Vec::new();
    for file in files {
        if !is_client_dump(&file.name) {
            continue;
        }
        if let Some(modified) = file.modified {
            if (now.date() - modified.date()).num_days() > DUMP_MAX_DAYS {
                continue;
            }
        }
        if file.size > DUMP_MAX_BYTES {
            if let Some(skipped) = skipped.as_deref_mut() {
                skipped.push(format!(
                    "{} ({} MB, too big to send)",
                    file.name,
                    file.size / (1024 * 1024)
                ));
            }
            continue;
        }
        if chosen.len() >= DUMPS_KEPT {
            if let Some(skipped) = skipped.as_deref_mut() {
                skipped.push(format!(
                    "{} (older; the newest {} are in)",
                    file.name, DUMPS_KEPT
                ));
            }
            continue;
        }
        chosen.push(file);
    }
    chosen
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-bugreport.cpp`.

    use super::*;

    #[test]
    fn secrets() {
        for name in [
            "RelayToken",
            "RelayCheckInToken",
            "RelayPushToken",
            "UpdateToken",
            "TemplatePushToken",
            "SheetsApiKey",
            "NdiPassword",
            "RelaySecret",
        ] {
            assert!(is_secret_setting(name), "{name} is a secret");
        }
        for name in [
            "HotkeyPreview",
            "MeterPeakHold",
            "RelayUrl",
            "RelayPacks",
            "PreviewLegacyMode",
            "SheetsCacheUrl",
            "RundownRepository",
            "FontSize",
        ] {
            assert!(!is_secret_setting(name), "{name} is not");
        }

        let sql = redaction_statements();
        assert_eq!(sql.len(), 2, "two statements: settings and devices");
        assert!(
            sql[0].contains("Configuration") && sql[0].contains("<redacted>"),
            "settings are overwritten, not deleted"
        );
        for word in ["%Token%", "%ApiKey%", "%Password%", "%Secret%"] {
            assert!(
                sql[0].contains(word),
                "the SQL matches {word}, the same as the rule"
            );
        }
        assert!(
            sql[1].contains("Device") && sql[1].contains("Password"),
            "device passwords are cleared"
        );
    }

    #[test]
    fn files_and_folders() {
        let date = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let logs = log_file_names(date(2026, 9, 15));
        assert_eq!(
            logs,
            ["Client_2026-09-15.log", "Client_2026-09-14.log"],
            "today's log and yesterday's"
        );
        assert_eq!(
            log_file_names(date(2026, 1, 1))[1],
            "Client_2025-12-31.log",
            "yesterday crosses the year"
        );
        assert_eq!(
            report_folder_name(date(2026, 9, 15).and_hms_opt(9, 5, 0).unwrap()),
            "casparcg-bugreport-20260915-0905",
            "the folder is named by the minute"
        );
        assert!(
            is_client_crash_folder("AppCrash_casparcg-client._61fc5d42"),
            "the client's WER folder is recognised"
        );
        assert!(
            !is_client_crash_folder("AppCrash_casparcg.exe_1234"),
            "the server's is not"
        );
        assert!(
            !is_client_crash_folder("Kernel_0_cab_1"),
            "nor anything else"
        );
        assert!(
            is_client_event("Faulting application name: casparcg-client.exe"),
            "a client fault is ours"
        );
        assert!(
            !is_client_event("Faulting application name: chrome.exe"),
            "another program's is not"
        );
    }

    #[test]
    fn crash_dumps() {
        assert!(
            is_client_dump("casparcg-client.exe.14952.dmp"),
            "the client's dump, as Windows names it"
        );
        assert!(
            !is_client_dump("casparcg.exe.1234.dmp")
                && !is_client_dump("casparcg-client.exe.14952.txt"),
            "not the server's, not another file"
        );

        let now = NaiveDate::from_ymd_opt(2026, 11, 16)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let dump = |name: &str, megabytes: i64, when: NaiveDateTime| DumpFile {
            name: name.to_string(),
            size: megabytes * 1024 * 1024,
            modified: Some(when),
        };
        let dumps = vec![
            dump("casparcg-client.exe.1.dmp", 40, now - Duration::days(1)),
            dump(
                "casparcg-client.exe.2.dmp",
                40,
                now - Duration::seconds(3600),
            ),
            dump(
                "casparcg-client.exe.3.dmp",
                900,
                now - Duration::seconds(60),
            ),
            dump("casparcg-client.exe.4.dmp", 40, now - Duration::days(2)),
            dump("casparcg-client.exe.5.dmp", 40, now - Duration::days(3)),
            dump("casparcg-client.exe.6.dmp", 40, now - Duration::days(30)),
            dump("chrome.exe.7.dmp", 1, now),
        ];
        let mut skipped = Vec::new();
        let chosen = choose_dumps(dumps, now, Some(&mut skipped));
        let names: Vec<&str> = chosen.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "casparcg-client.exe.2.dmp",
                "casparcg-client.exe.1.dmp",
                "casparcg-client.exe.4.dmp"
            ],
            "the newest three that are small enough, newest first"
        );
        assert!(
            skipped.len() == 2 && skipped[0].starts_with("casparcg-client.exe.3.dmp (900 MB"),
            "a dump too big to send is named, not taken: {}",
            skipped.join(" | ")
        );
        assert!(
            !names.contains(&"casparcg-client.exe.6.dmp") && !skipped.join(" ").contains(".6."),
            "a dump older than two weeks is left out"
        );
    }
}
