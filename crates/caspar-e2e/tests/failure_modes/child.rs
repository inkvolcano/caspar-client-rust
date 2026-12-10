//! Runs one test again in a process of its own, for what must not touch the
//! rest of the run: a file size limit (the full disk) or the environment.

use std::process::Command;

const VARIABLE: &str = "CASPAR_FAILURE_MODES_CHILD";

/// True in the child started by [`run`] for `test`.
pub fn is_child(test: &str) -> bool {
    std::env::var(VARIABLE).is_ok_and(|v| v == test)
}

/// Runs the test named `test` (its path in this binary) alone in a new
/// process with `env` set, and returns what it printed. Panics if it failed.
pub fn run(test: &str, env: &[(&str, &str)]) -> String {
    let exe = std::env::current_exe().unwrap();
    let mut command = Command::new(exe);
    command
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(VARIABLE, test);
    for (name, value) in env {
        command.env(name, value);
    }
    let output = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "child {test} failed:\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("1 passed"),
        "child {test} did not run:\n{stdout}"
    );
    stdout
}

/// What the child printed after each `prefix`, to the end of the line. (The
/// harness writes "test <name> ... " in front of the first line.)
pub fn said<'a>(stdout: &'a str, prefix: &str) -> Vec<&'a str> {
    stdout
        .lines()
        .filter_map(|l| l.find(prefix).map(|at| &l[at + prefix.len()..]))
        .collect()
}
