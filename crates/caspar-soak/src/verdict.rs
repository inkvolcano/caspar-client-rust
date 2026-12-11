//! Did anything grow? The samples of a run, minus the warm-up, are split into
//! quarters, and the last quarter is held against the first.
//!
//! Comparing quarters rather than the first and last sample keeps one noisy
//! reading (an allocator returning a page late, a blocking-pool thread that
//! has not idled out yet) from failing a run, while a steady leak still moves
//! the whole last quarter.

use std::fmt::Write as _;

use crate::metrics::ProcessReading;

/// Everything sampled at one moment. Counters are totals since the start.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sample {
    /// Seconds since the soak started.
    pub elapsed_s: f64,
    /// Memory, threads and handles.
    pub process: ProcessReading,
    /// AMCP round trip of the probes answered since the last sample:
    /// 50th, 99th percentile and largest, ms.
    pub latency_ms: Option<(f64, f64, f64)>,
    /// AMCP probes sent.
    pub probes_sent: u64,
    /// AMCP probes answered.
    pub probes_answered: u64,
    /// Times the looping groups went round.
    pub loops: u64,
    /// OSC messages the client's subscriptions were handed.
    pub osc_messages: u64,
    /// GPI pulses that reached the rundown.
    pub gpi_pulses: u64,
    /// Library refreshes that came back with a media list.
    pub library_refreshes: u64,
    /// AMCP commands the client wrote.
    pub amcp_commands: u64,
    /// Frames the stand-in frame loop ran.
    pub frames: u64,
    /// Of those, frames over the frame watchdog's budget (50 ms).
    pub long_frames: u64,
    /// The longest frame since the sample before, ms.
    pub worst_frame_ms: f64,
    /// Bytes in the client's log folder (`Client_<day>.log`), when the soak
    /// installed the client's logger.
    pub log_bytes: Option<u64>,
}

impl Sample {
    /// The first line of the `--csv` file.
    pub const CSV_HEADER: &'static str = "elapsed_s,rss_kib,threads,handles,latency_p50_ms,latency_p99_ms,latency_max_ms,probes_sent,probes_answered,loops,osc_messages,gpi_pulses,library_refreshes,amcp_commands,frames,long_frames,worst_frame_ms,log_bytes";

    /// The sample as a line of the `--csv` file, in [`Sample::CSV_HEADER`]'s
    /// order. A value that could not be read is left empty.
    pub fn csv_row(&self) -> String {
        let opt = |v: Option<u64>| v.map(|v| v.to_string()).unwrap_or_default();
        let (p50, p99, max) = match self.latency_ms {
            Some((a, b, c)) => (format!("{a:.3}"), format!("{b:.3}"), format!("{c:.3}")),
            None => Default::default(),
        };
        format!(
            "{:.1},{},{},{},{p50},{p99},{max},{},{},{},{},{},{},{},{},{},{:.3},{}",
            self.elapsed_s,
            opt(self.process.rss_kib),
            opt(self.process.threads),
            opt(self.process.handles),
            self.probes_sent,
            self.probes_answered,
            self.loops,
            self.osc_messages,
            self.gpi_pulses,
            self.library_refreshes,
            self.amcp_commands,
            self.frames,
            self.long_frames,
            self.worst_frame_ms,
            opt(self.log_bytes),
        )
    }
}

