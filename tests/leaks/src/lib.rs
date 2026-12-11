//! Memory and handle growth tests.
//!
//! Each test opens and closes one kind of thing a thousand times (rundowns,
//! tabs, dialogs, preview streams, server connections) and checks that the
//! process comes back to where it was: the live heap, resident memory,
//! threads, file descriptors, child processes and egui textures.
//!
//! [`cycle`] runs the scenario: a warm-up (caches, fonts, lazily built
//! tables, the first allocation of every pool), a baseline, the cycles with
//! a reading every tenth of the way, then a final reading once the process
//! has settled. A metric that ends above its [`Limits`] fails the test, and
//! so does one still climbing through the second half of the run (see
//! [`Limits`]).
//!
//! The live heap is exact: every test binary that links this crate runs on
//! a counting allocator ([`stats_alloc`]), so a leak of one small string per
//! cycle (a kilobyte or so over the run) is seen. The other readings come
//! from `/proc/self` and are Linux only; elsewhere they are skipped.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::alloc::System;
use std::fmt;
use std::time::{Duration, Instant};

use stats_alloc::{StatsAlloc, INSTRUMENTED_SYSTEM};

pub mod window;

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

/// How many times each scenario opens and closes its thing: 1,000 in a
/// release build (the `leaks` CI job), 10 in a debug build so that
/// `cargo test --workspace` stays quick (the window draws about ten times
/// slower unoptimized). `LEAKS_CYCLES` overrides both.
pub fn cycles() -> usize {
    std::env::var("LEAKS_CYCLES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(if cfg!(debug_assertions) { 10 } else { 1000 })
}

/// Bytes the program holds on the heap right now.
pub fn live_heap_bytes() -> i64 {
    let stats = GLOBAL.stats();
    // A reallocation is counted in both already, by how much it grew or shrank.
    stats.bytes_allocated as i64 - stats.bytes_deallocated as i64
}

/// One reading of the process.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reading {
    /// Live heap, bytes.
    pub heap: i64,
    /// Resident set size, KiB.
    pub rss_kib: Option<i64>,
    /// Threads.
    pub threads: Option<i64>,
    /// Open file descriptors.
    pub fds: Option<i64>,
    /// Child processes, zombies included (a child nobody waited for).
    pub children: Option<i64>,
    /// Textures the renderer would hold, for scenarios that draw.
    pub textures: Option<i64>,
}

impl Reading {
    /// The process as it is now; `textures` from the scenario.
    pub fn now(textures: Option<usize>) -> Self {
        let (rss_kib, threads) = proc_status();
        Reading {
            heap: live_heap_bytes(),
            rss_kib,
            threads,
            fds: open_fds(),
            children: child_processes(),
            textures: textures.map(|t| t as i64),
        }
    }

    /// Each metric's name and value, `None` where it was not read.
    fn metrics(&self) -> [(&'static str, Option<i64>); 6] {
        [
            ("heap bytes", Some(self.heap)),
            ("RSS KiB", self.rss_kib),
            ("threads", self.threads),
            ("fds", self.fds),
            ("children", self.children),
            ("textures", self.textures),
        ]
    }
}

#[cfg(target_os = "linux")]
fn proc_status() -> (Option<i64>, Option<i64>) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        status.lines().find_map(|line| {
            let rest = line.strip_prefix(name)?.strip_prefix(':')?;
            rest.split_whitespace().next()?.parse().ok()
        })
    };
    (field("VmRSS"), field("Threads"))
}

#[cfg(not(target_os = "linux"))]
fn proc_status() -> (Option<i64>, Option<i64>) {
    (None, None)
}

#[cfg(target_os = "linux")]
fn open_fds() -> Option<i64> {
    // The directory handle read_dir holds is counted every time alike.
    std::fs::read_dir("/proc/self/fd")
        .ok()
        .map(|entries| entries.count() as i64)
}

