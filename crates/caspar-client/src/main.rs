#![cfg_attr(windows, windows_subsystem = "windows")]
//! CasparCG Client: the application entry (`src/Shell/Main.cpp`).
//!
//! Ported so far: App Nap off on macOS, the command line, the window, the
//! fullscreen start, the database (`--sqlitepath`, `--dbmemory`,
//! `~/.CasparCG/Client/Database.s3db`), the log file with its retention and
//! crash records (`caspar-log`), the startup guard and its safe start prompt,
//! and the library, device, OSC and GPI managers (`caspar_core::ClientCore`,
//! `caspar_ui::services`).
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]

use std::process::ExitCode;

// A panic in a panel is caught so playout carries on (caspar_ui::panel_guard);
// with `abort` it would end the process. See docs/panics.md.
#[cfg(panic = "abort")]
compile_error!("caspar-client must be built with panic = \"unwind\" (docs/panics.md)");

#[cfg(target_os = "macos")]
#[allow(unsafe_code)] // endActivity: see docs/unsafe.md
mod app_nap;

use std::path::PathBuf;

use caspar_common::startup_guard::Last;
use caspar_core::client::{client_directory, database_location, home_dir, DatabaseSource};
use caspar_ui::shell::{version, APPLICATION_NAME};
use caspar_ui::startup::{self, StartupGuard};

/// `CommandLineArgs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct CommandLineArgs {
    rundown: Option<String>,
    sqlitepath: Option<String>,
    dbmemory: bool,
    fullscreen: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Parsed {
    Ok(CommandLineArgs),
    Error(String),
    Version,
    Help,
}

/// `QCoreApplication::applicationVersion()`: `"2.3.1.<commit>"`, which
/// `--version` prints after the name, as the C++ client's `showVersion` does.
fn application_version() -> String {
    version::application_version()
}

/// The options of `parseCommandLine`, in its order and wording.
const HELP: &str = "Options:
  -?, -h, --help               Displays help on commandline options.
  --help-all                   Displays help including Qt specific options.
  -v, --version                Displays version information.
  -f, --fullscreen             Start application in fullscreen.
  -m, --dbmemory               Use SQLite in memory database.
  -r, --rundown <rundown>      The rundown path.
  -t, --sqlitepath <sqlitepath>  The SQLite database path.
";

/// `parseCommandLine`, with `QCommandLineParser`'s rules: short options take
/// their value from the next argument or glued on (`-rfile`), long ones from
/// the next argument or after `=`; an unknown option is an error.
fn parse(args: &[String]) -> Parsed {
    let mut out = CommandLineArgs::default();
    let mut help = false;
    let mut version = false;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        i += 1;
        let (name, inline): (&str, Option<String>) = if let Some(long) = arg.strip_prefix("--") {
            match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            }
        } else if let Some(short) = arg.strip_prefix('-') {
            if short.is_empty() {
                continue;
            }
            let (head, rest) = short.split_at(short.chars().next().map_or(0, char::len_utf8));
            (head, (!rest.is_empty()).then(|| rest.to_string()))
        } else {
            // Positional arguments are not declared; Qt ignores them.
            continue;
        };
        let mut value = || -> Result<String, String> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            if i < args.len() {
                i += 1;
                return Ok(args[i - 1].clone());
            }
            Err(format!("Missing value after '{arg}'."))
        };
        match name {
            "f" | "fullscreen" => out.fullscreen = true,
            "m" | "dbmemory" => out.dbmemory = true,
            "r" | "rundown" => match value() {
                Ok(v) => out.rundown = Some(v),
                Err(e) => return Parsed::Error(e),
            },
            "t" | "sqlitepath" => match value() {
                Ok(v) => out.sqlitepath = Some(v),
                Err(e) => return Parsed::Error(e),
            },
            "h" | "?" | "help" | "help-all" => help = true,
            "v" | "version" => version = true,
            other => return Parsed::Error(format!("Unknown option '{other}'.")),
        }
    }
    // Qt checks version before help.
    if version {
        Parsed::Version
    } else if help {
        Parsed::Help
    } else {
        Parsed::Ok(out)
    }
}