/// How much growth is allowed.
#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    /// Samples before this many seconds are left out: caches filling, the
    /// first library refresh, the allocator finding its size.
    pub warmup_s: f64,
    /// Resident memory may grow this much (KiB, last quarter's median over
    /// the first's) whatever the trend.
    pub rss_growth_kib: f64,
    /// ... and a steady climb steeper than this (KiB per hour) fails once the
    /// growth is past `rss_noise_kib`.
    pub rss_slope_kib_per_hour: f64,
    /// Growth (KiB) below which a climb counts as noise.
    pub rss_noise_kib: f64,
    /// Threads the last quarter's most may be over the first's.
    pub extra_threads: u64,
    /// Open handles the last quarter's most may be over the first's.
    pub extra_handles: u64,
    /// The last quarter's typical p99 may be this many times the first's...
    pub latency_factor: f64,
    /// ... or this many ms over it, whichever is more.
    pub latency_slack_ms: f64,
    /// No probe may ever take longer.
    pub latency_ceiling_ms: f64,
    /// Share of probes that must be answered.
    pub probes_answered: f64,
    /// Growth checks need at least this many samples after the warm-up.
    pub min_samples: usize,
    /// Share of frames after the warm-up that may go over the frame
    /// watchdog's budget (a busy CI machine preempts the odd one)...
    pub long_frame_share: f64,
    /// ... and no frame may take longer than this, ms.
    pub frame_ceiling_ms: f64,
    /// The log may write this many times more bytes per AMCP command late
    /// in the run than early: it grows with what the client does, not on
    /// its own.
    pub log_per_command_factor: f64,
    /// The log written in 24 hours at the run's rate may not be larger
    /// (MiB). The soak's traffic is far denser than a show's.
    pub log_mib_per_day: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            warmup_s: 300.0,
            rss_growth_kib: 16.0 * 1024.0,
            rss_slope_kib_per_hour: 4.0 * 1024.0,
            rss_noise_kib: 2.0 * 1024.0,
            extra_threads: 2,
            extra_handles: 4,
            latency_factor: 2.0,
            latency_slack_ms: 5.0,
            latency_ceiling_ms: 1000.0,
            probes_answered: 0.99,
            min_samples: 8,
            long_frame_share: 0.001,
            frame_ceiling_ms: 250.0,
            log_per_command_factor: 1.5,
            log_mib_per_day: 4096.0,
        }
    }
}

/// How one check came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Within its limits.
    Pass,
    /// Over its limits: the soak fails.
    Fail,
    /// Not enough data, or not measurable on this system.
    Skipped,
}

/// One line of the verdict.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    /// What was checked, such as "Threads".
    pub name: &'static str,
    /// How it came out.
    pub outcome: Outcome,
    /// The numbers behind it, for the report.
    pub detail: String,
}

/// Every check of a run.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    /// The checks in the order they are reported.
    pub checks: Vec<Check>,
}

impl Verdict {
    /// Whether no check failed (skipped ones do not count).
    pub fn passed(&self) -> bool {
        self.checks.iter().all(|c| c.outcome != Outcome::Fail)
    }

    /// A Markdown table, for the terminal and the CI job summary.
    pub fn markdown(&self) -> String {
        let mut out = String::from("| Check | Result | Detail |\n|---|---|---|\n");
        for check in &self.checks {
            let result = match check.outcome {
                Outcome::Pass => "pass",
                Outcome::Fail => "**FAIL**",
                Outcome::Skipped => "skipped",
            };
            let _ = writeln!(out, "| {} | {result} | {} |", check.name, check.detail);
        }
        out
    }
}

pub(crate) fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.len().is_multiple_of(2) {
        (values[mid - 1] + values[mid]) / 2.0
    } else {
        values[mid]
    }
}

/// Least-squares slope of `y` over `x`.
pub(crate) fn slope(points: &[(f64, f64)]) -> f64 {
    let n = points.len() as f64;
    let mean_x = points.iter().map(|p| p.0).sum::<f64>() / n;
    let mean_y = points.iter().map(|p| p.1).sum::<f64>() / n;
    let (mut num, mut den) = (0.0, 0.0);
    for &(x, y) in points {
        num += (x - mean_x) * (y - mean_y);
        den += (x - mean_x) * (x - mean_x);
    }
    if den == 0.0 {
        0.0
    } else {
        num / den
    }
}

pub(crate) fn check(name: &'static str, ok: bool, detail: String) -> Check {
    Check {
        name,
        outcome: if ok { Outcome::Pass } else { Outcome::Fail },
        detail,
    }
}

