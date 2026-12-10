//! Help -> Collect a Bug Report. Ported from src/Widgets/BugReport.{h,cpp}.
//!
//! Everything an operator was asked to gather by hand after a crash, gathered
//! into one folder on the desktop and zipped: the log for today and yesterday,
//! a redacted copy of the database, the Windows crash records for this client,
//! the newest Windows Error Reporting folder for it, recent crash dumps, and
//! about.txt. Nothing is sent anywhere; the operator sends the zip.

use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use chrono::{Local, NaiveDateTime};

use crate::host::{ClientFacts, Devices};
use crate::platform;
use caspar_common::bug_report_rules as rules;

/// wevtutil and Compress-Archive are quick; longer than this is a bigger
/// problem than the report.
pub const TOOL_TIMEOUT: Duration = Duration::from_secs(60);

/// How many recent application-log faults to read before filtering ours.
pub const CRASH_EVENTS_TO_READ: usize = 60;

/// Where things are. `BugReportEnv::current()` reads the real places; tests
/// point it at a temporary folder.
#[derive(Clone, Debug)]
pub struct BugReportEnv {
    /// `~/.CasparCG/Client`: the logs folder and the database.
    pub data_folder: String,
    /// Where the report folder is made.
    pub desktop: String,
    /// The live database, for `VACUUM INTO`.
    pub database: String,
    /// The time the report is stamped with.
    pub now: NaiveDateTime,
}

impl BugReportEnv {
    /// The real places, and the time now.
    pub fn current() -> Self {
        let data_folder = format!("{}/.CasparCG/Client", platform::home_path());
        let desktop = platform::desktop_location();
        BugReportEnv {
            database: format!("{data_folder}/Database.s3db"),
            data_folder,
            desktop: if desktop.is_empty() {
                platform::home_path()
            } else {
                desktop
            },
            now: Local::now().naive_local(),
        }
    }
}

/// What collect() made, and one line per thing collected or skipped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collected {
    /// The zip, or the folder when zipping was not possible; empty with
    /// `error` when nothing could be written at all.
    pub result: String,
    /// Why nothing could be written, when nothing could.
    pub error: String,
    /// One line per thing collected or skipped.
    pub notes: Vec<String>,
}

/// Collects logs, settings (secrets left out), a database copy, crash dumps and system facts into a report folder, then zips it (`BugReport::collect`).
pub fn collect(
    env: &BugReportEnv,
    version_line: &str,
    devices: &dyn Devices,
    facts: &dyn ClientFacts,
) -> Collected {
    let mut collected = Collected::default();
    let folder = platform::file_path(&env.desktop, &rules::report_folder_name(env.now));

    if std::fs::create_dir_all(&folder).is_err() {
        collected.error = format!(
            "could not create {}",
            platform::to_native_separators(&folder)
        );
        return collected;
    }

    let notes = &mut collected.notes;
    copy_logs(env, &folder, notes);
    copy_database(env, &folder, notes);
    write_about(env, &folder, version_line, devices, facts, notes);
    write_crash_records(&folder, notes);
    copy_wer_report(&folder, notes);
    copy_crash_dumps(env, &folder, notes);

    let zip = zip_folder(&folder, notes);
    collected.result = if zip.is_empty() { folder } else { zip };
    collected
}

/// `QFile::copy`: never over an existing file.
fn copy_file(from: &str, to: &str) -> bool {
    !Path::new(to).exists() && Path::new(from).is_file() && std::fs::copy(from, to).is_ok()
}

fn copy_logs(env: &BugReportEnv, into: &str, notes: &mut Vec<String>) -> bool {
    let logs = format!("{}/Logs", env.data_folder);
    let mut copied = 0;
    for name in rules::log_file_names(env.now.date()) {
        let source = platform::file_path(&logs, &name);
        if !platform::exists(&source) {
            continue;
        }
        if copy_file(&source, &platform::file_path(into, &name)) {
            copied += 1;
        }
    }
    notes.push(if copied > 0 {
        format!("{copied} log file(s)")
    } else {
        "no log file for today or yesterday".to_string()
    });
    copied > 0
}

