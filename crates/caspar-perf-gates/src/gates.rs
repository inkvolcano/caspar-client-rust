//! The gates: what each metric may cost, against main and outright.
//!
//! A metric fails a pull request when
//!
//! * it is above its **budget**, the most it may ever cost on the CI runner
//!   (from the C++ client's own figure where `PERFORMANCE.md` or
//!   `docs/performance.md` has one), or
//! * it is worse than main by more than its **margin**: more than
//!   `base * (1 + margin) + slack`. The slack keeps a metric near zero (a
//!   few milliseconds, an idle CPU of 0.3 %) from failing on noise alone.
//!
//! Both sides are measured in the same job, on the same runner, interleaved
//! (base, head, base, head), so the margin compares like with like. See
//! `docs/performance-gates.md`.

use std::fmt::Write as _;

use crate::results::Results;

/// Which way is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Better {
    /// Smaller is better (times, CPU, memory, drops).
    Lower,
}

/// Which figure of a metric's samples is compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    /// The median: for the window and the idle figures, which vary with
    /// what the X server and the GL driver do.
    Median,
    /// The fastest round: for work done in this process on fixed input,
    /// where every slower round is the runner's noise (another job on the
    /// same host, a page fault), not the code.
    Min,
}

impl Stat {
    /// This figure of `samples`; NaN when there are none.
    pub fn of(self, samples: &[f64]) -> f64 {
        match self {
            Stat::Median => crate::results::median(samples),
            Stat::Min => samples
                .iter()
                .copied()
                .filter(|v| !v.is_nan())
                .min_by(f64::total_cmp)
                .unwrap_or(f64::NAN),
        }
    }
}

/// One gate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gate {
    /// The metric's name in the results file.
    pub metric: &'static str,
    /// The `perf-gates run --only` workload that measures it.
    pub workload: &'static str,
    /// Which figure of the samples is compared.
    pub stat: Stat,
    /// What it measures, for the report.
    pub what: &'static str,
    /// Unit, for the report.
    pub unit: &'static str,
    /// Which way is better.
    pub better: Better,
    /// Allowed regression against main, as a fraction (0.15 = 15 %).
    pub margin: f64,
    /// Allowed regression against main on top of the margin, in the unit.
    pub slack: f64,
    /// The most it may cost at all, in the unit.
    pub budget: f64,
    /// Where the budget comes from.
    pub source: &'static str,
}

