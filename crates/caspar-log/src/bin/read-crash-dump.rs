//! Port of `tools/read-crash-dump.ps1`: read a crash dump of the client -
//! where it crashed, by function and line.
//!
//! ```text
//! read-crash-dump --dump <file.dmp> --build 293 [--repo owner/repo] [--version 2.3.1]
//! ```
//!
//! The dump comes from `%LOCALAPPDATA%\CrashDumps` on the machine that
//! crashed, or from the "dumps" folder of a bug report (Help > Bug Report >
//! Collect a Bug Report). The build number is the one in that machine's
//! title bar.
//!
//! A dump only names functions when it is read with the exact .pdb of the
//! build that crashed, and a venue machine has none. Every release carries
//! them as `casparcg-client-<tag>-symbols.zip`; this fetches that and the
//! client package of the same release into `%TEMP%\casparcg-dumps\<tag>`
//! (once, then reused) and asks the Windows debugger (cdb, in the Windows
//! SDK's Debugging Tools) for the crashing thread's stack.
//!
//! Read-only: it changes nothing on this machine but that one cache folder.
#![deny(missing_docs)]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use caspar_log::crash::DEFAULT_EXE;

struct Args {
    dump: PathBuf,
    build: u32,
    repo: String,
    version: String,
}

const USAGE: &str =
    "usage: read-crash-dump --dump <file.dmp> --build <n> [--repo owner/repo] [--version 2.3.1]";

fn parse(args: &[String]) -> Result<Args, String> {
    let mut dump = None;
    let mut build = None;
    let mut repo = String::new();
    let mut version = "2.3.1".to_string();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let name = arg.trim_start_matches('-').to_ascii_lowercase();
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match name.as_str() {
            "dump" => dump = Some(PathBuf::from(value()?)),
            "build" => {
                let v = value()?;
                build = Some(v.parse().map_err(|_| format!("Not a build number: {v}"))?)
            }
            "repo" => repo = value()?,
            "version" => version = value()?,
            _ => return Err(format!("Unknown argument {arg}\n{USAGE}")),
        }
    }
    Ok(Args {
        dump: dump.ok_or(USAGE)?,
        build: build.ok_or(USAGE)?,
        repo,
        version,
    })
}

/// The release a build is in, and the two assets this needs from it.
#[derive(Debug, PartialEq, Eq)]
struct Release {
    tag: String,
    symbols_zip: String,
    client_zip: String,
}

fn release(version: &str, build: u32) -> Release {
    let tag = format!("v{version}-{build}");
    Release {
        symbols_zip: format!("casparcg-client-{tag}-symbols.zip"),
        client_zip: format!("casparcg-client-{tag}-windows.zip"),
        tag,
    }
}

/// `owner/repo` out of a GitHub remote URL.
fn repo_of(origin: &str) -> Option<String> {
    let origin = origin.trim();
    let at = origin.find("github.com")? + "github.com".len();
    let rest = origin[at..].strip_prefix([':', '/'])?;
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    (!rest.is_empty()).then(|| rest.to_string())
}

/// The release's symbols: the C++ client's `casparcg-client.pdb`, or the
/// Rust client's, which rustc names after the crate with `_`.
const PDB_NAMES: [&str; 3] = [
    "casparcg-client.pdb",
    "casparcg_client.pdb",
    "caspar_client.pdb",
];

fn has_symbols(cache: &Path) -> bool {
    PDB_NAMES.iter().any(|n| cache.join(n).exists())
}

/// cdb's banner and symbol-search chatter, left out of what is printed.
fn is_noise(line: &str) -> bool {
    [
        "NatVis",
        "***",
        "Symbol search",
        "Executable search",
        "Microsoft (R)",
        "Copyright",
    ]
    .iter()
    .any(|p| line.starts_with(p))
}

fn fail(message: &str) -> ExitCode {
    eprintln!("  ! {message}");
    ExitCode::from(1)
}

fn cdb() -> Option<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|base| PathBuf::from(base).join(r"Windows Kits\10\Debuggers\x64\cdb.exe"))
        .find(|p| p.exists())
}

fn unzip(zip: &Path, into: &Path) -> bool {
    // bsdtar, which Windows has carried since 1803, reads zip files.
    Command::new("tar")
        .arg("-xf")
        .arg(zip)
        .arg("-C")
        .arg(into)
        .status()
        .is_ok_and(|s| s.success())
}