fn copy_database(env: &BugReportEnv, into: &str, notes: &mut Vec<String>) -> bool {
    let target = platform::file_path(into, "Database.s3db");

    // A consistent copy made by SQLite itself; a plain copy on an engine too
    // old for VACUUM INTO.
    let vacuumed = rusqlite::Connection::open_with_flags(
        &env.database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .and_then(|live| live.execute_batch(&format!("VACUUM INTO '{}'", target.replace('\'', "''"))))
    .is_ok();
    if !vacuumed && !copy_file(&format!("{}/Database.s3db", env.data_folder), &target) {
        notes.push("database: could not be copied".to_string());
        return false;
    }

    // Redacted on the copy, on its own connection.
    let redacted = match rusqlite::Connection::open(&target) {
        Ok(copy) => rules::redaction_statements()
            .iter()
            .all(|statement| copy.execute_batch(statement).is_ok()),
        Err(_) => false,
    };

    if !redacted {
        // Better no database than one with the tokens in it.
        let _ = std::fs::remove_file(&target);
        notes.push("database: left out, because its secrets could not be redacted".to_string());
        return false;
    }

    notes.push("database copy, tokens and keys redacted".to_string());
    true
}

fn on_off(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

fn yes_no(yes: bool) -> &'static str {
    if yes {
        "yes"
    } else {
        "no"
    }
}

/// about.txt's text.
pub fn about_text(
    version_line: &str,
    collected_at: &str,
    devices: &dyn Devices,
    facts: &dyn ClientFacts,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{version_line}");
    let _ = writeln!(out, "{} at run time", facts.toolkit_version());
    let _ = writeln!(out, "{}, {}", product_name(), std::env::consts::ARCH);
    let _ = writeln!(
        out,
        "Machine: {}",
        gethostname::gethostname().to_string_lossy()
    );
    let _ = writeln!(out, "Collected: {collected_at}");
    out.push('\n');

    out += "Servers\n";
    let all = devices.all();
    for device in &all {
        let _ = writeln!(
            out,
            "  {}  {}:{}  templates: {}  media: {}",
            device.name, device.address, device.port, device.template_path, device.media_path
        );
    }
    out.push('\n');

    out += "Preview\n";
    let _ = writeln!(out, "  legacy: {}", yes_no(facts.preview_legacy()));
    let _ = writeln!(
        out,
        "  stills from file: {}, movies: {}, templates: {}, audio meters: {}, autoplay: {}",
        on_off(facts.preview_stills_from_file()),
        on_off(facts.preview_movies()),
        on_off(facts.preview_templates()),
        on_off(facts.preview_audio_meters()),
        on_off(facts.preview_autoplay())
    );
    let _ = writeln!(out, "  OGraf: {}", on_off(facts.ograf_enabled()));
    out.push('\n');

    out += "Templates\n";
    let _ = writeln!(
        out,
        "  pull: {}  source: {}",
        on_off(facts.relay_enabled()),
        if facts.relay_url().is_empty() {
            "(none)".to_string()
        } else {
            facts.relay_source_label()
        }
    );
    let filter = facts.relay_pack_filter();
    let _ = writeln!(
        out,
        "  packs: {}",
        if filter.is_empty() {
            "(all)".to_string()
        } else {
            filter.join(", ")
        }
    );
    let _ = writeln!(out, "  master: {}", yes_no(facts.is_master()));
    let _ = writeln!(out, "  last poll: {}", facts.relay_last_summary());
    let _ = writeln!(
        out,
        "  push endpoint: {}",
        on_off(facts.template_push_enabled())
    );
    out.push('\n');

    // The largest templates: a 28 MB one explained a twenty-second hang once.
    out += "Largest templates\n";
    let mut sizes: Vec<(u64, String)> = Vec::new();
    for device in &all {
        if device.template_path.is_empty() {
            continue;
        }
        find_html(&device.template_path, &mut sizes);
    }
    sizes.sort_by_key(|s| std::cmp::Reverse(s.0));
    for (size, path) in sizes.iter().take(8) {
        let _ = writeln!(
            out,
            "  {} MB  {}",
            qtcompat::fmt_f(*size as f64 / (1024.0 * 1024.0), 1),
            path
        );
    }
    let _ = writeln!(out, "  ({} templates in all)", sizes.len());
    out
}

/// `QDirIterator(path, {"*.html"}, QDir::Files, Subdirectories)`.
fn find_html(folder: &str, out: &mut Vec<(u64, String)>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = platform::file_path(folder, &name);
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            find_html(&path, out);
        } else if name.to_lowercase().ends_with(".html")
            && (cfg!(windows) || name.ends_with(".html"))
        {
            out.push((meta.len(), path));
        }
    }
}

