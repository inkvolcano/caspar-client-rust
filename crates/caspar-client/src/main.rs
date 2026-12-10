#![cfg_attr(windows, windows_subsystem = "windows")]
//! CasparCG Client: the application entry (`src/Shell/Main.cpp`).
//!
//! Ported so far: App Nap off on macOS, the command line, the window, the
//! fullscreen start, the database (`--sqlitepath`, `--dbmemory`,
//! `~/.CasparCG/Client/Database.s3db`), the log file with its retention and
//! crash records (`caspar-log`), the startup guard and its safe start prompt,
//! and the library, device, OSC and GPI managers (`caspar_core::ClientCore`,
//! `caspar_ui::services`).
#![deny(missing_docs)]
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
use command_line::{parse, CommandLineArgs, Parsed};

#[allow(unsafe_code)] // MessageBoxW and the console checks: see docs/unsafe.md
mod command_line;

/// `QCoreApplication::applicationVersion()`: `"2.3.1.<commit>"`, which
/// `--version` prints after the name, as the C++ client's `showVersion` does.
fn application_version() -> String {
    version::application_version()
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
/// before any window exists: the keyboard as the platform plugin reads it
/// (Windows `GetAsyncKeyState`, Cocoa's modifier flags, xcb's
/// `QueryPointer` mask). Wayland cannot say, and Qt says no there too.
#[allow(unsafe_code)] // GetAsyncKeyState, CGEventSourceFlagsState: see docs/unsafe.md
fn shift_held() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
        // SAFETY: GetAsyncKeyState takes a virtual key code and reads state.
        (unsafe { GetAsyncKeyState(i32::from(VK_SHIFT)) } as u16 & 0x8000) != 0
    }
    #[cfg(target_os = "macos")]
    {
        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" {
            fn CGEventSourceFlagsState(state_id: i32) -> u64;
        }
        const COMBINED_SESSION_STATE: i32 = 0;
        const MASK_SHIFT: u64 = 0x0002_0000;
        // SAFETY: a pure query of the current modifier state.
        (unsafe { CGEventSourceFlagsState(COMBINED_SESSION_STATE) } & MASK_SHIFT) != 0
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{ConnectionExt, KeyButMask};
        let Ok((conn, screen)) = x11rb::connect(None) else {
            return false;
        };
        let Some(root) = conn.setup().roots.get(screen).map(|s| s.root) else {
            return false;
        };
        conn.query_pointer(root)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some_and(|reply| reply.mask.contains(KeyButMask::SHIFT))
    }
}

/// The startup guard of `main`: read the markers, log what was found and
/// write the starting marker, unless the window must ask first (then the
/// window writes it after the answer). Returns the guard, whether this is a safe start
/// (Shift held), whether the window must first ask for one (a start that
/// never finished), and what the last run left. The question itself is the
/// window's ([`caspar_ui::Options::ask_safe_start`]).
fn startup_check(home: &std::path::Path) -> (StartupGuard, bool, bool, Last) {
    let guard = StartupGuard::new(&client_directory(home));
    let last = guard.judge(client_alive);

    let safe = shift_held();
    let ask = !safe && last == Last::StartFailed;
    if safe {
        log::warn!("{}", startup::safe_start_log_line());
    }
    if last == Last::DidNotClose {
        log::warn!("The last session did not close normally");
    }
    // As Main.cpp, the markers are written once the question (if any) is
    // answered: while it is up, the last start's marker still says that
    // start failed, so a second launch asks too. The window writes them
    // after the answer.
    if !ask {
        guard.begin();
    }
    (guard, safe, ask, last)
}

fn main() -> ExitCode {
    // Started again to show Qt's own file dialog (caspar_ui::qt_file_dialog).
    if caspar_ui::qt_file_dialog::child_main() {
        return ExitCode::SUCCESS;
    }
    // `QElapsedTimer startClock`: the startup line counts from here.
    caspar_ui::frame_stats::mark_process_start();
    // `AppNap appNap;` on Q_OS_MAC: held until main returns.
    #[cfg(target_os = "macos")]
    let _app_nap = app_nap::AppNap::new();

    // QString::fromLocal8Bit of argv; what QApplication takes for itself
    // is gone before the parser sees it.
    let raw: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let program = raw
        .first()
        .cloned()
        .unwrap_or_else(|| "caspar-client".into());
    let args = command_line::strip_qt_arguments(raw.get(1..).unwrap_or(&[]));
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

    // Help, version and a bad command line all end the client with 0, as
    // `parser.showHelp()` / `showVersion()` exit(0).
    let args = match parse(&args) {
        Parsed::Ok(args) => args,
        Parsed::Error(error) => {
            log::error!("Unable to parse command line: {error}");
            command_line::show_message(&command_line::help_text(&program), true);
            return ExitCode::SUCCESS;
        }
        Parsed::Version => {
            command_line::show_message(&command_line::version_text(&application_version()), true);
            return ExitCode::SUCCESS;
        }
        Parsed::Help => {
            command_line::show_message(&command_line::help_text(&program), true);
            return ExitCode::SUCCESS;
        }
    };

    let home = home_dir();
    let (guard, safe_start, ask_safe_start, last) = startup_check(&home);
    // `startClock`: after the startup guard (the window restarts it after
    // the question, when there is one).
    let started_at = std::time::Instant::now();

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
        ask_safe_start,
        started_at: Some(started_at),
        no_system_emoji: false,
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
    fn version_has_four_parts() {
        assert_eq!(application_version().split('.').count(), 4);
    }
}
