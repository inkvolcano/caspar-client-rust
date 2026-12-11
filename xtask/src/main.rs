//! `cargo xtask check`: run every check, and say plainly what passed.
//!
//! The port of the original's `tools/check-all.py`. That script existed because
//! fifty-six suites that each needed their own command were suites nobody ran;
//! here every suite is a `cargo test`, so this is mostly the order and the
//! summary, plus the two checks no test can make.
//!
//! ```text
//! cargo xtask check              everything CI runs, plus the wiring checks
//! cargo xtask check --fast       skip clippy and the doc tests
//! cargo xtask check --list       what it would run, and why
//! cargo xtask check --oracle DIR also rebuild the oracle from a checkout of the
//!                                original client and fail if a golden file moved
//! cargo xtask symbolicate LOG    where a release build crashed, by function and
//!                                line (symbolicate.rs, docs/crash-reports.md)
//! ```
//!
//! What became of each original check:
//!
//! | Original                     | Here                                              |
//! |------------------------------|---------------------------------------------------|
//! | `syntax-check.py`            | Format + Lint (`cargo fmt`, `cargo clippy`)      |
//! | `check-cmake.py`             | Build wiring: no `.rs` file left out of a crate   |
//! | `check-panels.py`            | `caspar-ui` panels tests + Panel registry step    |
//! | `check-settings-tabs.py`     | a test in `caspar-panel-settings`                 |
//! | `check-changelog.py`         | its own port (docs, `CHANGELOG`)                  |
//! | `check-members.py`           | nothing: a Rust struct has no unset fields        |
//! | `check-loops.py`             | nothing: the borrow checker rejects the dangling temporary |
//! | `test-*.bat` suites          | Tests (`cargo test --workspace`)                  |
#![deny(missing_docs)]

mod consumers;
mod minidump;
mod symbolicate;
mod wiring;

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

fn usage() -> ExitCode {
    eprintln!("usage: cargo xtask check [--fast] [--list] [--oracle <casparcg-client checkout>]");
    eprintln!("       cargo xtask symbolicate <log | .dmp | bug report folder> [--symbols <path>] [--release <tag>]");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("check") => {}
        Some("symbolicate") => return symbolicate::run(&args[1..]),
        _ => return usage(),
    }
    let mut opts = Options::default();
    let mut rest = args[1..].iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--fast" => opts.fast = true,
            "--list" => opts.list = true,
            "--oracle" => match rest.next() {
                Some(p) => opts.oracle = Some(PathBuf::from(p)),
                None => return usage(),
            },
            _ => return usage(),
        }
    }
    if check(&opts) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[derive(Default)]
struct Options {
    fast: bool,
    list: bool,
    oracle: Option<PathBuf>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits in the workspace root")
        .to_path_buf()
}

/// name, skipped by --fast, one line on what it is for
const STEPS: &[(&str, bool, &str)] = &[
    (
        "Format",
        false,
        "cargo fmt --all --check: what CI checks first",
    ),
    (
        "Lint",
        true,
        "cargo clippy --workspace --all-targets -D warnings",
    ),
    (
        "Build wiring",
        false,
        "every .rs file is reached from a target, so its tests run",
    ),
    (
        "Panel registry",
        false,
        "the files that had their own panel list still read the registry",
    ),
    (
        "Tests",
        false,
        "cargo test --workspace: every ported suite, counted",
    ),
    (
        "Oracle",
        false,
        "with --oracle: rebuild the C++ oracle and diff the golden files",
    ),
];