/// Every gate, in report order.
pub const GATES: &[Gate] = &[
    Gate {
        metric: "startup_first_frame_ms",
        workload: "startup",
        stat: Stat::Median,
        what: "Start to first frame (database already made, no rundown)",
        unit: "ms",
        better: Better::Lower,
        margin: 0.15,
        slack: 60.0,
        budget: 1_000.0,
        source: "C++ logs it (P22b) but PERFORMANCE.md has no figure; about 8x the port's 120-130 ms on a 4-core Linux container",
    },
    Gate {
        metric: "startup_rundown_2000_ms",
        workload: "startup",
        stat: Stat::Median,
        what: "Start to first frame with a 2,000-item rundown on the command line",
        unit: "ms",
        better: Better::Lower,
        margin: 0.15,
        slack: 60.0,
        budget: 1_000.0,
        source: "about 4x the port's 270 ms; with one view rebuild per row (before the rundown tabs rewrite) it was 2.6-3.5 s",
    },
    Gate {
        metric: "coldstart_first_frame_ms",
        workload: "coldstart",
        stat: Stat::Median,
        what: "Cold start of the stress show (8 servers, 50,000 clips in the database, 10 rundowns in Open Recent): start to first frame",
        unit: "ms",
        better: Better::Lower,
        margin: 0.15,
        slack: 80.0,
        budget: 1_000.0,
        source: "C++ on the same show: 2.0-2.4 s to its first window (\"Starting the client took\"); the port 350-400 ms (item 287)",
    },
    Gate {
        metric: "coldstart_servers_ms",
        workload: "coldstart",
        stat: Stat::Median,
        what: "Cold start of the stress show: start to every server connected",
        unit: "ms",
        better: Better::Lower,
        margin: 0.15,
        slack: 80.0,
        budget: 2_000.0,
        source: "C++ connects after its window, 2-3 s in on the same show; the port before or at its first frame (item 287)",
    },
    Gate {
        metric: "coldstart_library_ms",
        workload: "coldstart",
        stat: Stat::Median,
        what: "Cold start of the stress show: start to the Library listing all 50,000 clips",
        unit: "ms",
        better: Better::Lower,
        margin: 0.20,
        slack: 100.0,
        budget: 3_000.0,
        source: "C++ on the same show: its last Library reload about 5 s after launch (item 287)",
    },
    Gate {
        metric: "rundown_open_2000_ms",
        workload: "rundown",
        stat: Stat::Min,
        what: "Open a 2,000-item rundown file: read, decode, rows built, hard out read",
        unit: "ms",
        better: Better::Lower,
        margin: 0.15,
        slack: 5.0,
        budget: 150.0,
        source: "C++ logs \"Building N rundown items took M ms\" at 150 ms or more (build 269)",
    },
    Gate {
        metric: "library_load_10k_ms",
        workload: "library",
        stat: Stat::Min,
        what: "Library load: server with 10,000 clips connected to rows stored (CLS, compare, DB write)",
        unit: "ms",
        better: Better::Lower,
        margin: 0.15,
        slack: 15.0,
        budget: 401.0,
        source: "C++ on the same machine (docs/performance.md): CLS to list 254 ms + DB write 143 ms + compare 4 ms (P5)",
    },
    Gate {
        metric: "library_read_10k_ms",
        workload: "library",
        stat: Stat::Min,
        what: "Library read back for the panel, 10,000 rows",
        unit: "ms",
        better: Better::Lower,
        margin: 0.20,
        slack: 3.0,
        budget: 53.0,
        source: "C++ get_library_media_10k 53.2 ms (docs/performance.md; P2: 26-29 ms)",
    },
    Gate {
        metric: "osc_50hz_dropped",
        workload: "osc",
        stat: Stat::Median,
        what: "OSC updates lost: 200 paths at 50 Hz (10,000 messages/s), 60 subscriptions",
        unit: "updates",
        better: Better::Lower,
        margin: 0.0,
        slack: 0.0,
        budget: 0.0,
        source: "none may be lost",
    },
    Gate {
        metric: "osc_50hz_cpu_ms_per_s",
        workload: "osc",
        stat: Stat::Median,
        what: "CPU spent receiving and dispatching that OSC, per second",
        unit: "ms/s",
        better: Better::Lower,
        margin: 0.25,
        slack: 4.0,
        budget: 37.4,
        source: "C++ P38 33 ms/s at 10,000 messages/s + P27c 4.4 ms/s dispatch",
    },
    Gate {
        metric: "idle_cpu_percent",
        workload: "idle",
        stat: Stat::Median,
        what: "Idle window with a 2,000-item rundown: CPU over the idle period",
        unit: "% of a core",
        better: Better::Lower,
        margin: 0.25,
        slack: 5.0,
        budget: 75.0,
        source: "no C++ figure; under Xvfb every frame is drawn in software (llvmpipe), so this is about 30 % today (item 119's repaint waker); a GPU draws the same frames for far less",
    },
    Gate {
        metric: "idle_rss_mb",
        workload: "idle",
        stat: Stat::Median,
        what: "Idle window: resident memory at the end of the idle period",
        unit: "MB",
        better: Better::Lower,
        margin: 0.10,
        slack: 10.0,
        budget: 400.0,
        source: "no C++ figure; about 2x the port's 215 MB with the 2,000-item rundown open",
    },
    Gate {
        metric: "idle_rss_growth_mb",
        workload: "idle",
        stat: Stat::Median,
        what: "Idle window: resident memory growth over the idle period",
        unit: "MB",
        better: Better::Lower,
        margin: 0.0,
        slack: 4.0,
        budget: 16.0,
        source: "an idle client must not grow (PERFORMANCE.md: no leaks); the 1-hour nightly run uses the same budget",
    },
    Gate {
        metric: "idle_long_frames",
        workload: "idle",
        stat: Stat::Median,
        what: "Idle window: frames over 50 ms (frame watchdog) in the idle period",
        unit: "frames",
        better: Better::Lower,
        margin: 0.0,
        slack: 2.0,
        budget: 3.0,
        source: "item 268: nothing may block the window's thread; a busy runner may preempt the odd frame, so a few are allowed",
    },
    Gate {
        metric: "frame_allocs_idle",
        workload: "alloc",
        stat: Stat::Median,
        what: "Heap allocations per frame, window idle with a 2,000-item rundown and 3 servers",
        unit: "allocs",
        better: Better::Lower,
        margin: 0.05,
        slack: 100.0,
        budget: 6_400.0,
        source: "no C++ figure; the port's figure on 2026-12-11 (about 6,150), raised from 6,000 by nick's decision (15,400 before item 344), then to 6,400 when the same commit measured 6,164 to 6,265 on five nightly runners (nick's decision)",
    },
    Gate {
        metric: "frame_allocs_scroll",
        workload: "alloc",
        stat: Stat::Median,
        what: "Heap allocations per frame while the wheel scrolls the rundown",
        unit: "allocs",
        better: Better::Lower,
        margin: 0.05,
        slack: 100.0,
        budget: 7_900.0,
        source: "no C++ figure; the port's figure on 2026-12-11 (about 7,900 before #472's scroll-bar mesh fix, 7,100 after), raised from 6,500 by nick's decision",
    },
    Gate {
        metric: "frame_allocs_osc",
        workload: "alloc",
        stat: Stat::Median,
        what: "Heap allocations per frame with 36 clips playing on each of three servers and OSC at 50 Hz",
        unit: "allocs",
        better: Better::Lower,
        margin: 0.05,
        slack: 100.0,
        budget: 9_000.0,
        source: "no C++ figure; about 1.3x the port's 7,000 (140,000 before item 344, a whole view rebuild per OSC update)",
    },
    Gate {
        metric: "client_binary_mib",
        workload: "size",
        stat: Stat::Min,
        what: "Client binary as the packages ship it (stripped)",
        unit: "MiB",
        better: Better::Lower,
        margin: 0.05,
        // Plus WGPU_ALLOWANCE_MIB while main's figure is from a build
        // without wgpu (see that constant).
        slack: 0.5,
        budget: 63.0,
        source: "no C++ figure for the binary alone (docs/binary-size.md); 62.1 MiB on 2026-12-21 with resvg 0.51, raised from 62 by nick's decision (61.7 MiB on 2026-12-11, raised from 56; the shipped Linux build was 39 MiB, 46 MiB without LTO, plus about 4.3 MiB for the wgpu fallback, item 247): not room for a second TLS stack or another GPU backend",
    },
];

