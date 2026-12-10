//! What is new since a published build, from what `CHANGES.md` gained since
//! then (port of `tools/release-notes.py`).
//!
//! ```text
//! release-notes --since-build 321 [--repo PATH] [--version-file PATH] [--changelog PATH]
//! ```
//!
//! Prints Markdown, or nothing when nothing was added. Paths are relative to
//! the repository, which defaults to the one the current directory is in.
#![deny(missing_docs)]

use std::path::PathBuf;
use std::process::{Command, ExitCode};

use caspar_docs::release_notes::{notes_since, CHANGELOG, VERSION_FILE};

const USAGE: &str =
    "usage: release-notes --since-build N [--repo PATH] [--version-file PATH] [--changelog PATH]";

fn toplevel() -> PathBuf {
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success());
    match out {
        Some(o) => PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()),
        None => PathBuf::from("."),
    }
}

fn main() -> ExitCode {
    let mut build = None;
    let mut repo = None;
    let mut version_file = VERSION_FILE.to_string();
    let mut changelog = CHANGELOG.to_string();

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) => (n.to_string(), Some(v.to_string())),
            None => (arg.clone(), None),
        };
        if name == "-h" || name == "--help" {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        let Some(value) = inline.or_else(|| args.next()) else {
            eprintln!("{USAGE}\nrelease-notes: {name} needs a value");
            return ExitCode::from(2);
        };
        match name.as_str() {
            "--since-build" => match value.parse::<u32>() {
                Ok(n) => build = Some(n),
                Err(_) => {
                    eprintln!(
                        "{USAGE}\nrelease-notes: --since-build: invalid int value: '{value}'"
                    );
                    return ExitCode::from(2);
                }
            },
            "--repo" => repo = Some(PathBuf::from(value)),
            "--version-file" => version_file = value,
            "--changelog" => changelog = value,
            _ => {
                eprintln!("{USAGE}\nrelease-notes: unrecognized argument: {name}");
                return ExitCode::from(2);
            }
        }
    }
    let Some(build) = build else {
        eprintln!("{USAGE}\nrelease-notes: the following arguments are required: --since-build");
        return ExitCode::from(2);
    };

    let repo = repo.unwrap_or_else(toplevel);
    let text = notes_since(&repo, &version_file, &changelog, build);
    if !text.is_empty() {
        println!("{text}");
    }
    ExitCode::SUCCESS
}