#[cfg(not(target_os = "linux"))]
fn open_fds() -> Option<i64> {
    None
}

/// Processes whose parent is this one, read from `/proc/<pid>/stat`.
#[cfg(target_os = "linux")]
fn child_processes() -> Option<i64> {
    let me = std::process::id().to_string();
    let entries = std::fs::read_dir("/proc").ok()?;
    let mut count = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        // "pid (comm) state ppid ...": comm may hold spaces and brackets.
        let Some(after) = stat.rfind(')').map(|i| &stat[i + 1..]) else {
            continue;
        };
        if after.split_whitespace().nth(1) == Some(me.as_str()) {
            count += 1;
        }
    }
    Some(count)
}

#[cfg(not(target_os = "linux"))]
fn child_processes() -> Option<i64> {
    None
}

/// How far each metric may end above the baseline.
///
/// The second half of the run is read every tenth (500, 600, ... 1,000,
/// then the settled reading), and a metric still climbing there fails even
/// inside its limit. Climbing is judged on the floor: at each reading, the
/// lowest level from there to the end, which only memory kept for good
/// raises. It fails when either
/// - the floor rises by more than an eighth of the limit at two or more
///   readings (a leak that starts late, or a staircase), or
/// - the median rise of the floor is more than a sixteenth of the limit (a
///   steady leak, from about 41 heap bytes a cycle). Not for RSS, which
///   swings by a megabyte a tenth; the heap reading is the exact one.
///
/// A single step, such as a timer firing once part way through, is not a
/// climb, even with a little creep around it; nor is a buffer that comes
/// and goes, however often (preview_live holds a megabyte at every other
/// reading).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Live heap, bytes.
    pub heap: i64,
    /// Resident memory, KiB. glibc keeps freed pages, so this is loose: the
    /// heap limit is the exact one.
    pub rss_kib: i64,
    /// Threads.
    pub threads: i64,
    /// File descriptors.
    pub fds: i64,
    /// Child processes.
    pub children: i64,
    /// egui textures.
    pub textures: i64,
}

impl Default for Limits {
    /// Nothing that is opened and closed may stay: no thread, descriptor,
    /// child or texture, and less than 64 KiB of heap (64 bytes a cycle).
    fn default() -> Self {
        Limits {
            heap: 64 * 1024,
            rss_kib: 8 * 1024,
            threads: 0,
            fds: 0,
            children: 0,
            textures: 0,
        }
    }
}

impl Limits {
    fn of(&self, metric: &str) -> i64 {
        match metric {
            "heap bytes" => self.heap,
            "RSS KiB" => self.rss_kib,
            "threads" => self.threads,
            "fds" => self.fds,
            "children" => self.children,
            _ => self.textures,
        }
    }
}

/// What a run read.
#[derive(Debug, Clone)]
pub struct Report {
    /// The scenario.
    pub name: String,
    /// Cycles run after the warm-up.
    pub cycles: usize,
    /// After the warm-up.
    pub baseline: Reading,
    /// Every tenth of the way: (cycles done, reading).
    pub checkpoints: Vec<(usize, Reading)>,
    /// After the last cycle, settled.
    pub last: Reading,
    /// The limits it was held to.
    pub limits: Limits,
    /// How long the cycles took.
    pub took: Duration,
}

impl Report {
    /// The readings from half way through to the end of the cycles, in
    /// order: the 500, 600, ... 1,000 readings of a 1,000-cycle run.
    fn second_half(&self) -> Vec<Reading> {
        let half = self.cycles / 2;
        let from = self
            .checkpoints
            .iter()
            .position(|(n, _)| *n >= half)
            .unwrap_or(self.checkpoints.len());
        self.checkpoints[from..].iter().map(|(_, r)| *r).collect()
    }

    /// What is wrong, one line each; empty when the run passed.
    pub fn failures(&self) -> Vec<String> {
        failures(
            &self.baseline,
            &self.second_half(),
            &self.last,
            &self.limits,
        )
    }
}