fn copy_into(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            std::fs::create_dir_all(&target)?;
            copy_into(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut args = match parse(&raw) {
        Ok(a) => a,
        Err(e) => return fail(&e),
    };

    if !args.dump.exists() {
        return fail(&format!("No dump at {}.", args.dump.display()));
    }
    let Some(cdb) = cdb() else {
        return fail(
            "cdb.exe not found. Install 'Debugging Tools for Windows' from the Windows SDK.",
        );
    };
    if args.repo.is_empty() {
        if let Ok(out) = Command::new("git")
            .args(["remote", "get-url", "origin"])
            .output()
        {
            args.repo = repo_of(&String::from_utf8_lossy(&out.stdout)).unwrap_or_default();
        }
    }
    if args.repo.is_empty() {
        return fail("No -Repo given and no GitHub origin to take it from.");
    }

    let rel = release(&args.version, args.build);
    let cache = std::env::temp_dir().join("casparcg-dumps").join(&rel.tag);

    if !has_symbols(&cache) {
        let _ = std::fs::create_dir_all(&cache);
        println!("  fetching {} from {}...", rel.tag, args.repo);
        let fetched = Command::new("gh")
            .args([
                "release", "download", &rel.tag, "--repo", &args.repo, "--dir",
            ])
            .arg(&cache)
            .args([
                "--pattern",
                &rel.symbols_zip,
                "--pattern",
                &rel.client_zip,
                "--clobber",
            ])
            .status()
            .is_ok_and(|s| s.success());
        if !fetched {
            return fail(&format!(
                "Could not download {}. Releases before build 294 carry no symbols: use the .pdb kept in that build's release folder, with cdb -y.",
                rel.tag
            ));
        }
        unzip(&cache.join(&rel.symbols_zip), &cache);
        unzip(&cache.join(&rel.client_zip), &cache);

        // The package holds one folder named for the build; the debugger
        // wants the executable and its .pdb side by side.
        let inner = std::fs::read_dir(&cache).ok().and_then(|dir| {
            dir.filter_map(Result::ok)
                .map(|e| e.path())
                .find(|p| p.is_dir() && p.join(DEFAULT_EXE).exists())
        });
        if let Some(inner) = inner {
            let _ = copy_into(&inner, &cache);
        }
    }
    if !has_symbols(&cache) {
        return fail(&format!(
            "The symbols of {} did not unpack into {}.",
            rel.tag,
            cache.display()
        ));
    }

    println!(
        "  reading {} with the symbols of {}...",
        args.dump.display(),
        rel.tag
    );
    println!();

    // .lines -e: file and line beside each frame. .ecxr: the thread and
    // registers at the moment of the crash, not the thread that wrote the
    // dump. kn 30: its 30 nearest frames, numbered.
    let out = Command::new(cdb)
        .arg("-z")
        .arg(&args.dump)
        .arg("-y")
        .arg(format!("{};srv*", cache.display()))
        .arg("-i")
        .arg(&cache)
        .args(["-c", ".lines -e; .ecxr; kn 30; q"])
        .output();
    match out {
        Ok(out) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            for line in text.lines().filter(|l| !is_noise(l)) {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => fail(&format!("cdb did not run: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: log/tools-read-crash-dump-ps1-read
    #[test]
    fn release_names() {
        assert_eq!(
            release("2.3.1", 293),
            Release {
                tag: "v2.3.1-293".into(),
                symbols_zip: "casparcg-client-v2.3.1-293-symbols.zip".into(),
                client_zip: "casparcg-client-v2.3.1-293-windows.zip".into(),
            }
        );
    }

    #[test]
    fn repo_from_origin() {
        assert_eq!(
            repo_of("https://github.com/inkvolcano/casparcg-client.git\n").as_deref(),
            Some("inkvolcano/casparcg-client")
        );
        assert_eq!(repo_of("git@github.com:a/b").as_deref(), Some("a/b"));
        assert_eq!(repo_of("https://example.com/a/b"), None);
    }

    // difference: log/tools-read-crash-dump-ps1-read
    #[test]
    fn arguments() {
        let a = parse(&[
            "-Dump".into(),
            "x.dmp".into(),
            "-Build".into(),
            "293".into(),
        ])
        .unwrap();
        assert_eq!(a.build, 293);
        assert_eq!(a.version, "2.3.1");
        assert!(parse(&["--dump".into(), "x".into()]).is_err());
        assert!(parse(&["--build".into(), "x".into()]).is_err());
    }

    #[test]
    fn noise() {
        assert!(is_noise("Microsoft (R) Windows Debugger"));
        assert!(is_noise("*** WARNING: Unable to verify"));
        assert!(!is_noise(
            " # Child-SP          RetAddr               Call Site"
        ));
    }
}