fn check(opts: &Options) -> bool {
    if opts.list {
        for (name, slow, what) in STEPS {
            println!(
                "  {name:<15} {:<9} {what}",
                if *slow { "(slow)" } else { "" }
            );
        }
        return true;
    }
    let root = root();
    let mut failed: Vec<&str> = Vec::new();

    section("Format");
    if !quiet(&root, &["fmt", "--all", "--check"], "formatted") {
        println!("  run `cargo fmt --all`");
        failed.push("Format");
    }

    section("Lint");
    if opts.fast {
        println!("  skipped (--fast)");
    } else if !quiet(
        &root,
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--quiet",
            "--",
            "-D",
            "warnings",
        ],
        "no warnings",
    ) {
        failed.push("Lint");
    }

    // A file no `mod` names is not compiled, and its tests never run: the
    // cargo version of a source missing from a CMakeLists.
    section("Build wiring");
    let (crates, orphans, missing) = wiring_all(&root);
    for (file, name) in &missing {
        println!("  {}: `mod {name};` names no file", rel(&root, file));
    }
    for file in &orphans {
        println!(
            "  FAIL  {} is not reached by any `mod`, so it is never built",
            rel(&root, file)
        );
    }
    if orphans.is_empty() && missing.is_empty() {
        println!("  {crates} crates, every source file is part of a target");
    } else {
        failed.push("Build wiring");
    }

    section("Panel registry");
    let problems = consumers::check(&root);
    for p in &problems {
        println!("  FAIL  {p}");
    }
    if problems.is_empty() {
        println!(
            "  {} consumers reading the registry (id -> widget is checked by caspar-ui's tests)",
            consumers::CONSUMERS.len()
        );
    } else {
        failed.push("Panel registry");
    }

    section("Tests");
    // --no-fail-fast: one failing binary must not hide the counts of the rest.
    let mut test_args = vec!["test", "--workspace", "--no-fail-fast"];
    if opts.fast {
        // Doc tests compile one binary per example: most of the time, few of the checks.
        test_args.extend(["--lib", "--bins", "--tests", "--examples"]);
    }
    let started = Instant::now();
    let counts = run_tests(&root, &test_args);
    match counts {
        Some(c) => {
            println!(
                "  {} passed, {} failed, {} ignored, in {} test binaries   {:.0}s",
                c.passed,
                c.failed,
                c.ignored,
                c.binaries,
                started.elapsed().as_secs_f64()
            );
            for line in &c.failures {
                println!("        FAIL  {line}");
            }
            if !c.ok {
                failed.push("Tests");
            }
        }
        None => {
            println!("  DID NOT RUN (the build failed; see above)");
            failed.push("Tests");
        }
    }

    if let Some(original) = &opts.oracle {
        section("Oracle");
        if !oracle(&root, original) {
            failed.push("Oracle");
        }
    }

    println!();
    if failed.is_empty() {
        println!("Everything passed.");
        true
    } else {
        println!("Failed: {}", failed.join(", "));
        false
    }
}

fn section(name: &str) {
    println!();
    println!("{name}");
    let _ = std::io::stdout().flush();
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

/// Run a cargo command, show its output only if it fails.
fn quiet(root: &Path, args: &[&str], ok_line: &str) -> bool {
    let out = cargo().args(args).current_dir(root).output();
    match out {
        Ok(o) if o.status.success() => {
            println!("  {ok_line}");
            true
        }
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout) + String::from_utf8_lossy(&o.stderr);
            let lines: Vec<&str> = text.lines().collect();
            // Enough to see the problem; the command is printed to get the rest.
            for line in lines.iter().take(40) {
                println!("  {line}");
            }
            if lines.len() > 40 {
                println!(
                    "  ... {} more lines: cargo {}",
                    lines.len() - 40,
                    args.join(" ")
                );
            }
            false
        }
        Err(e) => {
            println!("  could not run cargo: {e}");
            false
        }
    }
}

fn wiring_all(root: &Path) -> (usize, Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let mut orphans = Vec::new();
    let mut missing = Vec::new();
    let mut crates: Vec<PathBuf> = fs::read_dir(root.join("crates"))
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.join("Cargo.toml").is_file())
                .collect()
        })
        .unwrap_or_default();
    crates.push(root.join("xtask"));
    crates.sort();
    for k in &crates {
        let r = wiring::check_crate(k);
        orphans.extend(r.orphans);
        missing.extend(r.missing);
    }
    (crates.len(), orphans, missing)
}

#[derive(Debug, Default, PartialEq)]
struct Counts {
    passed: u64,
    failed: u64,
    ignored: u64,
    binaries: u64,
    failures: Vec<String>,
    ok: bool,
}

/// Add up libtest's `test result:` lines and collect the names it lists as
/// failed. `None` if nothing ran (a build error).
fn tally(output: &str) -> Option<Counts> {
    let mut c = Counts::default();
    let mut in_failures = false;
    for line in output.lines() {
        let line = line.trim_end();
        if let Some(rest) = line.strip_prefix("test result: ") {
            c.binaries += 1;
            for part in rest.split(['.', ';']) {
                let mut words = part.split_whitespace();
                if let (Some(n), Some(what)) = (words.next(), words.next()) {
                    if let Ok(n) = n.parse::<u64>() {
                        match what {
                            "passed" => c.passed += n,
                            "failed" => c.failed += n,
                            "ignored" => c.ignored += n,
                            _ => {}
                        }
                    }
                }
            }
            in_failures = false;
        } else if line == "failures:" {
            in_failures = true;
        } else if in_failures {
            if let Some(name) = line.strip_prefix("    ") {
                let is_name = !name.is_empty()
                    && name
                        .chars()
                        .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == ':');
                if is_name && !c.failures.iter().any(|f| f == name) {
                    c.failures.push(name.to_string());
                }
            }
        }
    }
    if c.binaries == 0 {
        None
    } else {
        Some(c)
    }
}

