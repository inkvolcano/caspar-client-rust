//! `perf-gates`: see the crate documentation and `docs/performance-gates.md`.
//!
//! ```text
//! perf-gates run --out head.json [--client target/release/caspar-client]
//!                [--label head] [--commit abc1234] [--rounds 5]
//!                [--quick-rounds 15] [--osc-seconds 10] [--idle-seconds 30]
//!                [--only rundown,library,osc,startup,idle,coldstart,size]
//! perf-gates compare --head head.json [--head head2.json]
//!                    [--base base.json ...] [--summary report.md]
//!                    [--failed-workloads failed.txt]
//! perf-gates history --file history.jsonl [--append run.json]
//!                    [--render HISTORY.md] [--last 60]
//!                    [--baseline nightly --baseline-out base.json]
//!                    [--baseline-commit-out commit.txt]
//! perf-gates osc-sender --port N --frames N
//! perf-gates alloc-window [--sample N]
//! ```
//!
//! `compare` exits with 1 when a gate fails, 2 on a usage or input error.
#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use caspar_perf_gates::gates::{compare, failed_workloads, report};
use caspar_perf_gates::history;
use caspar_perf_gates::results::Results;
use caspar_perf_gates::work::{alloc, library, osc, rundown, size, window};

/// Counts allocations per thread for the `alloc` workload
/// (`caspar_perf::counting_alloc`); costs two thread-local adds per
/// allocation in the other workloads.
#[global_allocator]
static ALLOCATOR: caspar_perf::counting_alloc::CountingAlloc =
    caspar_perf::counting_alloc::CountingAlloc;

const WORKLOADS: &[&str] = &[
    "rundown",
    "library",
    "osc",
    "startup",
    "idle",
    "coldstart",
    "alloc",
    "size",
];

/// `--name value` options; a name may repeat.
struct Options(BTreeMap<String, Vec<String>>);