/// The metric the `size` workload adds beside `client_binary_mib`: 1 for a
/// client built with wgpu in it, 0 without (`work::size::has_wgpu`).
pub const CLIENT_HAS_WGPU: &str = "client_binary_wgpu";

/// Extra MiB `client_binary_mib` allows, on top of its slack, while main's
/// figure comes from a build without wgpu and this one has it: the wgpu
/// fallback renderer (item 247, PR #257, about +4.3 MiB) was accepted by
/// the owner on 2026-12-10. It ends by itself: once every main run the
/// comparison pools has wgpu (a pull request's merge base after #257; the
/// last five main or nightly runs in perf-history), the gate is back to
/// 5 % + 0.5 MiB.
pub const WGPU_ALLOWANCE_MIB: f64 = 6.0;

/// Whether every run pooled in `base` measured a client with wgpu in it.
/// Runs from before the metric existed count as without.
pub fn base_has_wgpu(base: &Results) -> bool {
    let sizes = base
        .metrics
        .get("client_binary_mib")
        .map_or(0, |m| m.samples.len());
    let wgpu = base
        .metrics
        .get(CLIENT_HAS_WGPU)
        .map(|m| m.samples.as_slice())
        .unwrap_or_default();
    sizes > 0 && wgpu.len() >= sizes && wgpu.iter().all(|&v| v >= 1.0)
}