/// Run the tests, streaming cargo's build progress so a long build does not
/// look like a hang, and keeping the test output to count it.
fn run_tests(root: &Path, args: &[&str]) -> Option<Counts> {
    let child = cargo()
        .args(args)
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            println!("  could not run cargo: {e}");
            return None;
        }
    };
    let stderr = child.stderr.take().unwrap();
    let errs = std::thread::spawn(move || {
        let mut keep = String::new();
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            // Build errors and panics matter; "Compiling x" and "Running y" do not.
            let t = line.trim_start();
            if t.starts_with("Compiling")
                || t.starts_with("Running")
                || t.starts_with("Doc-tests")
                || t.starts_with("Finished")
            {
                continue;
            }
            keep.push_str(&line);
            keep.push('\n');
        }
        keep
    });
    let mut out = String::new();
    for line in BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
    {
        out.push_str(&line);
        out.push('\n');
    }
    let status = child.wait().ok();
    let errs = errs.join().unwrap_or_default();
    let ok = status.is_some_and(|s| s.success());
    let counts = tally(&out);
    if counts.is_none() || !ok {
        // Show why: the build error, or the failing tests' own output.
        for line in errs.lines().filter(|l| !l.trim().is_empty()).take(60) {
            println!("  {line}");
        }
    }
    counts.map(|mut c| {
        c.ok = ok && c.failed == 0;
        c
    })
}

/// Rebuild the oracle against a checkout of the original and report any
/// golden file that changed: a changed golden file is a change in the
/// original's behaviour, and needs reading before it is committed.
fn oracle(root: &Path, original: &Path) -> bool {
    if !original.join("src").is_dir() {
        println!(
            "  {} is not a casparcg-client checkout (no src/)",
            original.display()
        );
        return false;
    }
    let status = Command::new("bash")
        .arg(root.join("oracle/build.sh"))
        .arg(original)
        .current_dir(root)
        .status();
    if !status.is_ok_and(|s| s.success()) {
        println!("  oracle/build.sh failed (Qt 6 headers installed? see oracle/README.md)");
        return false;
    }
    let out = Command::new("git")
        .args(["status", "--porcelain", "--", "crates", "oracle"])
        .current_dir(root)
        .output();
    let Ok(out) = out else {
        println!("  could not run git");
        return false;
    };
    let changed: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains("golden") || l.contains("ORIGINAL_COMMIT"))
        .map(str::to_string)
        .collect();
    if changed.is_empty() {
        println!("  golden files match the original");
        true
    } else {
        for line in &changed {
            println!("  CHANGED {line}");
        }
        println!("  the original behaves differently now: read the diff, then commit or port it");
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: &str = "\
running 2 tests
test a::b ... ok
test a::c ... FAILED

failures:

---- a::c stdout ----
thread 'a::c' panicked at src/a.rs:3:5:
boom

failures:
    a::c
    \"/some/path.rs\",

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

running 3 tests
test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s
";

    #[test]
    fn tally_adds_every_binary_and_names_the_failures() {
        let c = tally(RUN).unwrap();
        assert_eq!((c.passed, c.failed, c.ignored, c.binaries), (3, 1, 1, 2));
        assert_eq!(c.failures, ["a::c"]);
    }

    #[test]
    fn nothing_counted_is_a_build_failure_not_a_pass() {
        assert_eq!(tally("error[E0425]: cannot find value `x`\n"), None);
    }

    #[test]
    fn every_step_is_listed() {
        let names: Vec<&str> = STEPS.iter().map(|s| s.0).collect();
        assert_eq!(
            names,
            [
                "Format",
                "Lint",
                "Build wiring",
                "Panel registry",
                "Tests",
                "Oracle"
            ]
        );
    }

    /// The workspace itself: no source file left out of its crate. This is
    /// what makes `cargo test` alone enough to catch it, without the xtask.
    #[test]
    fn workspace_has_no_orphan_sources() {
        let (_, orphans, _) = wiring_all(&root());
        assert!(orphans.is_empty(), "never built: {orphans:#?}");
    }
}