/// `late` is the second half's readings, in order (see [`Limits`]); empty
/// checks the end limits alone.
fn failures(baseline: &Reading, late: &[Reading], last: &Reading, limits: &Limits) -> Vec<String> {
    let mut out = Vec::new();
    for (i, ((metric, base), (_, end))) in baseline
        .metrics()
        .into_iter()
        .zip(last.metrics())
        .enumerate()
    {
        let (Some(base), Some(end)) = (base, end) else {
            continue;
        };
        let limit = limits.of(metric);
        let grew = end - base;
        if grew > limit {
            out.push(format!(
                "{metric}: {base} -> {end} (+{grew}, limit +{limit})"
            ));
            continue;
        }
        // A strictly zero limit is already the trend check.
        if limit <= 0 {
            continue;
        }
        let values: Option<Vec<i64>> = late.iter().map(|r| r.metrics()[i].1).collect();
        let Some(mut values) = values else { continue };
        if values.len() < 2 {
            continue;
        }
        values.push(end);
        // The floor at each reading: the lowest level from there to the
        // end. Memory a leak keeps raises every later reading, so the floor
        // climbs with it; a buffer that comes and goes (a transient, or a
        // megabyte that is there at every other reading) never raises the
        // floor, as the readings after it go back below.
        let floors: Vec<i64> = (0..values.len())
            .map(|k| *values[k..].iter().min().unwrap())
            .collect();
        let steps: Vec<i64> = floors.windows(2).map(|w| w[1] - w[0]).collect();
        // A staircase or a leak that starts late: the floor rises by more
        // than an eighth of the limit at two or more readings.
        let eighth = limit / 8;
        let big = steps.iter().filter(|&&g| g > eighth).count();
        // A steady leak raises the floor every tenth alike: the median
        // step. A single step moves one, so it does not shift the median.
        let mut sorted = steps.clone();
        sorted.sort_unstable();
        // Not for RSS: glibc takes and gives back pages in lumps, so its
        // tenths swing by a megabyte either way (seen locally); the heap is
        // the exact check for a steady leak.
        let steady = metric != "RSS KiB" && sorted[sorted.len() / 2] > limit / 16;
        if big >= 2 || steady {
            let list: Vec<String> = values
                .windows(2)
                .map(|w| format!("{:+}", w[1] - w[0]))
                .collect();
            out.push(format!(
                "{metric}: still climbing, {} over the last {} readings (limit +{})",
                list.join(", "),
                list.len(),
                limit
            ));
        }
    }
    out
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "## {}: {} cycles in {:.1} s",
            self.name,
            self.cycles,
            self.took.as_secs_f64()
        )?;
        writeln!(f)?;
        let names: Vec<&str> = self
            .baseline
            .metrics()
            .iter()
            .filter(|(_, v)| v.is_some())
            .map(|(n, _)| *n)
            .collect();
        writeln!(f, "| cycles | {} |", names.join(" | "))?;
        writeln!(f, "|---|{}", "---|".repeat(names.len()))?;
        let row = |f: &mut fmt::Formatter<'_>, label: String, r: &Reading| {
            let cells: Vec<String> = r
                .metrics()
                .iter()
                .filter(|(n, _)| names.contains(n))
                .map(|(_, v)| v.map_or("-".to_string(), |v| v.to_string()))
                .collect();
            writeln!(f, "| {label} | {} |", cells.join(" | "))
        };
        row(f, "baseline".to_string(), &self.baseline)?;
        for (done, reading) in &self.checkpoints {
            row(f, done.to_string(), reading)?;
        }
        row(f, "settled".to_string(), &self.last)?;
        Ok(())
    }
}

