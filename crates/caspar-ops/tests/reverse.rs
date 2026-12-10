//! Reverse compatibility (work item 90): the C++ client finds the rundown
//! versions and as-run logs the Rust client leaves on disk.
//!
//! - Rundown versions: every save keeps the file it replaces in
//!   "<rundown> versions". The C++ client's File > Rundown Versions lists the
//!   files there by name (`RundownVersions::versionsAmong`) and trims past the
//!   newest ten; it has to see the Rust client's versions, at the times they
//!   were saved. (The files are rundowns: caspar-commands' reverse test
//!   checks the C++ client reads those.)
//! - As-run logs: one `AsRun_<date>.csv` a day. The C++ client appends to
//!   today's file and removes files past the kept days, by name.
//!
//! `oracle/reverse/build.sh` runs the C++ rules on the names written here and
//! keeps the result in `tests/reverse/cpp-reads.txt`.

use std::path::Path;

use caspar_ops::as_run_writer::AsRunWriter;
use caspar_ops::deps::{ConfigStore, MemoryConfig};
use caspar_ops::rundown_versions::keep_version;
use chrono::{Duration, NaiveDate, NaiveDateTime};

const RUNDOWNS: [&str; 3] = ["Morning show.v2.xml", "Bühne & Licht.xml", "plain"];
const TODAY: (i32, u32, u32) = (2026, 12, 10);
const KEEP_DAYS: i64 = 30;

fn saved_at(n: i64) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 9)
        .unwrap()
        .and_hms_opt(23, 58, 0)
        .unwrap()
        + Duration::seconds(n * 37)
}

/// Saves each rundown 13 times; returns the file names left in each
/// versions folder, sorted.
fn save_versions(dir: &Path) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for rundown in RUNDOWNS {
        let path = dir.join(rundown);
        let path = path.to_str().unwrap();
        std::fs::write(path, b"<items/>").unwrap();
        for n in 0..13 {
            let next = format!("<items><!-- save {n} --></items>");
            keep_version(path, next.as_bytes(), saved_at(n), 10);
            std::fs::write(path, next).unwrap();
        }
        let mut names: Vec<String> = std::fs::read_dir(format!("{path} versions"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        out.push((rundown.to_string(), names));
    }
    out
}

/// Writes as-run lines on a few days; returns the names of the files written.
fn write_as_run(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for (m, d) in [(10, 31), (11, 9), (11, 10), (12, 9), (12, 10)] {
        // A folder per day, so the C++ rules see every name the Rust client
        // wrote, before its own removal of old days.
        let folder = dir.join(format!("{m}-{d}"));
        let mut config = MemoryConfig::default();
        config.set("AsRunFolder", folder.to_str().unwrap());
        let mut w = AsRunWriter::new();
        let at = NaiveDate::from_ymd_opt(2026, m, d)
            .unwrap()
            .and_hms_milli_opt(9, 0, 0, 5)
            .unwrap();
        w.command_sent(&config, "Main", "PLAY 1-10 \"AMB\" LOOP", at);
        names.push(
            w.file_name()
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .to_string(),
        );
    }
    names
}

/// What the C++ client should find: worked out from the save times and days,
/// not from the Rust rules.
fn expected(saved: &[(String, Vec<String>)], as_run: &[String]) -> String {
    let mut out = String::new();
    for (rundown, _) in saved {
        out.push_str(&format!("=== versions {rundown}\n"));
        let base = rundown
            .rsplit_once('.')
            .map_or(rundown.as_str(), |(b, _)| b);
        out.push_str("versions 10\n");
        // The first save replaced "<items/>" (save 0 kept it); 13 kept in
        // all, the newest ten stay.
        for n in (3..13).rev() {
            let t = saved_at(n);
            out.push_str(&format!(
                "  {base} {}.xml | {}\n",
                t.format("%Y-%m-%d %H%M%S"),
                t.format("%Y-%m-%d %H:%M:%S")
            ));
        }
        out.push_str("beyond kept 0\n");
    }
    out.push_str("=== asrun\n");
    let today = NaiveDate::from_ymd_opt(TODAY.0, TODAY.1, TODAY.2).unwrap();
    let mut expired = Vec::new();
    for name in as_run {
        let date = NaiveDate::parse_from_str(&name[6..16], "%Y-%m-%d").unwrap();
        out.push_str(&format!("{name} | {}\n", date.format("%Y-%m-%d")));
        if date < today - Duration::days(KEEP_DAYS) {
            expired.push(name);
        }
    }
    out.push_str(&format!("expired {}\n", expired.len()));
    for name in expired {
        out.push_str(&format!("  {name}\n"));
    }
    out
}

#[test]
#[ignore = "run by oracle/reverse/build.sh"]
fn write_what_the_rust_client_leaves() {
    let out = std::path::PathBuf::from(std::env::var("REVERSE_FILES").expect("REVERSE_FILES"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for (i, (rundown, names)) in save_versions(dir.path()).into_iter().enumerate() {
        std::fs::write(out.join(format!("versions-{i}.rundown")), rundown).unwrap();
        std::fs::write(
            out.join(format!("versions-{i}.names")),
            names.join("\n") + "\n",
        )
        .unwrap();
    }
    let names = write_as_run(dir.path());
    std::fs::write(out.join("asrun.names"), names.join("\n") + "\n").unwrap();
    std::fs::write(
        out.join("asrun.today"),
        format!("{:04}-{:02}-{:02} {KEEP_DAYS}\n", TODAY.0, TODAY.1, TODAY.2),
    )
    .unwrap();
}

#[test]
fn the_cpp_client_finds_the_versions_and_logs_the_rust_client_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let saved = save_versions(dir.path());
    // The keeping itself: 13 versions written, the oldest three removed.
    for (_, names) in &saved {
        assert_eq!(names.len(), 10);
    }
    let as_run = write_as_run(dir.path());
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reverse/cpp-reads.txt");
    let theirs = std::fs::read_to_string(golden)
        .expect("tests/reverse/cpp-reads.txt (run oracle/reverse/build.sh)");
    assert_eq!(theirs, expected(&saved, &as_run));
}