pub(crate) fn skipped(name: &'static str, detail: &str) -> Check {
    Check {
        name,
        outcome: Outcome::Skipped,
        detail: detail.to_string(),
    }
}

/// Judge a run.
pub fn judge(samples: &[Sample], limits: &Limits) -> Verdict {
    let steady: Vec<&Sample> = samples
        .iter()
        .filter(|s| s.elapsed_s >= limits.warmup_s)
        .collect();
    let mut checks = Vec::new();
    let short = steady.len() < limits.min_samples;
    let quarter = (steady.len() / 4).max(1);
    let (first, last) = if steady.is_empty() {
        (&[][..], &[][..])
    } else {
        (&steady[..quarter], &steady[steady.len() - quarter..])
    };
    let too_short = format!(
        "{} samples after the warm-up, {} needed",
        steady.len(),
        limits.min_samples
    );

    // -- Memory -------------------------------------------------------------
    let rss: Vec<(f64, f64)> = steady
        .iter()
        .filter_map(|s| Some((s.elapsed_s, s.process.rss_kib? as f64)))
        .collect();
    if short {
        checks.push(skipped("Memory (RSS)", &too_short));
    } else if rss.len() != steady.len() {
        checks.push(skipped("Memory (RSS)", "not measurable on this system"));
    } else {
        let mut a: Vec<f64> = rss[..quarter].iter().map(|p| p.1).collect();
        let mut b: Vec<f64> = rss[rss.len() - quarter..].iter().map(|p| p.1).collect();
        let (a, b) = (median(&mut a), median(&mut b));
        let growth = b - a;
        let per_hour = slope(&rss) * 3600.0;
        let ok = growth <= limits.rss_growth_kib
            && !(per_hour > limits.rss_slope_kib_per_hour && growth > limits.rss_noise_kib);
        checks.push(check(
            "Memory (RSS)",
            ok,
            format!(
                "{:.1} MiB -> {:.1} MiB ({:+.0} KiB), trend {:+.0} KiB/h; allowed {:.0} KiB, or {:.0} KiB/h past {:.0} KiB",
                a / 1024.0,
                b / 1024.0,
                growth,
                per_hour,
                limits.rss_growth_kib,
                limits.rss_slope_kib_per_hour,
                limits.rss_noise_kib
            ),
        ));
    }

    // -- Threads and handles ------------------------------------------------
    let mut count_check = |name: &'static str, get: fn(&Sample) -> Option<u64>, extra: u64| {
        if short {
            checks.push(skipped(name, &too_short));
            return;
        }
        let max = |part: &[&Sample]| part.iter().filter_map(|s| get(s)).max();
        match (max(first), max(last)) {
            (Some(a), Some(b)) => checks.push(check(
                name,
                b <= a + extra,
                format!("at most {a} early, {b} late; allowed {extra} more"),
            )),
            _ => checks.push(skipped(name, "not measurable on this system")),
        }
    };
    count_check("Threads", |s| s.process.threads, limits.extra_threads);
    count_check("Handles", |s| s.process.handles, limits.extra_handles);

    // -- AMCP latency -------------------------------------------------------
    if short {
        checks.push(skipped("AMCP latency", &too_short));
    } else {
        let p99 = |part: &[&Sample]| {
            let mut v: Vec<f64> = part
                .iter()
                .filter_map(|s| s.latency_ms.map(|l| l.1))
                .collect();
            (!v.is_empty()).then(|| median(&mut v))
        };
        match (p99(first), p99(last)) {
            (Some(a), Some(b)) => {
                let allowed = (a * limits.latency_factor).max(a + limits.latency_slack_ms);
                checks.push(check(
                    "AMCP latency",
                    b <= allowed,
                    format!("typical p99 {a:.2} ms early, {b:.2} ms late; allowed {allowed:.2} ms"),
                ));
            }
            _ => checks.push(check(
                "AMCP latency",
                false,
                "no probe was answered".to_string(),
            )),
        }
    }
    let worst = steady
        .iter()
        .filter_map(|s| s.latency_ms.map(|l| l.2))
        .fold(None, |acc: Option<f64>, v| {
            Some(acc.map_or(v, |a| a.max(v)))
        });
    if let Some(worst) = worst {
        checks.push(check(
            "AMCP worst case",
            worst <= limits.latency_ceiling_ms,
            format!(
                "slowest probe {worst:.2} ms; allowed {:.0} ms",
                limits.latency_ceiling_ms
            ),
        ));
    }
    if let (Some(a), Some(b)) = (steady.first(), steady.last()) {
        let sent = b.probes_sent.saturating_sub(a.probes_sent);
        let answered = b.probes_answered.saturating_sub(a.probes_answered);
        if sent > 0 {
            let share = answered as f64 / sent as f64;
            checks.push(check(
                "AMCP answers",
                share >= limits.probes_answered,
                format!(
                    "{answered} of {sent} probes answered; {:.0}% needed",
                    limits.probes_answered * 100.0
                ),
            ));
        }
    }

    // -- The log file -------------------------------------------------------
    // C++ writes every AMCP command and reply and every OSC control message
    // as a qDebug line, and deletes nothing until the day's file is 30 days
    // old: a day's file is as big as the day was busy.
    let logged: Vec<(f64, u64, u64)> = steady
        .iter()
        .filter_map(|s| Some((s.elapsed_s, s.log_bytes?, s.amcp_commands)))
        .collect();
    if short {
        checks.push(skipped("Log growth", &too_short));
    } else if logged.len() != steady.len() {
        checks.push(skipped("Log growth", "the client's log was not written"));
    } else {
        let per_command = |part: &[(f64, u64, u64)]| {
            let (a, b) = (part[0], part[part.len() - 1]);
            let commands = b.2.saturating_sub(a.2);
            (commands > 0).then(|| b.1.saturating_sub(a.1) as f64 / commands as f64)
        };
        let first_part = &logged[..(quarter + 1).min(logged.len())];
        let last_part = &logged[logged.len().saturating_sub(quarter + 1)..];
        let (a, b) = (logged[0], logged[logged.len() - 1]);
        let span = b.0 - a.0;
        let per_day = if span > 0.0 {
            b.1.saturating_sub(a.1) as f64 / span * 86_400.0 / (1024.0 * 1024.0)
        } else {
            0.0
        };
        match (per_command(first_part), per_command(last_part)) {
            (Some(early), Some(late)) => checks.push(check(
                "Log growth",
                late <= early * limits.log_per_command_factor && per_day <= limits.log_mib_per_day,
                format!(
                    "{early:.0} bytes per AMCP command early, {late:.0} late; {per_day:.0} MiB a day at this rate; allowed x{:.1}, {:.0} MiB",
                    limits.log_per_command_factor, limits.log_mib_per_day
                ),
            )),
            _ => checks.push(skipped("Log growth", "no AMCP commands to measure against")),
        }
    }

    // -- Frame watchdog -----------------------------------------------------
    if let (Some(a), Some(b)) = (steady.first(), steady.last()) {
        let frames = b.frames.saturating_sub(a.frames);
        let long = b.long_frames.saturating_sub(a.long_frames);
        let worst = steady
            .iter()
            .skip(1)
            .map(|s| s.worst_frame_ms)
            .fold(0.0, f64::max);
        if frames > 0 {
            let share = long as f64 / frames as f64;
            checks.push(check(
                "Frame watchdog",
                share <= limits.long_frame_share && worst <= limits.frame_ceiling_ms,
                format!(
                    "{long} of {frames} frames over the watchdog's budget (CASPARCG_FRAME_WATCHDOG_MS, 50 ms unless set), longest {worst:.1} ms; allowed {:.1}% and {:.0} ms",
                    limits.long_frame_share * 100.0,
                    limits.frame_ceiling_ms
                ),
            ));
        }
    }

    // -- Still running ------------------------------------------------------
    type Counter = fn(&Sample) -> u64;
    let activity: [(&'static str, Counter); 5] = [
        ("Rundown loops", |s| s.loops),
        ("OSC delivered", |s| s.osc_messages),
        ("GPI pulses", |s| s.gpi_pulses),
        ("Library refreshes", |s| s.library_refreshes),
        ("AMCP commands", |s| s.amcp_commands),
    ];
    for (name, get) in activity {
        if short {
            checks.push(skipped(name, &too_short));
            continue;
        }
        let rate = |part: &[&Sample]| {
            let (a, b) = (part[0], part[part.len() - 1]);
            let span = b.elapsed_s - a.elapsed_s;
            let count = get(b).saturating_sub(get(a)) as f64;
            (count, if span > 0.0 { count / span } else { 0.0 })
        };
        // A quarter of a single sample has no span: measure across the
        // boundary instead.
        let first_span: Vec<&Sample> = steady[..(quarter + 1).min(steady.len())].to_vec();
        let last_span: Vec<&Sample> = steady[steady.len().saturating_sub(quarter + 1)..].to_vec();
        let (early_count, early) = rate(&first_span);
        let (count, late) = rate(&last_span);
        let (total, overall) = rate(&steady);
        // Slowing down is judged only where there are enough events to tell
        // a rate from chance, and silence only where at least three were due.
        let slowed = early_count >= 10.0 && late < early * 0.5;
        let late_span = last_span[last_span.len() - 1].elapsed_s - last_span[0].elapsed_s;
        let silent = count == 0.0 && overall * late_span >= 3.0;
        checks.push(check(
            name,
            total > 0.0 && !slowed && !silent,
            format!("{early:.2}/s early, {late:.2}/s late; {count:.0} in the last quarter, {total:.0} in all"),
        ));
    }

    Verdict { checks }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(minutes: u64, rss: impl Fn(f64) -> u64, threads: impl Fn(f64) -> u64) -> Vec<Sample> {
        (0..=minutes * 6)
            .map(|n| {
                let t = n as f64 * 10.0;
                Sample {
                    elapsed_s: t,
                    process: ProcessReading {
                        rss_kib: Some(rss(t)),
                        threads: Some(threads(t)),
                        handles: Some(40),
                    },
                    latency_ms: Some((0.3, 0.9 + (n % 3) as f64 * 0.1, 1.5)),
                    probes_sent: n * 10,
                    probes_answered: n * 10,
                    loops: n,
                    osc_messages: n * 500,
                    gpi_pulses: n * 5,
                    library_refreshes: n / 3,
                    amcp_commands: n * 30,
                    frames: n * 600,
                    long_frames: 0,
                    worst_frame_ms: 2.0,
                    // About 110 bytes a line, a command and its reply each.
                    log_bytes: Some(n * 30 * 220 + n * 120),
                }
            })
            .collect()
    }

    fn outcome(verdict: &Verdict, name: &str) -> Outcome {
        verdict
            .checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no check {name}"))
            .outcome
    }

    #[test]
    fn a_flat_run_passes() {
        let samples = run(60, |t| 50_000 + (t as u64 % 7) * 300, |_| 14);
        let verdict = judge(&samples, &Limits::default());
        assert!(verdict.passed(), "{}", verdict.markdown());
        assert!(verdict.checks.iter().all(|c| c.outcome == Outcome::Pass));
    }

    #[test]
    fn a_slow_leak_fails_on_its_trend() {
        // 1.5 KiB a second: about 5 MiB an hour.
        let samples = run(60, |t| 50_000 + (t * 1.5) as u64, |_| 14);
        let verdict = judge(&samples, &Limits::default());
        assert_eq!(outcome(&verdict, "Memory (RSS)"), Outcome::Fail);
        assert!(!verdict.passed());
    }

    #[test]
    fn one_step_of_memory_after_warmup_is_not_a_leak() {
        let samples = run(60, |t| if t > 1800.0 { 51_500 } else { 50_000 }, |_| 14);
        let verdict = judge(&samples, &Limits::default());
        assert_eq!(outcome(&verdict, "Memory (RSS)"), Outcome::Pass);
    }

    #[test]
    fn threads_that_keep_coming_fail() {
        let samples = run(60, |_| 50_000, |t| 14 + (t / 600.0) as u64);
        let verdict = judge(&samples, &Limits::default());
        assert_eq!(outcome(&verdict, "Threads"), Outcome::Fail);
    }

    #[test]
    fn latency_that_climbs_fails() {
        let mut samples = run(60, |_| 50_000, |_| 14);
        let n = samples.len();
        for s in &mut samples[n * 3 / 4..] {
            s.latency_ms = Some((5.0, 12.0, 20.0));
        }
        let verdict = judge(&samples, &Limits::default());
        assert_eq!(outcome(&verdict, "AMCP latency"), Outcome::Fail);
        assert_eq!(outcome(&verdict, "AMCP worst case"), Outcome::Pass);
    }

    #[test]
    fn a_rundown_that_stops_looping_fails() {
        let mut samples = run(60, |_| 50_000, |_| 14);
        let n = samples.len();
        let stuck = samples[n * 2 / 3].loops;
        for s in &mut samples[n * 2 / 3..] {
            s.loops = stuck;
        }
        let verdict = judge(&samples, &Limits::default());
        assert_eq!(outcome(&verdict, "Rundown loops"), Outcome::Fail);
    }

    #[test]
    fn unanswered_probes_fail() {
        let mut samples = run(60, |_| 50_000, |_| 14);
        let last = samples.last_mut().unwrap();
        last.probes_answered -= 100;
        let verdict = judge(&samples, &Limits::default());
        assert_eq!(outcome(&verdict, "AMCP answers"), Outcome::Fail);
    }

    #[test]
    fn a_log_that_grows_faster_than_the_traffic_fails() {
        let mut samples = run(60, |_| 50_000, |_| 14);
        let n = samples.len();
        for (i, s) in samples.iter_mut().enumerate().skip(n / 2) {
            // Something starts writing a line per frame on its own.
            *s.log_bytes.as_mut().unwrap() += (i - n / 2) as u64 * 10 * 25 * 100;
        }
        let verdict = judge(&samples, &Limits::default());
        assert_eq!(outcome(&verdict, "Log growth"), Outcome::Fail);
    }

    #[test]
    fn a_log_that_was_not_written_is_skipped() {
        let mut samples = run(60, |_| 50_000, |_| 14);
        for s in &mut samples {
            s.log_bytes = None;
        }
        let verdict = judge(&samples, &Limits::default());
        assert_eq!(outcome(&verdict, "Log growth"), Outcome::Skipped);
        assert!(verdict.passed());
    }

    #[test]
    fn frames_that_block_fail() {
        let limits = Limits::default();
        let flat = run(60, |_| 50_000, |_| 20);
        assert_eq!(
            outcome(&judge(&flat, &limits), "Frame watchdog"),
            Outcome::Pass
        );
        let mut slow = flat.clone();
        for s in slow.iter_mut() {
            s.long_frames = s.frames / 100;
        }
        assert_eq!(
            outcome(&judge(&slow, &limits), "Frame watchdog"),
            Outcome::Fail
        );
        let mut stall = flat;
        let last = stall.len() - 1;
        stall[last].worst_frame_ms = 400.0;
        assert_eq!(
            outcome(&judge(&stall, &limits), "Frame watchdog"),
            Outcome::Fail
        );
    }

    #[test]
    fn a_short_run_skips_the_growth_checks() {
        let samples = run(6, |_| 50_000, |_| 14);
        let verdict = judge(&samples, &Limits::default());
        assert_eq!(outcome(&verdict, "Memory (RSS)"), Outcome::Skipped);
        assert!(verdict.passed());
    }

    #[test]
    fn csv_rows_match_the_header() {
        let row = run(1, |_| 1, |_| 1)[0].csv_row();
        assert_eq!(
            row.split(',').count(),
            Sample::CSV_HEADER.split(',').count()
        );
    }
}