/// `QSysInfo::prettyProductName()`, near enough.
fn product_name() -> String {
    if cfg!(windows) {
        windows_product_name()
    } else if let Ok(release) = std::fs::read_to_string("/etc/os-release") {
        release
            .lines()
            .find_map(|l| l.strip_prefix("PRETTY_NAME="))
            .map(|v| v.trim_matches('"').to_string())
            .unwrap_or_else(|| std::env::consts::OS.to_string())
    } else {
        std::env::consts::OS.to_string()
    }
}

/// Qt 6.4 on Windows: "Windows 10" or "Windows 11" (by build number, since
/// the registry's ProductName says 10 on both), then " Version " and the
/// DisplayVersion (or the older ReleaseId) when there is one.
#[cfg(windows)]
#[allow(unsafe_code)] // RegGetValueW: see docs/unsafe.md
fn windows_product_name() -> String {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let key = crate::platform::windows::wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let read = |name: &str| -> Option<String> {
        let name = crate::platform::windows::wide(name);
        let mut buffer = [0u16; 256];
        let mut size = (buffer.len() * 2) as u32;
        // SAFETY: the key and value names are NUL-terminated UTF-16 that
        // outlive the call; `size` is the buffer's size in bytes, as
        // RegGetValueW takes it, and it writes no more than that (failing
        // with ERROR_MORE_DATA instead). The type out-pointer may be null.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != 0 {
            return None;
        }
        // `size` comes back in bytes, the NUL included.
        let units = (size as usize / 2).saturating_sub(1).min(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..units]))
    };
    let build: u32 = read("CurrentBuildNumber")
        .and_then(|b| b.trim().parse().ok())
        .unwrap_or(0);
    let mut name = if build >= 22000 {
        "Windows 11"
    } else {
        "Windows 10"
    }
    .to_string();
    if let Some(release) = read("DisplayVersion")
        .filter(|v| !v.is_empty())
        .or_else(|| read("ReleaseId").filter(|v| !v.is_empty()))
    {
        name.push_str(" Version ");
        name.push_str(&release);
    }
    name
}

#[cfg(not(windows))]
fn windows_product_name() -> String {
    "Windows".to_string()
}

fn write_about(
    env: &BugReportEnv,
    into: &str,
    version_line: &str,
    devices: &dyn Devices,
    facts: &dyn ClientFacts,
    notes: &mut Vec<String>,
) -> bool {
    let text = about_text(
        version_line,
        &env.now.format("%Y-%m-%dT%H:%M:%S").to_string(),
        devices,
        facts,
    );
    // QIODevice::Text: \n is \r\n on Windows.
    let text = if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text
    };
    if std::fs::write(platform::file_path(into, "about.txt"), text).is_err() {
        notes.push("about.txt: could not be written".to_string());
        return false;
    }
    notes.push("about.txt".to_string());
    true
}

/// Runs a tool, waits up to the timeout, and returns its standard output.
fn run_tool(program: &str, arguments: &[String]) -> Option<(Vec<u8>, i32)> {
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut out);
        out
    });
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = reader.join().unwrap_or_default();
                return Some((out, status.code().unwrap_or(-1)));
            }
            Ok(None) if started.elapsed() < TOOL_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                return None;
            }
        }
    }
}

/// The client's blocks out of wevtutil's text output.
pub fn client_events(all: &str) -> Vec<String> {
    all.split("\nEvent[")
        .filter(|block| !block.is_empty())
        .filter(|block| rules::is_client_event(block))
        .map(|block| format!("Event[{}", block.trim()))
        .collect()
}

