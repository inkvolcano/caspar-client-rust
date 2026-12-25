//! The record of past runs: one JSON line per run on main and per nightly
//! run, kept in `history.jsonl` on the `perf-history` branch.

use std::fmt::Write as _;
use std::path::Path;

use crate::gates::{fmt, GATES};
use crate::results::Results;

/// Reads a history file. Blank lines are skipped; a line that does not
/// parse is an error, with its number.
pub fn read(path: &Path) -> Result<Vec<Results>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Parses the lines of a history file.
pub fn parse(text: &str) -> Result<Vec<Results>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(n, line)| {
            serde_json::from_str(line)
                .map_err(|e| e.to_string())
                .and_then(|v| Results::from_json(&v))
                .map_err(|e| format!("line {}: {e}", n + 1))
        })
        .collect()
}

/// One line for the history file.
pub fn line(results: &Results) -> String {
    results.to_json().to_string()
}

/// The last `count` runs with `label`, pooled: what a nightly run is
/// compared with.
pub fn baseline(runs: &[Results], label: &str, count: usize) -> Option<Results> {
    let mut picked: Vec<Results> = runs
        .iter()
        .rev()
        .filter(|r| r.label == label)
        .take(count)
        .cloned()
        .collect();
    if picked.is_empty() {
        return None;
    }
    picked.reverse();
    let mut pooled = Results::pool(&picked);
    pooled.commit = format!("last {} {label} runs", picked.len());
    Some(pooled)
}

/// The commit of the oldest run [`baseline`] pools: the build to measure
/// again when a run fails against that baseline, so that a slowdown spread
/// over those runs still shows.
pub fn oldest_commit<'a>(runs: &'a [Results], label: &str, count: usize) -> Option<&'a str> {
    runs.iter()
        .rev()
        .filter(|r| r.label == label)
        .take(count)
        .last()
        .map(|r| r.commit.as_str())
}

/// A Markdown table of the last `count` runs, newest first.
pub fn render(runs: &[Results], count: usize) -> String {
    let mut out = String::from("# Performance history\n\n");
    let _ = writeln!(
        out,
        "Written by `perf-gates history` on every push to main and every nightly run \
         (`.github/workflows/perf.yml`). Medians; see `docs/performance-gates.md`.\n"
    );
    let _ = write!(out, "| When (UTC) | Run | Commit |");
    for g in GATES {
        let _ = write!(out, " `{}` |", g.metric);
    }
    let _ = write!(out, "\n|---|---|---|");
    for _ in GATES {
        out.push_str("---:|");
    }
    out.push('\n');
    for run in runs.iter().rev().take(count) {
        let _ = write!(
            out,
            "| {} | {} | {} |",
            utc(run.when),
            run.label,
            run.commit
        );
        for g in GATES {
            let _ = write!(out, " {} |", run.value(g.metric).map_or("-".into(), fmt));
        }
        out.push('\n');
    }
    out
}

/// `YYYY-MM-DD HH:MM` for seconds since 1970 (UTC, proleptic Gregorian).
pub fn utc(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rem = seconds % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(label: &str, when: u64, value: f64) -> Results {
        let mut r = Results {
            commit: format!("c{when}"),
            label: label.into(),
            when,
            ..Results::default()
        };
        r.add("rundown_open_2000_ms", [value]);
        r
    }

    #[test]
    fn dates() {
        assert_eq!(utc(0), "1970-01-01 00:00");
        assert_eq!(utc(1_765_354_380), "2025-12-10 08:13");
        assert_eq!(utc(951_782_400), "2000-02-29 00:00");
    }

    #[test]
    fn lines_round_trip_and_baseline() {
        let runs = vec![
            run("main", 1, 10.0),
            run("nightly", 2, 20.0),
            run("nightly", 3, 22.0),
            run("main", 4, 11.0),
            run("nightly", 5, 30.0),
        ];
        let text: String = runs.iter().map(|r| line(r) + "\n\n").collect();
        let back = parse(&text).unwrap();
        assert_eq!(back, runs);

        let base = baseline(&back, "nightly", 2).unwrap();
        assert_eq!(base.value("rundown_open_2000_ms"), Some(26.0));
        assert_eq!(base.commit, "last 2 nightly runs");
        assert!(baseline(&back, "pr", 5).is_none());
        assert_eq!(oldest_commit(&back, "nightly", 2), Some("c3"));
        assert_eq!(oldest_commit(&back, "main", 5), Some("c1"));
        assert_eq!(oldest_commit(&back, "pr", 5), None);

        let table = render(&back, 2);
        let rows: Vec<&str> = table.lines().filter(|l| l.starts_with("| 19")).collect();
        assert_eq!(rows.len(), 2);
        assert!(
            rows[0].contains("| nightly | c5 |"),
            "newest first: {}",
            rows[0]
        );
    }

    #[test]
    fn bad_line_is_named() {
        let err = parse("{\"schema\":1,\"metrics\":{}}\nnot json\n").unwrap_err();
        assert!(err.starts_with("line 2:"), "{err}");
    }
}