/// `loadDatabase`: in memory with `--dbmemory`, else `--sqlitepath`, else
/// `~/.CasparCG/Client/Database.s3db`.
fn database_source(args: &CommandLineArgs, home: PathBuf) -> DatabaseSource {
    if args.dbmemory {
        DatabaseSource::Memory
    } else {
        DatabaseSource::File(database_location(&home, args.sqlitepath.as_deref()))
    }
}

/// `alive` of `main`: another process of this executable with that id.
/// Process lists are read on Windows only, as `ServerProcessControl` reads
/// them; elsewhere no other process counts as alive.
fn client_alive(pid: u32) -> bool {
    let Some(exe_name) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.file_name().map(|n| n.to_string_lossy().into_owned()))
    else {
        return false;
    };
    caspar_updater::process_control::running_named(&exe_name)
        .iter()
        .any(|process| process.pid == pid)
}

/// `QGuiApplication::queryKeyboardModifiers().testFlag(Qt::ShiftModifier)`
/// before any window exists. Only Windows can say; elsewhere it is false.
#[allow(unsafe_code)] // GetAsyncKeyState: see docs/unsafe.md
fn shift_held() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
        // SAFETY: GetAsyncKeyState takes a virtual key code by value, has no
        // pointers and no preconditions; it returns 0 when it cannot tell.
        (unsafe { GetAsyncKeyState(i32::from(VK_SHIFT)) } as u16 & 0x8000) != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// The startup guard of `main`: read the markers, offer a safe start after a
/// start that never finished (Shift asks for one outright), log what was
/// found and write the starting marker. Returns the guard, whether this is a
/// safe start, and what the last run left.
fn startup_check(home: &std::path::Path) -> (StartupGuard, bool, Last) {
    let guard = StartupGuard::new(&client_directory(home));
    let last = guard.judge(client_alive);

    let mut safe = shift_held();
    if !safe && last == Last::StartFailed {
        safe = startup::ask_safe_start();
    }
    if safe {
        log::warn!("{}", startup::safe_start_log_line());
    }
    if last == Last::DidNotClose {
        log::warn!("The last session did not close normally");
    }
    guard.begin();
    (guard, safe, last)
}

fn show_help(program: &str) {
    println!("Usage: {program} [options]\n\n{HELP}");
}