impl Options {
    fn parse(args: &[String]) -> Result<Options, String> {
        let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            let name = arg
                .strip_prefix("--")
                .ok_or_else(|| format!("unexpected {arg:?}"))?;
            let value = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
            map.entry(name.to_string()).or_default().push(value.clone());
        }
        Ok(Options(map))
    }

    fn one(&self, name: &str) -> Option<&str> {
        self.0.get(name).and_then(|v| v.last()).map(String::as_str)
    }

    fn all(&self, name: &str) -> &[String] {
        self.0.get(name).map_or(&[], Vec::as_slice)
    }

    fn number(&self, name: &str, default: u64) -> Result<u64, String> {
        self.one(name).map_or(Ok(default), |v| {
            v.parse()
                .map_err(|_| format!("--{name} {v:?} is not a number"))
        })
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        eprintln!("usage: perf-gates run|compare|history|osc-sender|alloc-window [options] (see docs/performance-gates.md)");
        return ExitCode::from(2);
    };
    let options = match Options::parse(rest) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("perf-gates: {error}");
            return ExitCode::from(2);
        }
    };
    let outcome = match command.as_str() {
        "run" => run(&options).map(|()| true),
        "compare" => compare_command(&options),
        "history" => history_command(&options).map(|()| true),
        "osc-sender" => osc_sender(&options).map(|()| true),
        "alloc-window" => options
            .number("sample", 0)
            .and_then(alloc::child_main)
            .map(|()| true),
        other => Err(format!("unknown command {other:?}")),
    };
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("perf-gates: {error}");
            ExitCode::from(2)
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn default_client() -> PathBuf {
    let name = format!("caspar-client{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(&name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

fn run(options: &Options) -> Result<(), String> {
    let out = PathBuf::from(options.one("out").ok_or("run needs --out")?);
    let rounds = options.number("rounds", 5)? as usize;
    // Work in this process is cheap: three times the rounds, compared by the
    // fastest (gates::Stat::Min).
    let quick_rounds = options.number("quick-rounds", 3 * rounds as u64)? as usize;
    let osc_seconds = options.number("osc-seconds", 10)?;
    let idle_seconds = options.number("idle-seconds", 30)?;
    let client = options
        .one("client")
        .map_or_else(default_client, PathBuf::from);
    let only: Vec<&str> = match options.one("only") {
        Some(list) => list.split(',').map(str::trim).collect(),
        None => WORKLOADS.to_vec(),
    };
    if let Some(bad) = only.iter().find(|w| !WORKLOADS.contains(w)) {
        return Err(format!("unknown workload {bad:?} (have {WORKLOADS:?})"));
    }
    let wanted = |w: &str| only.contains(&w);

    let mut results = Results {
        commit: options.one("commit").unwrap_or_default().to_string(),
        label: options.one("label").unwrap_or("local").to_string(),
        ..Results::default()
    };
    let scratch = tempfile::Builder::new()
        .prefix("perf-gates-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let dir = scratch.path();

    if wanted("rundown") {
        eprintln!("perf-gates: opening a 2,000-item rundown x{quick_rounds}");
        results.add("rundown_open_2000_ms", rundown::run(dir, quick_rounds)?);
    }
    if wanted("library") {
        eprintln!("perf-gates: loading a 10,000-clip Library x{quick_rounds}");
        let (load, read) = library::run(dir, quick_rounds)?;
        results.add("library_load_10k_ms", load);
        results.add("library_read_10k_ms", read);
    }
    if wanted("osc") {
        if caspar_perf_gates::procstat::read(None).is_none() {
            eprintln!("perf-gates: OSC skipped, it needs /proc (Linux)");
        } else {
            let program = std::env::current_exe().map_err(|e| e.to_string())?;
            eprintln!("perf-gates: OSC at 50 Hz for {osc_seconds} s");
            let o = osc::once(&program, osc_seconds)?;
            eprintln!(
                "perf-gates: OSC {} lost, {:.1} ms/s, {} batches",
                o.dropped, o.cpu_ms_per_s, o.batches
            );
            results.add("osc_50hz_dropped", [o.dropped as f64]);
            results.add("osc_50hz_cpu_ms_per_s", [o.cpu_ms_per_s]);
        }
    }
    if wanted("size") {
        if client.exists() {
            eprintln!("perf-gates: measuring {} stripped", client.display());
            results.add("client_binary_mib", size::run(&client, dir)?);
            let wgpu = size::has_wgpu(&client)?;
            results.add(
                caspar_perf_gates::gates::CLIENT_HAS_WGPU,
                [f64::from(u8::from(wgpu))],
            );
        } else {
            eprintln!("perf-gates: size skipped, {} not found", client.display());
        }
    }
    if wanted("alloc") {
        let program = std::env::current_exe().map_err(|e| e.to_string())?;
        let alloc_rounds = options.number("alloc-rounds", 2)? as usize;
        eprintln!("perf-gates: allocations per frame, idle/scroll/OSC x{alloc_rounds}");
        let outcomes = alloc::run(&program, alloc_rounds)?;
        for o in &outcomes {
            eprintln!("perf-gates: {}", o.line());
        }
        results.add("frame_allocs_idle", outcomes.iter().map(|o| o.idle.allocs));
        results.add(
            "frame_allocs_scroll",
            outcomes.iter().map(|o| o.scroll.allocs),
        );
        results.add("frame_allocs_osc", outcomes.iter().map(|o| o.osc.allocs));
    }
    let window = wanted("startup") || wanted("idle") || wanted("coldstart");
    if window && !window::display_available() {
        eprintln!("perf-gates: startup and idle skipped, no display (run under xvfb-run)");
    } else if window && !client.exists() {
        return Err(format!(
            "{} not found: build it (cargo build --release -p caspar-client) or pass --client",
            client.display()
        ));
    } else if window {
        let rundown_file = rundown::write_fixture(dir).map_err(|e| e.to_string())?;
        if wanted("startup") {
            eprintln!("perf-gates: starting {} x{rounds} x2", client.display());
            let (plain, with_rundown) = window::startup(&client, dir, &rundown_file, rounds)?;
            results.add("startup_first_frame_ms", plain);
            results.add("startup_rundown_2000_ms", with_rundown);
        }
        if wanted("coldstart") {
            use caspar_perf_gates::work::fake_amcp::FakeAmcp;
            let servers = (0..caspar_perf::stress::SERVERS)
                .map(|server| {
                    let address = caspar_perf::stress::server_address(server);
                    FakeAmcp::listing_on(&address, caspar_perf::stress::cls_reply(server))
                        .map(|s| (address, s.port))
                })
                .collect::<Result<Vec<(String, u16)>, _>>()
                .map_err(|e| e.to_string())?;
            eprintln!(
                "perf-gates: cold start of the stress show ({} servers, {} clips) x{rounds}",
                servers.len(),
                caspar_perf::stress::LIBRARY_CLIPS
            );
            let starts = window::cold_start(&client, dir, &servers, rounds)?;
            results.add(
                "coldstart_first_frame_ms",
                starts.iter().map(|s| s.first_frame_ms),
            );
            results.add("coldstart_servers_ms", starts.iter().map(|s| s.servers_ms));
            results.add("coldstart_library_ms", starts.iter().map(|s| s.library_ms));
        }
        if wanted("idle") {
            if caspar_perf_gates::procstat::read(None).is_none() {
                eprintln!("perf-gates: idle skipped, it needs /proc (Linux)");
            } else {
                eprintln!(
                    "perf-gates: idle for {idle_seconds} s after {} s",
                    window::SETTLE.as_secs()
                );
                let idle = window::idle(&client, dir, &rundown_file, idle_seconds)?;
                results.add("idle_cpu_percent", [idle.cpu_percent]);
                results.add("idle_rss_mb", [idle.rss_mb]);
                results.add("idle_rss_growth_mb", [idle.rss_growth_mb]);
                results.add("idle_long_frames", [idle.long_frames]);
            }
        }
    }
    results.when = now();
    results.write(&out)?;
    for (name, metric) in &results.metrics {
        eprintln!("perf-gates: {name} = {:.3}", metric.median());
    }
    Ok(())
}

fn read_all(paths: &[String]) -> Result<Vec<Results>, String> {
    paths.iter().map(|p| Results::read(Path::new(p))).collect()
}

fn compare_command(options: &Options) -> Result<bool, String> {
    let heads = read_all(options.all("head"))?;
    if heads.is_empty() {
        return Err("compare needs --head".into());
    }
    let head = Results::pool(&heads);
    let bases = read_all(options.all("base"))?;
    let base = (!bases.is_empty()).then(|| Results::pool(&bases));
    let verdicts = compare(base.as_ref(), &head);
    let text = report(&verdicts, base.as_ref(), &head);
    print!("{text}");
    if let Some(summary) = options.one("summary") {
        std::fs::write(summary, &text).map_err(|e| format!("{summary}: {e}"))?;
    }
    if let Some(failed) = options.one("failed-workloads") {
        let list = failed_workloads(&verdicts).join(",");
        std::fs::write(failed, list + "\n").map_err(|e| format!("{failed}: {e}"))?;
    }
    Ok(verdicts.iter().all(|v| v.passed()))
}

fn history_command(options: &Options) -> Result<(), String> {
    let file = PathBuf::from(options.one("file").ok_or("history needs --file")?);
    let mut runs = history::read(&file)?;
    if let Some(baseline) = options.one("baseline") {
        let out = options
            .one("baseline-out")
            .ok_or("--baseline needs --baseline-out")?;
        let last = options.number("last", 5)? as usize;
        // Taken before --append, so a run is never compared with itself.
        match history::baseline(&runs, baseline, last) {
            Some(base) => base.write(Path::new(out))?,
            None => eprintln!("perf-gates: no {baseline} runs in the history yet"),
        }
        if let Some(out) = options.one("baseline-commit-out") {
            let commit = history::oldest_commit(&runs, baseline, last).unwrap_or_default();
            std::fs::write(out, commit).map_err(|e| format!("{out}: {e}"))?;
        }
    }
    if let Some(append) = options.one("append") {
        let run = Results::read(Path::new(append))?;
        let mut text = std::fs::read_to_string(&file).unwrap_or_default();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&history::line(&run));
        text.push('\n');
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        runs.push(run);
    }
    if let Some(render) = options.one("render") {
        let last = options.number("last", 60)? as usize;
        std::fs::write(render, history::render(&runs, last))
            .map_err(|e| format!("{render}: {e}"))?;
    }
    Ok(())
}

fn osc_sender(options: &Options) -> Result<(), String> {
    let port = options.number("port", 0)?;
    let frames = options.number("frames", 500)?;
    let port = u16::try_from(port).map_err(|_| "--port out of range".to_string())?;
    let frames = i32::try_from(frames).map_err(|_| "--frames out of range".to_string())?;
    osc::send(port, frames).map_err(|e| e.to_string())
}
