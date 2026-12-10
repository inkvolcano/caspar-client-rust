//! Stand-in for `caspar_common::bug_report_rules` (src/Common/BugReportRules.h),
//! which wave-1 item 3 ports. Reconciled with the common crate at merge.

use chrono::{Duration, NaiveDate, NaiveDateTime};

/// Whether a setting's value must stay out of a report: its name mentions a token, key or password.
pub fn is_secret_setting(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("token")
        || lower.contains("apikey")
        || lower.contains("password")
        || lower.contains("secret")
}

/// Run on the copy, never on the live database.
pub fn redaction_statements() -> Vec<&'static str> {
    vec![
        "UPDATE Configuration SET Value = '<redacted>' WHERE Name LIKE '%Token%' OR Name LIKE '%ApiKey%' OR Name LIKE '%Password%' OR Name LIKE '%Secret%'",
        "UPDATE Device SET Username = '', Password = ''",
    ]
}

/// The log files a report takes: today's and yesterday's.
pub fn log_file_names(today: NaiveDate) -> Vec<String> {
    vec![
        format!("Client_{}.log", today.format("%Y-%m-%d")),
        format!(
            "Client_{}.log",
            (today - Duration::days(1)).format("%Y-%m-%d")
        ),
    ]
}

/// The report folder's name for `when` (`casparcg-bugreport-YYYYMMDD-HHMM`).
pub fn report_folder_name(when: NaiveDateTime) -> String {
    format!("casparcg-bugreport-{}", when.format("%Y%m%d-%H%M"))
}

fn starts_with_ci(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

fn ends_with_ci(text: &str, suffix: &str) -> bool {
    text.len() >= suffix.len()
        && text
            .get(text.len() - suffix.len()..)
            .is_some_and(|p| p.eq_ignore_ascii_case(suffix))
}

/// Whether a Windows Error Reporting folder is the client's.
pub fn is_client_crash_folder(folder_name: &str) -> bool {
    starts_with_ci(folder_name, "AppCrash_casparcg-client")
}

/// Whether an event log entry mentions the client.
pub fn is_client_event(event_text: &str) -> bool {
    event_text.to_lowercase().contains("casparcg")
}

/// Whether a dump file is one of the client's (`casparcg-client.exe.*.dmp`).
pub fn is_client_dump(file_name: &str) -> bool {
    starts_with_ci(file_name, "casparcg-client.exe.") && ends_with_ci(file_name, ".dmp")
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// A crash dump found on disk.
pub struct DumpFile {
    /// The file name.
    pub name: String,
    /// Its size in bytes.
    pub size: i64,
    /// None is an invalid QDateTime.
    pub modified: Option<NaiveDateTime>,
}

/// At most this many dumps go into a report.
pub const DUMPS_KEPT: usize = 3;
/// Dumps older than this many days are left out.
pub const DUMP_MAX_DAYS: i64 = 14;
/// Dumps that would take the total past this many bytes are left out.
pub const DUMP_MAX_BYTES: i64 = 300 * 1024 * 1024;

/// `QDateTime::daysTo`: calendar days between the two dates.
fn days_to(from: NaiveDateTime, to: NaiveDateTime) -> i64 {
    (to.date() - from.date()).num_days()
}

/// The dumps a report takes, newest first, within the limits above; what is left out is named in `skipped`.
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
            if days_to(modified, now) > DUMP_MAX_DAYS {
                continue;
            }
        }
        if file.size > DUMP_MAX_BYTES {
            if let Some(list) = skipped.as_deref_mut() {
                list.push(format!(
                    "{} ({} MB, too big to send)",
                    file.name,
                    file.size / (1024 * 1024)
                ));
            }
            continue;
        }
        if chosen.len() >= DUMPS_KEPT {
            if let Some(list) = skipped.as_deref_mut() {
                list.push(format!(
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
