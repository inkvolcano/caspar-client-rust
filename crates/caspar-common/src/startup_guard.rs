//! `Common/StartupGuard.h`: did the last start finish, and did the last
//! session close normally?
//!
//! Two marker files in the client's data folder:
//!
//! - `starting.marker`, written before the window is built and removed once it
//!   has been on screen a few seconds;
//! - `running.marker`, written then and removed when the client closes
//!   normally.
//!
//! A `starting.marker` still there at the next start means the last start
//! never finished, and a safe start is offered. A `running.marker` still there
//! means the client did not close normally. Each holds the process id that
//! wrote it; a marker whose process is still running belongs to another copy of
//! the client open now and is left alone.
//!
//! Times are local wall-clock times, as the original's `QDateTime` is.

use chrono::NaiveDateTime;

/// File name of the marker written while the client starts.
pub fn starting_name() -> &'static str {
    "starting.marker"
}

/// File name of the marker written once it is running.
pub fn running_name() -> &'static str {
    "running.marker"
}

/// `StartupGuard::Marker`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marker {
    /// Whether the marker file exists.
    pub present: bool,
    /// Process id of the client that wrote it.
    pub pid: u32,
    /// When it was written.
    pub when: Option<NaiveDateTime>,
    /// Build of the client that wrote it.
    pub build: String,
}

/// `QDateTime::toString(Qt::ISODate)` for a local time: no fraction, no
/// offset; an invalid time is empty.
fn iso_date(when: Option<NaiveDateTime>) -> String {
    when.map(|w| w.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_default()
}

/// `QDateTime::fromString(text, Qt::ISODate)` for the local times
/// [`marker_text`] writes, with or without a fraction of a second.
fn parse_iso_date(text: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M"))
        .ok()
}

/// `StartupGuard::markerText`: what a marker file holds.
pub fn marker_text(pid: u32, when: Option<NaiveDateTime>, build: &str) -> String {
    format!("pid={pid}\nwhen={}\nbuild={build}\n", iso_date(when))
}

/// `StartupGuard::parseMarker`. A marker that cannot be read still counts as
/// there: a crash may have left it half written.
pub fn parse_marker(text: &str) -> Marker {
    let mut marker = Marker {
        present: true,
        ..Marker::default()
    };
    for line in text.split('\n').filter(|l| !l.is_empty()) {
        let Some(equals) = line.find('=') else {
            continue;
        };
        let key = line[..equals].trim();
        let value = line[equals + 1..].trim();
        match key {
            // QString::toUInt: 0 when it is not a number.
            "pid" => marker.pid = value.parse::<u32>().unwrap_or(0),
            "when" => marker.when = parse_iso_date(value),
            "build" => marker.build = value.to_string(),
            _ => {}
        }
    }
    marker
}

/// `StartupGuard::Last`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Last {
    /// Nothing to say.
    Clean,
    /// Offer a safe start.
    StartFailed,
    /// Say so; the bug report has the crash record.
    DidNotClose,
}

/// `StartupGuard::judge`. `alive` says whether a process id is still running
/// (another client open now).
pub fn judge(starting: &Marker, running: &Marker, alive: impl Fn(u32) -> bool) -> Last {
    let stale = |m: &Marker| m.present && !(m.pid != 0 && alive(m.pid));
    if stale(starting) {
        Last::StartFailed
    } else if stale(running) {
        Last::DidNotClose
    } else {
        Last::Clean
    }
}

/// `StartupGuard::safeStartSkips`: what a safe start leaves off, for the
/// question and the status bar.
pub fn safe_start_skips() -> Vec<&'static str> {
    vec![
        "the offer to recover auto-saved rundowns (they are kept for the next normal start)",
        "NDI",
        "the sheet cache server",
        "relay check-ins and template pulls",
        "the HTML template preview",
    ]
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-startupguard.cpp`.

    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn startup_guard() {
        let when = NaiveDate::from_ymd_opt(2026, 11, 16)
            .unwrap()
            .and_hms_opt(9, 54, 1);
        let parsed = parse_marker(&marker_text(14952, when, "293"));
        assert!(
            parsed.present && parsed.pid == 14952 && parsed.when == when && parsed.build == "293",
            "a marker reads back what was written"
        );
        assert_eq!(
            marker_text(14952, when, "293"),
            "pid=14952\nwhen=2026-11-16T09:54:01\nbuild=293\n"
        );

        let broken = parse_marker("pid=");
        assert!(
            broken.present && broken.pid == 0,
            "a half-written marker still counts as there"
        );

        let none = Marker::default();
        let alive = |pid: u32| pid == 7000;

        let starting = parse_marker(&marker_text(14952, when, "293"));
        let session = parse_marker(&marker_text(14952, when, "293"));
        assert_eq!(
            judge(&none, &none, alive),
            Last::Clean,
            "no markers: the last session closed normally"
        );
        assert_eq!(
            judge(&starting, &none, alive),
            Last::StartFailed,
            "a starting marker left behind: the last start did not finish"
        );
        assert_eq!(
            judge(&starting, &session, alive),
            Last::StartFailed,
            "both left: the start failing is what matters"
        );
        assert_eq!(
            judge(&none, &session, alive),
            Last::DidNotClose,
            "a running marker left behind: it did not close normally"
        );
        assert_eq!(
            judge(&broken, &none, alive),
            Last::StartFailed,
            "a half-written starting marker is a failed start"
        );

        let other = parse_marker(&marker_text(7000, when, "293"));
        assert_eq!(
            judge(&other, &none, alive),
            Last::Clean,
            "a starting marker of a client that is running now is not a crash"
        );
        assert_eq!(
            judge(&none, &other, alive),
            Last::Clean,
            "nor is its running marker"
        );

        assert!(
            safe_start_skips().len() == 5 && safe_start_skips().join(" ").contains("NDI"),
            "what a safe start leaves off is said"
        );
    }
}
