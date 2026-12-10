//! The command line against the original: `tests/golden/command_line.golden`
//! is what Main.cpp's `parseCommandLine` and the `switch` after it do with
//! each case under Qt 6.4 on xcb (`oracle/command_line/build.sh`).
//!
//! Every case is replayed through the port's parser, and every case that
//! does not start the client (help, version, a bad command line) through the
//! real binary as well: its output, its exit code and its log line.

// The golden is Qt on xcb: Linux and the BSDs only.
#![cfg(all(unix, not(target_os = "macos")))]

// What main.rs imports for the file included below.
use caspar_ui::shell::APPLICATION_NAME;

#[allow(dead_code)]
#[path = "../src/command_line.rs"]
mod command_line;

use command_line::{help_text, parse, strip_qt_arguments_on, version_text, Parsed};

const GOLDEN: &str = include_str!("golden/command_line.golden");

struct Case {
    line: String,
    args: Vec<String>,
    /// What the oracle printed, the exit line left off.
    output: String,
    exit: i32,
}

fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    for block in GOLDEN.split("### ").skip(1) {
        let (line, rest) = block.split_once('\n').unwrap();
        let rest = rest.trim_end_matches('\n');
        let (output, exit) = rest.rsplit_once("exit ").unwrap();
        let args = if line.is_empty() {
            Vec::new()
        } else {
            line.split(' ')
                .map(|w| {
                    if w == "<empty>" {
                        String::new()
                    } else {
                        w.to_string()
                    }
                })
                .collect()
        };
        out.push(Case {
            line: line.to_string(),
            args,
            output: output.to_string(),
            exit: exit.trim().parse().unwrap(),
        });
    }
    out
}

/// The oracle's output for `parsed`, version "2.3.1.N/A".
fn render(parsed: &Parsed) -> String {
    let opt = |v: &Option<String>| v.clone().unwrap_or_default();
    match parsed {
        Parsed::Ok(a) => format!(
            "OK rundown=[{}] sqlitepath=[{}] dbmemory={} fullscreen={}\n",
            opt(&a.rundown),
            opt(&a.sqlitepath),
            u8::from(a.dbmemory),
            u8::from(a.fullscreen)
        ),
        Parsed::Error(e) => format!("ERROR {e}\n{}", help_text("caspar-client")),
        Parsed::Version => version_text("2.3.1.N/A"),
        Parsed::Help => help_text("caspar-client"),
    }
}

#[test]
fn the_parser_matches_qt_on_every_case() {
    let cases = cases();
    assert!(cases.len() > 70, "golden has {} cases", cases.len());
    let mut failures = Vec::new();
    for case in &cases {
        let parsed = parse(&strip_qt_arguments_on(&case.args, ""));
        let got = render(&parsed);
        if got != case.output || case.exit != 0 {
            failures.push(format!(
                "### {}\n--- Qt\n{}--- port\n{}",
                case.line, case.output, got
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The cases that end before the window: through the binary, named
/// caspar-client as the oracle was.
#[test]
fn the_binary_answers_like_the_original() {
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    let home = std::env::temp_dir().join(format!("caspar-cli-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let mut checked = 0;
    for case in cases() {
        if case.output.starts_with("OK ") {
            continue;
        }
        let out = Command::new(env!("CARGO_BIN_EXE_caspar-client"))
            .arg0("caspar-client")
            .args(&case.args)
            .env("HOME", &home)
            .env_remove("QT_QPA_PLATFORM")
            .output()
            .unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        let mut expected = case.output.replace(
            "2.3.1.N/A",
            &format!("2.3.1.{}", caspar_ui::shell::version::BUILD_VERSION),
        );
        // The error goes to the log (qCritical), not to standard output.
        if let Some(rest) = expected.strip_prefix("ERROR ") {
            let (error, help) = rest.split_once('\n').unwrap();
            let line = format!("[C] Unable to parse command line: {error}");
            assert!(
                stderr.contains(&line),
                "### {}: no '{line}' in\n{stderr}",
                case.line
            );
            expected = help.to_string();
        }
        assert_eq!(stdout, expected, "### {}", case.line);
        assert_eq!(out.status.code(), Some(case.exit), "### {}", case.line);
        checked += 1;
    }
    assert!(checked > 20);
    // Nothing that ended at the command line touched the startup markers.
    let client = home.join(".CasparCG/Client");
    assert!(!client.join("starting.marker").exists());
    let _ = std::fs::remove_dir_all(&home);
}