/// A scenario: how to open and close its thing once, and how to let the
/// process settle (draw a few frames, wait for threads to end) and say how
/// many textures it holds.
pub trait Scenario {
    /// Open and close the thing once. `n` counts from 0.
    fn cycle(&mut self, n: usize);
    /// Let what was closed finish going away. Returns the textures held,
    /// for scenarios that draw.
    fn settle(&mut self) -> Option<usize> {
        None
    }
}

/// How many cycles warm up before the baseline is read, at most: a run of
/// fewer than 1,000 cycles warms up for a twentieth of them (at least 10:
/// some caches fill over the first few rundowns opened).
pub const WARM_UP: usize = 50;

/// The warm-up for a run of `cycles`.
pub fn warm_up(cycles: usize) -> usize {
    (cycles / 20).clamp(10, WARM_UP)
}

/// How long the warm-up lasts at least, whatever its cycle count. Opening
/// and closing rundowns in the window keeps about 190 KB once, 1 to 2 s
/// after the window opened (a step at cycle 6 to 54 locally, depending on
/// pace; never when the window idles). Fast CI runners got through 50
/// warm-up cycles before it and failed shell-open-close-rundown on that one
/// step. Start-up work that ends is not a leak; one that keeps growing
/// still shows over the 1,000 cycles.
pub const WARM_UP_FOR: Duration = Duration::from_secs(3);

/// How long [`cycle`] waits, at most, for threads, descriptors and children
/// to go after the last cycle (sockets closing, tasks ending, children
/// reaped).
pub const SETTLE_FOR: Duration = Duration::from_secs(10);

/// Runs `scenario` [`warm_up`] times (and on for at least [`WARM_UP_FOR`]),
/// reads the baseline, runs it
/// `cycles` times and reads again, printing the table and writing it to
/// `target/leaks/<name>.md`. Panics with what grew if anything did.
pub fn cycle(name: &str, cycles: usize, limits: Limits, scenario: &mut dyn Scenario) -> Report {
    let warming = Instant::now();
    let mut warm_up = 0;
    while warm_up < self::warm_up(cycles) || warming.elapsed() < WARM_UP_FOR {
        scenario.cycle(warm_up);
        warm_up += 1;
    }
    let every = (cycles / 10).max(1);
    // Made before the baseline, so its own growth is not counted.
    let mut checkpoints = Vec::with_capacity(cycles / every + 1);
    let baseline = settled(scenario, None, &limits);
    let started = Instant::now();
    for n in 0..cycles {
        scenario.cycle(warm_up + n);
        if (n + 1).is_multiple_of(every) {
            let textures = scenario.settle();
            checkpoints.push((n + 1, Reading::now(textures)));
        }
    }
    let took = started.elapsed();
    let last = settled(scenario, Some(&baseline), &limits);
    let report = Report {
        name: name.to_string(),
        cycles,
        baseline,
        checkpoints,
        last,
        limits,
        took,
    };
    eprintln!("{report}");
    write_report(&report);
    let failures = report.failures();
    assert!(
        failures.is_empty(),
        "{name} grew over {cycles} cycles:\n  {}\n\n{report}",
        failures.join("\n  ")
    );
    report
}

/// A reading once the process has settled: without a baseline, once two
/// readings in a row agree on threads, descriptors and children; with one,
/// as soon as everything is within the limits, or after [`SETTLE_FOR`].
fn settled(scenario: &mut dyn Scenario, baseline: Option<&Reading>, limits: &Limits) -> Reading {
    let started = Instant::now();
    let mut last = Reading::now(scenario.settle());
    loop {
        std::thread::sleep(Duration::from_millis(50));
        let now = Reading::now(scenario.settle());
        let done = match baseline {
            Some(base) => failures(base, &[], &now, limits).is_empty(),
            None => {
                (now.threads, now.fds, now.children, now.textures)
                    == (last.threads, last.fds, last.children, last.textures)
            }
        };
        if done || started.elapsed() > SETTLE_FOR {
            return now;
        }
        last = now;
    }
}