/// The extra allowance [`compare`] gives `gate` for this base and head.
pub fn extra_allowance(gate: &Gate, base: Option<&Results>, head: &Results) -> f64 {
    let head_has = head
        .metrics
        .get(CLIENT_HAS_WGPU)
        .is_some_and(|m| m.samples.iter().any(|&v| v >= 1.0));
    match base {
        Some(b) if gate.metric == "client_binary_mib" && head_has && !base_has_wgpu(b) => {
            WGPU_ALLOWANCE_MIB
        }
        _ => 0.0,
    }
}

/// The gate for a metric.
pub fn gate(metric: &str) -> Option<&'static Gate> {
    GATES.iter().find(|g| g.metric == metric)
}

/// What one gate said.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    /// The gate.
    pub gate: &'static Gate,
    /// Main's value, when main was measured.
    pub base: Option<f64>,
    /// This build's value, when measured.
    pub head: Option<f64>,
    /// Why it failed, if it did.
    pub failure: Option<String>,
    /// Extra allowed against main on top of the gate's margin and slack
    /// ([`extra_allowance`]); 0 for most gates.
    pub extra: f64,
}

impl Verdict {
    /// Whether it passed (a metric not measured on this build passes: the
    /// workload was skipped, which the report says).
    pub fn passed(&self) -> bool {
        self.failure.is_none()
    }
}

/// The most `head` may be given `base`.
pub fn allowed(gate: &Gate, base: f64) -> f64 {
    match gate.better {
        Better::Lower => base * (1.0 + gate.margin) + gate.slack,
    }
}

/// Judges one gate.
pub fn judge(gate: &'static Gate, base: Option<f64>, head: Option<f64>) -> Verdict {
    judge_with(gate, base, head, 0.0)
}

/// [`judge`] with `extra` more allowed against main ([`extra_allowance`]).
pub fn judge_with(
    gate: &'static Gate,
    base: Option<f64>,
    head: Option<f64>,
    extra: f64,
) -> Verdict {
    let mut failure = None;
    if let Some(h) = head {
        match gate.better {
            Better::Lower => {
                if h > gate.budget {
                    failure = Some(format!(
                        "{} {} is over the budget of {} {}",
                        fmt(h),
                        gate.unit,
                        fmt(gate.budget),
                        gate.unit
                    ));
                } else if let Some(b) = base {
                    let most = allowed(gate, b) + extra;
                    if h > most {
                        failure = Some(format!(
                            "{} {} against main's {} {} (allowed {} {})",
                            fmt(h),
                            gate.unit,
                            fmt(b),
                            gate.unit,
                            fmt(most),
                            gate.unit
                        ));
                    }
                }
            }
        }
    }
    Verdict {
        gate,
        base,
        head,
        failure,
        extra,
    }
}

/// Judges every gate.
pub fn compare(base: Option<&Results>, head: &Results) -> Vec<Verdict> {
    GATES
        .iter()
        .map(|g| {
            judge_with(
                g,
                base.and_then(|b| b.stat(g.metric, g.stat)),
                head.stat(g.metric, g.stat),
                extra_allowance(g, base, head),
            )
        })
        .collect()
}

/// The workloads whose gates failed, for a second, confirming run.
pub fn failed_workloads(verdicts: &[Verdict]) -> Vec<&'static str> {
    let mut workloads: Vec<&'static str> = verdicts
        .iter()
        .filter(|v| !v.passed())
        .map(|v| v.gate.workload)
        .collect();
    workloads.sort_unstable();
    workloads.dedup();
    workloads
}