fn main() -> ExitCode {
    // `QElapsedTimer startClock`: the startup line counts from here.
    caspar_ui::frame_stats::mark_process_start();
    // `AppNap appNap;` on Q_OS_MAC: held until main returns.
    #[cfg(target_os = "macos")]
    let _app_nap = app_nap::AppNap::new();

    let args: Vec<String> = std::env::args().collect();
    let program = args
        .first()
        .cloned()
        .unwrap_or_else(|| "caspar-client".into());
    // qInstallMessageHandler(messageHandler): the daily log file, and the
    // panic hook and crash dumps (caspar-log).
    caspar_log::init(&home_dir());
    caspar_log::crash::install();
    // The release tag a crash report's frames are read against
    // (`cargo xtask symbolicate`; docs/crash-reports.md).
    caspar_log::frames::set_release(&format!(
        "v{}.{}.{}-{}",
        version::MAJOR,
        version::MINOR,
        version::REVISION,
        version::DEV_BUILD_ID
    ));

    log::debug!("Starting {APPLICATION_NAME} {}", application_version());

    let args = match parse(&args[1..]) {
        Parsed::Ok(args) => args,
        Parsed::Error(error) => {
            log::error!("Unable to parse command line: {error}");
            show_help(&program);
            return ExitCode::SUCCESS;
        }
        Parsed::Version => {
            println!("{APPLICATION_NAME} {}", application_version());
            return ExitCode::SUCCESS;
        }
        Parsed::Help => {
            show_help(&program);
            return ExitCode::SUCCESS;
        }
    };

    let home = home_dir();
    let (guard, safe_start, last) = startup_check(&home);

    let database = database_source(&args, home);

    let options = caspar_ui::Options {
        config: None,
        safe_start,
        fullscreen: args.fullscreen,
        rundown: args.rundown,
        demo: false,
        database: Some(database),
        startup: Some(guard.clone()),
        did_not_close: last == Last::DidNotClose,
        start_commands: Vec::new(),
    };
    let result = caspar_ui::run(options);
    // The window and the QProcess children it owned are gone with
    // `main`'s scope in the original: nothing the client started is left
    // running, whichever way the window ended.
    caspar_ui::shutdown::kill_children();
    // Reports of panics caught while the window ran go in the log first.
    caspar_log::crash::flush();
    match result {
        Ok(()) => {
            // Closed normally.
            guard.closed();
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Parsed {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    // difference: ui/holding-shift-asks-safe-start-windows
    #[test]
    fn shift_asks_for_a_safe_start_on_windows_only() {
        // Nothing can hold Shift in CI; off Windows nothing is even asked.
        if !cfg!(windows) {
            assert!(!shift_held());
        }
    }

    // difference: ui/another-running-client-recognised-windows-only
    #[test]
    fn another_running_client_is_recognised_on_windows_only() {
        // This test's own process runs this executable: on Windows its id is
        // found in the process list, elsewhere no list is read.
        assert_eq!(client_alive(std::process::id()), cfg!(windows));
        assert!(!client_alive(u32::MAX));
    }

    #[test]
    fn no_arguments_is_a_normal_start() {
        assert_eq!(p(&[]), Parsed::Ok(CommandLineArgs::default()));
    }

    #[test]
    fn short_and_long_forms() {
        let expected = CommandLineArgs {
            rundown: Some("show.xml".into()),
            sqlitepath: Some("/tmp/db.s3db".into()),
            dbmemory: true,
            fullscreen: true,
        };
        assert_eq!(
            p(&["-f", "-m", "-r", "show.xml", "-t", "/tmp/db.s3db"]),
            Parsed::Ok(expected.clone())
        );
        assert_eq!(
            p(&[
                "--fullscreen",
                "--dbmemory",
                "--rundown=show.xml",
                "--sqlitepath",
                "/tmp/db.s3db"
            ]),
            Parsed::Ok(expected)
        );
    }

    #[test]
    fn glued_short_value() {
        let Parsed::Ok(args) = p(&["-rshow.xml"]) else {
            panic!()
        };
        assert_eq!(args.rundown.as_deref(), Some("show.xml"));
    }

    #[test]
    fn the_database_is_where_load_database_puts_it() {
        let home = PathBuf::from("/home/op");
        let Parsed::Ok(args) = p(&[]) else { panic!() };
        assert_eq!(
            database_source(&args, home.clone()),
            DatabaseSource::File("/home/op/.CasparCG/Client/Database.s3db".into())
        );
        let Parsed::Ok(args) = p(&["-t", "/tmp/x.s3db"]) else {
            panic!()
        };
        assert_eq!(
            database_source(&args, home.clone()),
            DatabaseSource::File("/tmp/x.s3db".into())
        );
        let Parsed::Ok(args) = p(&["-m", "-t", "/tmp/x.s3db"]) else {
            panic!()
        };
        assert_eq!(database_source(&args, home), DatabaseSource::Memory);
    }

    #[test]
    fn help_version_and_errors() {
        assert_eq!(p(&["--help"]), Parsed::Help);
        assert_eq!(p(&["-?"]), Parsed::Help);
        assert_eq!(p(&["-v", "-h"]), Parsed::Version);
        assert!(matches!(p(&["--nope"]), Parsed::Error(_)));
        assert!(matches!(p(&["-r"]), Parsed::Error(_)));
    }

    #[test]
    fn version_names_the_commit_as_the_cpp_client_does() {
        assert_eq!(
            application_version(),
            format!("2.3.1.{}", version::BUILD_VERSION)
        );
    }
}