fn write_crash_records(into: &str, notes: &mut Vec<String>) -> bool {
    if !cfg!(windows) {
        notes.push("windows-crash.txt: not on this platform".to_string());
        return false;
    }

    let arguments: Vec<String> = vec![
        "qe".into(),
        "Application".into(),
        "/q:*[System[(EventID=1000 or EventID=1001)]]".into(),
        "/rd:true".into(),
        format!("/c:{CRASH_EVENTS_TO_READ}"),
        "/f:text".into(),
    ];
    let Some((output, _)) = run_tool("wevtutil", &arguments) else {
        notes.push("windows-crash.txt: wevtutil did not answer".to_string());
        return false;
    };

    let all = platform::from_local_8bit(&output);
    let ours = client_events(&all);

    let mut text = if ours.is_empty() {
        format!(
            "No Windows crash record for the client among the last {CRASH_EVENTS_TO_READ} application faults. A client that was closed by hand, or that hung, leaves none.\n"
        )
    } else {
        format!("{}\n", ours.join("\n\n"))
    };
    text = text.replace('\n', "\r\n");
    if std::fs::write(platform::file_path(into, "windows-crash.txt"), text).is_err() {
        return false;
    }

    notes.push(if ours.is_empty() {
        "windows-crash.txt: no crash record for the client".to_string()
    } else {
        format!("windows-crash.txt: {} record(s)", ours.len())
    });
    true
}

fn modified(meta: &std::fs::Metadata) -> Option<NaiveDateTime> {
    meta.modified()
        .ok()
        .map(|t| chrono::DateTime::<Local>::from(t).naive_local())
}

fn copy_folder(from: &str, to: &str) -> bool {
    if std::fs::create_dir_all(to).is_err() {
        return false;
    }
    fn walk(from: &Path, to: &Path) {
        let Ok(entries) = std::fs::read_dir(from) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let target = to.join(entry.file_name());
            if path.is_dir() {
                walk(&path, &target);
            } else {
                let _ = std::fs::create_dir_all(to);
                if !target.exists() {
                    let _ = std::fs::copy(&path, &target);
                }
            }
        }
    }
    walk(Path::new(from), Path::new(to));
    true
}

fn copy_wer_report(into: &str, notes: &mut Vec<String>) -> bool {
    if !cfg!(windows) {
        return false;
    }
    let archive = format!(
        "{}/Microsoft/Windows/WER/ReportArchive",
        std::env::var("ProgramData").unwrap_or_default()
    );
    let Ok(entries) = std::fs::read_dir(&archive) else {
        notes.push("WER report: none".to_string());
        return false;
    };

    // QDir::Time: newest first.
    let mut folders: Vec<(Option<NaiveDateTime>, String, String)> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((
                modified(&meta),
                e.file_name().to_string_lossy().to_string(),
                e.path().to_string_lossy().to_string(),
            ))
        })
        .collect();
    folders.sort_by_key(|f| std::cmp::Reverse(f.0));

    let Some((when, _, path)) = folders
        .into_iter()
        .find(|(_, name, _)| rules::is_client_crash_folder(name))
    else {
        notes.push("WER report: none for the client".to_string());
        return false;
    };

    if !copy_folder(&path, &platform::file_path(into, "wer")) {
        notes.push("WER report: found but could not be copied".to_string());
        return false;
    }
    notes.push(format!(
        "WER report from {}",
        when.map(|w| w.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default()
    ));
    true
}

fn copy_crash_dumps(env: &BugReportEnv, into: &str, notes: &mut Vec<String>) -> bool {
    if !cfg!(windows) {
        notes.push("Crash dumps: not on this platform".to_string());
        return false;
    }
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let folder = platform::file_path(&platform::from_native_separators(&local), "CrashDumps");
    if local.is_empty() || !platform::is_dir(&folder) {
        notes.push("Crash dumps: none".to_string());
        return false;
    }
    collect_dumps(&folder, into, env.now, notes)
}