/// A number as the report shows it: no more than three significant
/// decimals.
pub fn fmt(value: f64) -> String {
    if value.abs() >= 100.0 {
        format!("{value:.0}")
    } else if value.abs() >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

/// The Markdown report (the job summary and the PR's check output).
pub fn report(verdicts: &[Verdict], base: Option<&Results>, head: &Results) -> String {
    let mut out = String::new();
    let failed = verdicts.iter().filter(|v| !v.passed()).count();
    let _ = writeln!(
        out,
        "## Performance gates: {}\n",
        if failed == 0 {
            "passed".to_string()
        } else {
            format!("{failed} failed")
        }
    );
    match base {
        Some(b) => {
            let _ = writeln!(
                out,
                "This build ({}) against main ({}), measured in the same job.\n",
                or_dash(&head.commit),
                or_dash(&b.commit)
            );
        }
        None => {
            let _ = writeln!(
                out,
                "This build ({}) against the budgets only: main has no gates to compare with.\n",
                or_dash(&head.commit)
            );
        }
    }
    let _ = writeln!(
        out,
        "| | Gate | Main | This build | Change | Allowed | Budget |"
    );
    let _ = writeln!(out, "|---|---|---:|---:|---:|---:|---:|");
    for v in verdicts {
        let mark = match (&v.failure, v.head) {
            (Some(_), _) => "❌",
            (None, None) => "➖",
            (None, Some(_)) => "✅",
        };
        let change = match (v.base, v.head) {
            (Some(b), Some(h)) if b.abs() > f64::EPSILON => {
                format!("{:+.1} %", (h - b) / b * 100.0)
            }
            (Some(b), Some(h)) => format!("{:+}", fmt(h - b)),
            _ => "-".into(),
        };
        let unit = v.gate.unit;
        let _ = writeln!(
            out,
            "| {mark} | {} (`{}`) | {} | {} | {change} | {} | {} {unit} |",
            v.gate.what,
            v.gate.metric,
            v.base.map_or("-".into(), |b| format!("{} {unit}", fmt(b))),
            v.head
                .map_or("not measured".into(), |h| format!("{} {unit}", fmt(h))),
            v.base.map_or("-".into(), |b| {
                let most = format!("{} {unit}", fmt(allowed(v.gate, b) + v.extra));
                if v.extra > 0.0 {
                    format!(
                        "{most} (incl. {} {unit} wgpu allowance, item 247)",
                        fmt(v.extra)
                    )
                } else {
                    most
                }
            }),
            fmt(v.gate.budget),
        );
    }
    if failed > 0 {
        let _ = writeln!(out, "\n### Why\n");
        for v in verdicts.iter().filter(|v| !v.passed()) {
            let _ = writeln!(
                out,
                "* `{}`: {}",
                v.gate.metric,
                v.failure.as_deref().unwrap_or_default()
            );
        }
    }
    let _ = writeln!(
        out,
        "\n<details><summary>Where the budgets come from</summary>\n"
    );
    for g in GATES {
        let _ = writeln!(
            out,
            "* `{}` ({} of the rounds): {} {}; {}; margin {} % + {} {}.",
            g.metric,
            match g.stat {
                Stat::Median => "median",
                Stat::Min => "fastest",
            },
            fmt(g.budget),
            g.unit,
            g.source,
            fmt(g.margin * 100.0),
            fmt(g.slack),
            g.unit
        );
    }
    let _ = writeln!(out, "\n</details>");
    out
}

fn or_dash(text: &str) -> &str {
    if text.is_empty() {
        "-"
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn results(pairs: &[(&str, f64)]) -> Results {
        let mut r = Results::default();
        for (name, value) in pairs {
            r.add(name, [*value]);
        }
        r
    }

    #[test]
    fn every_gate_is_named_once_and_budgets_are_sane() {
        let mut names: Vec<_> = GATES.iter().map(|g| g.metric).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), GATES.len());
        for g in GATES {
            assert!(
                g.budget >= 0.0 && g.margin >= 0.0 && g.slack >= 0.0,
                "{}",
                g.metric
            );
        }
    }

    #[test]
    fn wgpu_allowance_ends_once_main_has_wgpu() {
        let g = gate("client_binary_mib").unwrap();
        // The slack itself stays as it was; only the allowance is extra.
        assert_eq!(g.slack, 0.5);
        let run = |mib: f64, wgpu: Option<f64>| {
            let mut r = Results::default();
            r.add("client_binary_mib", [mib]);
            if let Some(w) = wgpu {
                r.add(CLIENT_HAS_WGPU, [w]);
            }
            r
        };
        let verdict = |base: &Results, head: &Results| {
            compare(Some(base), head)
                .into_iter()
                .find(|v| v.gate.metric == "client_binary_mib")
                .unwrap()
        };
        let with = run(50.3, Some(1.0));
        // Main from before the metric existed, or measured without wgpu:
        // 46 * 1.05 + 0.5 + 6 = 54.8 allowed.
        assert!(verdict(&run(46.0, None), &with).passed());
        assert!(verdict(&run(46.0, Some(0.0)), &with).passed());
        // Five main runs pooled, one of them still without wgpu: still allowed.
        let mixed = Results::pool(&[run(46.0, None), run(50.3, Some(1.0)), run(50.3, Some(1.0))]);
        assert!(!base_has_wgpu(&mixed));
        assert!(verdict(&mixed, &with).passed());
        // Every pooled main run has wgpu: back to 5 % + 0.5 MiB.
        let all = Results::pool(&[run(46.0, Some(1.0)), run(46.0, Some(1.0))]);
        assert!(base_has_wgpu(&all));
        assert!(!verdict(&all, &with).passed());
        // A head without wgpu never gets it.
        assert!(!verdict(&run(46.0, None), &run(50.3, Some(0.0))).passed());
        // Only this gate gets it.
        let other = gate("rundown_open_2000_ms").unwrap();
        assert_eq!(extra_allowance(other, Some(&run(46.0, None)), &with), 0.0);
    }

    #[test]
    fn margin_and_slack() {
        let g = gate("rundown_open_2000_ms").unwrap();
        // 40 ms on main: 40 * 1.15 + 5 = 51 ms allowed.
        assert!(judge(g, Some(40.0), Some(51.0)).passed());
        let v = judge(g, Some(40.0), Some(51.5));
        assert!(!v.passed());
        assert!(v.failure.unwrap().contains("against main's 40.0 ms"));
    }

    #[test]
    fn budget_fails_without_main() {
        let g = gate("rundown_open_2000_ms").unwrap();
        assert!(judge(g, None, Some(150.0)).passed());
        assert!(judge(g, None, Some(150.1))
            .failure
            .unwrap()
            .contains("over the budget"));
    }

    #[test]
    fn drops_have_no_margin() {
        let g = gate("osc_50hz_dropped").unwrap();
        assert!(judge(g, Some(0.0), Some(0.0)).passed());
        assert!(!judge(g, Some(0.0), Some(1.0)).passed());
    }

    #[test]
    fn unmeasured_passes_and_says_so() {
        let head = results(&[("rundown_open_2000_ms", 30.0)]);
        let base = results(&[("rundown_open_2000_ms", 29.0)]);
        let verdicts = compare(Some(&base), &head);
        assert!(verdicts.iter().all(Verdict::passed));
        let text = report(&verdicts, Some(&base), &head);
        assert!(text.contains("## Performance gates: passed"));
        assert!(text.contains("not measured"));
        assert!(text.contains("+3.4 %"));
    }

    #[test]
    fn stats_and_failed_workloads() {
        assert_eq!(Stat::Min.of(&[3.0, 1.5, 2.0]), 1.5);
        assert_eq!(Stat::Median.of(&[3.0, 1.5, 2.0]), 2.0);
        assert!(Stat::Min.of(&[]).is_nan());
        let mut head = Results::default();
        head.add("rundown_open_2000_ms", [400.0, 30.0]);
        head.add("idle_rss_mb", [900.0]);
        head.add("idle_cpu_percent", [999.0]);
        let verdicts = compare(None, &head);
        assert_eq!(failed_workloads(&verdicts), vec!["idle"]);
    }

    #[test]
    fn report_lists_failures() {
        let head = results(&[("library_read_10k_ms", 80.0)]);
        let verdicts = compare(None, &head);
        let text = report(&verdicts, None, &head);
        assert!(text.contains("## Performance gates: 1 failed"));
        assert!(text.contains("* `library_read_10k_ms`: 80.0 ms is over the budget of 53.0 ms"));
    }
}