fn write_report(report: &Report) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/leaks");
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(dir.join(format!("{}.md", report.name)), report.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(heap: i64, threads: i64) -> Reading {
        Reading {
            heap,
            rss_kib: Some(1000),
            threads: Some(threads),
            fds: Some(10),
            children: Some(0),
            textures: None,
        }
    }

    /// A 1,000-cycle report whose heap reads `heap(cycles done)` at every
    /// tenth and at the end.
    fn run(heap: impl Fn(usize) -> i64) -> Report {
        let at = |n: usize| reading(1_000_000 + heap(n), 4);
        Report {
            name: "test".into(),
            cycles: 1000,
            baseline: at(0),
            checkpoints: (1..=10).map(|t| (t * 100, at(t * 100))).collect(),
            last: at(1000),
            limits: Limits::default(),
            took: Duration::ZERO,
        }
    }

    #[test]
    fn growth_past_a_limit_fails() {
        let limits = Limits::default();
        let base = reading(1_000_000, 4);
        assert!(failures(&base, &[], &reading(1_010_000, 4), &limits).is_empty());
        let f = failures(&base, &[], &reading(1_100_000, 5), &limits);
        assert_eq!(f.len(), 2, "{f:?}");
        assert!(f[0].starts_with("heap bytes: 1000000 -> 1100000"));
        assert!(f[1].starts_with("threads: 4 -> 5"));
    }

    #[test]
    fn the_ci_dialogs_run_passes() {
        // CI, 2026-12-10, shell-dialogs: a step at 600 that partly went
        // again at 900 (a thread and a descriptor came and went with it).
        let table = [0, 0, 0, 0, 0, 0, 193_011, 192_928, 192_928, 51_173, 51_173];
        let report = run(|n| table[n / 100]);
        assert!(report.failures().is_empty(), "{:?}", report.failures());
    }

    #[test]
    fn one_step_part_way_through_is_not_a_climb() {
        let report = run(|n| if n >= 700 { 50_000 } else { 0 });
        assert!(report.failures().is_empty(), "{:?}", report.failures());
    }

    #[test]
    fn a_leak_that_starts_late_fails() {
        // 300 bytes a cycle from cycle 800: +60,000 at the end.
        let report = run(|n| 300 * n.saturating_sub(800) as i64);
        let f = report.failures();
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("still climbing"), "{f:?}");
    }

    #[test]
    fn a_staircase_fails() {
        // 20,000-byte steps at 260, 510 and 760.
        let report = run(|n| 20_000 * [260, 510, 760].iter().filter(|s| n >= **s).count() as i64);
        let f = report.failures();
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("still climbing"), "{f:?}");
    }

    #[test]
    fn a_transient_seen_twice_is_not_a_climb() {
        // The CI readings with the same transient back at the 1,000 reading.
        let table = [0, 0, 0, 0, 0, 0, 193_011, 192_928, 192_928, 51_173, 192_928];
        let mut report = run(|n| table[n / 100]);
        report.last = reading(1_051_173, 4);
        assert!(report.failures().is_empty(), "{:?}", report.failures());
        // A buffer alive only at the 600 and 800 readings, heap back at 0.
        let report = run(|n| if n == 600 || n == 800 { 20_000 } else { 0 });
        assert!(report.failures().is_empty(), "{:?}", report.failures());
    }

    #[test]
    fn a_steady_leak_with_one_noisy_reading_fails() {
        // 60 bytes a cycle, and 2 KB more alive only at the 700 reading.
        let report = run(|n| 60 * n as i64 + if n == 700 { 2_000 } else { 0 });
        let f = report.failures();
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("still climbing"), "{f:?}");
    }

    #[test]
    fn one_step_with_a_little_creep_is_not_a_climb() {
        // +50,000 at 700, then 16 bytes more kept at each later reading.
        let report = run(|n| match n {
            n if n < 700 => 0,
            700 => 50_000,
            n => 50_000 + 16 * ((n - 700) / 100) as i64,
        });
        assert!(report.failures().is_empty(), "{:?}", report.failures());
    }

    #[test]
    fn rss_swinging_by_pages_is_not_a_climb() {
        // shell-open-close-rundown, release, locally: RSS KiB 500-1,000.
        let base = reading(1_000_000, 4);
        let rss = [89_832, 88_576, 89_864, 90_556, 89_760, 90_572];
        let late: Vec<Reading> = rss
            .iter()
            .map(|k| Reading {
                rss_kib: Some(*k),
                ..base
            })
            .collect();
        let last = late[5];
        let base = Reading {
            rss_kib: Some(89_832),
            ..base
        };
        assert!(failures(&base, &late, &last, &Limits::default()).is_empty());
    }

    #[test]
    fn a_transient_does_not_hide_a_late_leak() {
        // The CI transient at 600-800, and 300 bytes a cycle from 800.
        let table = [0, 0, 0, 0, 0, 0, 193_011, 192_928, 192_928, 30_000, 60_000];
        let report = run(|n| table[n / 100]);
        let f = report.failures();
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("still climbing"), "{f:?}");
    }

    #[test]
    fn noise_at_the_500_reading_does_not_hide_a_steady_leak() {
        for (rate, extra) in [(60, 10_000), (50, 5_000)] {
            let report = run(|n| rate * n as i64 + if n == 500 { extra } else { 0 });
            let f = report.failures();
            assert_eq!(f.len(), 1, "{rate} B/cycle: {f:?}");
            assert!(f[0].contains("still climbing"), "{f:?}");
        }
    }

    #[test]
    fn a_megabyte_that_comes_and_goes_is_not_a_climb() {
        // preview_live, locally: a frame buffer alive at every other reading.
        for steps in [
            [996_410, -995_074, 1_060_610, -1_061_946, 0],
            [1_060_610, -1_060_610, 1_061_946, -1_132_106, 71_496],
        ] {
            let mut table = vec![0i64; 6];
            for (k, g) in steps.iter().enumerate() {
                table.push(table[5 + k] + g);
            }
            let report = run(|n| table[n / 100]);
            assert!(
                report.failures().is_empty(),
                "{steps:?}: {:?}",
                report.failures()
            );
        }
    }

    #[test]
    fn a_steady_slow_leak_inside_the_limit_fails() {
        // 60 bytes every cycle: +60,000, under the 64 KiB limit.
        let report = run(|n| 60 * n as i64);
        let f = report.failures();
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("still climbing"), "{f:?}");
    }

    #[test]
    fn the_second_half_is_read_from_the_500_reading_to_the_end() {
        let report = run(|n| n as i64);
        let heaps: Vec<i64> = report.second_half().iter().map(|r| r.heap).collect();
        assert_eq!(
            heaps,
            [500, 600, 700, 800, 900, 1000].map(|n| 1_000_000 + n)
        );
    }

    #[test]
    fn shrinking_is_fine() {
        let base = reading(1_000_000, 6);
        assert!(failures(&base, &[], &reading(10, 2), &Limits::default()).is_empty());
    }

    #[test]
    fn the_counting_allocator_sees_a_leak() {
        let before = live_heap_bytes();
        let kept: Vec<Vec<u8>> = (0..100).map(|_| vec![0u8; 1000]).collect();
        let during = live_heap_bytes();
        drop(kept);
        let after = live_heap_bytes();
        assert!(during - before >= 100_000, "{before} {during}");
        assert!(after - before < 1000, "{before} {after}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_child_nobody_waits_for_is_counted() {
        let before = child_processes().unwrap();
        let mut child = std::process::Command::new("true").spawn().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        // A zombie until waited for.
        assert_eq!(child_processes().unwrap(), before + 1);
        child.wait().unwrap();
        assert_eq!(child_processes().unwrap(), before);
    }
}