/// The dump choice and copy, separate from where the dumps are so it can be
/// tested anywhere.
pub fn collect_dumps(
    folder: &str,
    into: &str,
    now: NaiveDateTime,
    notes: &mut Vec<String>,
) -> bool {
    let files: Vec<rules::DumpFile> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().is_file())
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .to_lowercase()
                        .ends_with(".dmp")
                })
                .filter_map(|e| {
                    let meta = e.metadata().ok()?;
                    Some(rules::DumpFile {
                        name: e.file_name().to_string_lossy().to_string(),
                        size: meta.len() as i64,
                        modified: modified(&meta),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut skipped = Vec::new();
    let chosen = rules::choose_dumps(files, now, Some(&mut skipped));
    for line in skipped {
        notes.push(format!("Crash dump left out: {line}"));
    }

    if chosen.is_empty() {
        notes.push("Crash dumps: none for the client in the last two weeks".to_string());
        return false;
    }

    let target = platform::file_path(into, "dumps");
    let _ = std::fs::create_dir_all(&target);

    let mut copied = false;
    for file in chosen {
        if copy_file(
            &platform::file_path(folder, &file.name),
            &platform::file_path(&target, &file.name),
        ) {
            copied = true;
            notes.push(format!(
                "Crash dump {} ({} MB, {})",
                file.name,
                (file.size / (1024 * 1024)).max(1),
                file.modified
                    .map(|m| m.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default()
            ));
        } else {
            notes.push(format!(
                "Crash dump {}: found but could not be copied",
                file.name
            ));
        }
    }
    copied
}

fn zip_folder(folder: &str, notes: &mut Vec<String>) -> String {
    if !cfg!(windows) {
        notes.push("not zipped - send the folder".to_string());
        return String::new();
    }
    let zip = format!("{folder}.zip");
    let arguments: Vec<String> = vec![
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-Command".into(),
        format!(
            "Compress-Archive -Path '{}\\*' -DestinationPath '{}' -Force",
            platform::to_native_separators(folder),
            platform::to_native_separators(&zip)
        ),
    ];
    match run_tool("powershell", &arguments) {
        Some((_, 0)) if platform::exists(&zip) => {
            notes.push("zipped".to_string());
            zip
        }
        _ => {
            notes.push("not zipped - send the folder".to_string());
            String::new()
        }
    }
}

/// The message the dialog shows once collect() is done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// Whether it is a warning rather than information.
    pub warning: bool,
    /// The message's main text.
    pub text: String,
    /// The message's detail text.
    pub informative: String,
    /// Open Folder opens this.
    pub folder: String,
}

/// The message for what [`collect`] made.
pub fn shown(collected: &Collected) -> Shown {
    if collected.result.is_empty() {
        return Shown {
            warning: true,
            text: format!("Nothing could be collected: {}", collected.error),
            informative: String::new(),
            folder: String::new(),
        };
    }
    Shown {
        warning: false,
        text: format!(
            "Collected to\n{}",
            platform::to_native_separators(&collected.result)
        ),
        informative: format!(
            "Send that file with a line on what you were doing when it happened.\n\nTokens, API keys and passwords were removed from the database copy.\n\n{}",
            collected.notes.join("\n")
        ),
        folder: platform::absolute_dir(&collected.result),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: updater/qfile-copy-semantics-copy-never-overwrites
    #[test]
    fn a_copy_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from.txt");
        let to = dir.path().join("to.txt");
        std::fs::write(&from, "new").unwrap();
        std::fs::write(&to, "old").unwrap();
        let (from, to) = (from.to_str().unwrap(), to.to_str().unwrap());
        assert!(!copy_file(from, to), "the step fails");
        assert_eq!(std::fs::read_to_string(to).unwrap(), "old");
        std::fs::remove_file(to).unwrap();
        assert!(copy_file(from, to));
        assert_eq!(std::fs::read_to_string(to).unwrap(), "new");
    }

    // difference: updater/operating-system-line-about-txt-approximated
    #[cfg(not(windows))]
    #[test]
    fn the_os_line_is_os_releases_pretty_name() {
        let name = product_name();
        assert!(!name.is_empty());
        match std::fs::read_to_string("/etc/os-release") {
            Ok(release) => {
                if let Some(pretty) = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")) {
                    assert_eq!(name, pretty.trim_matches('"'));
                }
            }
            Err(_) => assert_eq!(name, std::env::consts::OS),
        }
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    /// Exercises RegGetValueW: the values are read in full, with no NUL.
    // difference: updater/operating-system-line-about-txt-approximated
    #[test]
    fn windows_product_name_is_read_from_the_registry() {
        let name = windows_product_name();
        assert!(name.starts_with("Windows 1"), "{name:?}");
        assert!(name.contains(" Version "), "{name:?}");
        assert!(!name.contains('\0'), "{name:?}");
    }
}
