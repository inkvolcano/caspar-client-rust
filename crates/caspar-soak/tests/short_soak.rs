//! Fifteen seconds of the soak, end to end: the fake server starts as a
//! child process, the client connects, the rundown loops, OSC, GPI and the
//! Library all deliver, every probe is answered, and the CSV and summary are
//! written. Growth is not judged here (that needs the nightly hour); the
//! harness itself is what is under test.

use std::time::Duration;

use caspar_soak::soak::{run, Config};
use caspar_soak::verdict::Sample;

#[test]
fn fifteen_seconds_of_soak_exercise_everything() {
    let folder = tempfile::tempdir().unwrap();
    let mut config = Config::new(
        Duration::from_secs(15),
        env!("CARGO_BIN_EXE_caspar-soak").into(),
    );
    config.sample_every = Duration::from_secs(1);
    config.gpi_every = Duration::from_millis(500);
    config.refresh_every = Duration::from_secs(4);
    config.limits.warmup_s = 2.0;
    config.csv = Some(folder.path().join("soak.csv"));
    config.summary = Some(folder.path().join("summary.md"));
    config.verbose = false;

    let report = run(&config).expect("the soak runs");
    let last = report.samples.last().unwrap();
    assert!(
        report.samples.len() >= 14,
        "{} samples",
        report.samples.len()
    );
    assert!(last.elapsed_s >= 15.0);

    // Both groups went round at least once each.
    assert!(last.loops >= 4, "loops {}", last.loops);
    assert!(last.osc_messages >= 100, "osc {}", last.osc_messages);
    assert!(last.gpi_pulses >= 20, "gpi {}", last.gpi_pulses);
    assert!(
        last.library_refreshes >= 3,
        "refreshes {}",
        last.library_refreshes
    );
    assert!(last.amcp_commands >= 50, "amcp {}", last.amcp_commands);
    assert!(last.probes_sent >= 50);
    // The probe in flight when the run ended may be unanswered.
    assert!(last.probes_answered + 1 >= last.probes_sent);
    assert!(report.samples.iter().any(|s| s.latency_ms.is_some()));
    #[cfg(target_os = "linux")]
    assert!(last.process.rss_kib.is_some() && last.process.threads.is_some());

    // The client's log is written as the client writes it: every command
    // and reply, nothing on stderr.
    let logged = last
        .log_bytes
        .expect("the soak installs the client's logger");
    assert!(
        logged >= last.amcp_commands * 60,
        "{logged} bytes of log for {} commands",
        last.amcp_commands
    );

    let csv = std::fs::read_to_string(config.csv.as_ref().unwrap()).unwrap();
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some(Sample::CSV_HEADER));
    assert_eq!(lines.count(), report.samples.len());
    let summary = std::fs::read_to_string(config.summary.as_ref().unwrap()).unwrap();
    assert!(summary.starts_with("## Soak test: "));
    assert!(summary.contains("| Rundown loops |"));
}
