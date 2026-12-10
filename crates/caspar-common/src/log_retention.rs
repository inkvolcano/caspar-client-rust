//! `Common/LogRetention.h`: which of the client's own daily log files are old
//! enough to delete.
//!
//! The client writes one file a day, `Client_yyyy-MM-dd.log`, and keeps 30
//! days. Only a name that is exactly that pattern, with a real date in it, is
//! ever returned; anything else in the folder is left alone, and so is a file
//! dated in the future.

use chrono::{Datelike, Duration, NaiveDate};
use regex::Regex;
use std::sync::OnceLock;

/// Keep days.
pub const KEEP_DAYS: i32 = 30;

/// `LogRetention::dateOf`: the date in a client log file name, or `None` if
/// the name is not one.
pub fn date_of(file_name: &str) -> Option<NaiveDate> {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern =
        PATTERN.get_or_init(|| Regex::new(r"^Client_([0-9]{4}-[0-9]{2}-[0-9]{2})\.log$").unwrap());
    let captures = pattern.captures(file_name)?;
    parse_yyyy_mm_dd(&captures[1])
}

/// `QDate::fromString(text, "yyyy-MM-dd")`: ASCII digits, a real date, and no
/// year 0 (which `QDate` does not have).
pub(crate) fn parse_yyyy_mm_dd(text: &str) -> Option<NaiveDate> {
    if text.len() != 10 || !text.is_ascii() {
        return None;
    }
    let date = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    (date.year() != 0).then_some(date)
}

/// `LogRetention::expired`: the names to delete, client logs dated more than
/// `keep_days` before `today`. A file from exactly `keep_days` ago is kept;
/// no `today` or a keep of 0 or less deletes nothing.
pub fn expired<S: AsRef<str>>(
    file_names: &[S],
    today: Option<NaiveDate>,
    keep_days: i32,
) -> Vec<String> {
    let Some(today) = today else {
        return Vec::new();
    };
    if keep_days <= 0 {
        return Vec::new();
    }
    let oldest_kept = today - Duration::days(keep_days as i64);
    file_names
        .iter()
        .map(AsRef::as_ref)
        .filter(|name| date_of(name).is_some_and(|date| date < oldest_kept))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-logretention.cpp`.

    use super::*;

    #[test]
    fn log_retention() {
        let today = NaiveDate::from_ymd_opt(2026, 9, 16).unwrap();
        assert_eq!(
            date_of("Client_2026-09-16.log"),
            Some(today),
            "a client log name gives its date"
        );
        assert!(
            date_of("Client_2026-13-40.log").is_none(),
            "a name with an impossible date is not a log"
        );
        assert!(
            date_of("client_2026-09-16.log").is_none(),
            "nor is a different case"
        );
        assert!(
            date_of("Client_2026-09-16.log.bak").is_none(),
            "nor a renamed copy"
        );
        assert!(
            date_of("Server_2026-09-16.log").is_none(),
            "nor another program's log"
        );

        let folder = [
            "Client_2026-09-16.log",     // today
            "Client_2026-08-17.log",     // exactly 30 days ago: kept
            "Client_2026-08-16.log",     // 31 days ago: deleted
            "Client_2025-01-01.log",     // long ago: deleted
            "Client_2026-10-01.log",     // in the future: kept
            "Client_2025-01-01.log.txt", // not the pattern: kept
            "notes.txt",
            "Client_2025-02-30.log", // not a real date: kept
        ];
        let old = expired(&folder, Some(today), KEEP_DAYS);
        assert_eq!(old.len(), 2, "two files are old enough: {}", old.join(", "));
        assert!(
            old.contains(&"Client_2026-08-16.log".to_string())
                && old.contains(&"Client_2025-01-01.log".to_string()),
            "the 31-day-old and the year-old one"
        );
        assert!(
            !old.contains(&"Client_2026-08-17.log".to_string()),
            "the file from exactly 30 days ago is kept"
        );
        assert!(
            !old.contains(&"Client_2026-10-01.log".to_string()),
            "a file dated in the future is kept"
        );
        assert!(
            !old.iter().any(|n| n == "notes.txt"
                || n == "Client_2025-01-01.log.txt"
                || n == "Client_2025-02-30.log"),
            "nothing that is not a client log is ever returned"
        );
        assert!(
            expired(&folder, None, KEEP_DAYS).is_empty(),
            "without a valid today nothing is deleted"
        );
        assert!(
            expired(&folder, Some(today), 0).is_empty(),
            "and a keep of 0 days deletes nothing rather than everything"
        );
    }
}
