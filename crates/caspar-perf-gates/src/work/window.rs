//! The real window: `startup_first_frame_ms`, `startup_rundown_2000_ms` and
//! the idle figures. The built `caspar-client` is started in a home folder of
//! its own, the way an operator starts it, and reports its first frame
//! through `CASPAR_PERF_FIRST_FRAME_FILE` (caspar-ui `src/perf.rs`).
//!
//! * Startup is timed here, from spawning the process to the file appearing:
//!   loading the program, the database, the layout and the window (and the
//!   rundown, when one is named), up to the first frame built. A first start
//!   that is not timed makes the database and is closed the normal way (the
//!   smoke test's quit file, caspar-ui `src/smoke.rs`); every timed start
//!   runs in a fresh copy of that home folder and is killed at its first
//!   frame, so it is a venue's every-day start and never a safe-mode start
//!   after an unclean exit, nor held up by a save prompt on the way out.
//! * Idle: started with the 2,000-item rundown, left alone past the start-up
//!   timers (What's New comes at 10 s), then CPU and memory are read over
//!   the idle period. No hook asks for frames in this run; the process is
//!   killed at the end and its home folder thrown away. The window's frame
//!   watchdog writes every frame over 50 ms to a file
//!   (`CASPARCG_FRAME_WATCHDOG_FILE`, caspar-log `watchdog`), and those of
//!   the idle period are counted.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::procstat;

/// The longest a start may take before the round fails.
const START_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a close may take.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(30);
/// Left alone this long before the idle period starts.
pub const SETTLE: Duration = Duration::from_secs(15);

/// The variable the smoke test's quit hook reads (caspar-ui `src/smoke.rs`).
const QUIT_FILE_VAR: &str = "CASPAR_SMOKE_QUIT_FILE";
/// The variable the first-frame hook reads (caspar-ui `src/perf.rs`).
const FIRST_FRAME_FILE_VAR: &str = "CASPAR_PERF_FIRST_FRAME_FILE";
/// The variable naming the frame watchdog's file (caspar-log `watchdog`).
const WATCHDOG_FILE_VAR: &str = "CASPARCG_FRAME_WATCHDOG_FILE";
/// What a line of that file starts with for a frame over the budget.
const LONG_FRAME_PREFIX: &str = "long frame:";

/// Whether a window can be opened here: on Linux, a display.
pub fn display_available() -> bool {
    if cfg!(target_os = "linux") {
        std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty())
            || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty())
    } else {
        true
    }
}

/// A client started in `home`.
struct Started {
    child: Child,
    first_frame: PathBuf,
    watchdog: PathBuf,
    quit: Option<PathBuf>,
    spawned: Instant,
}

fn start(
    client: &Path,
    home: &Path,
    rundown: Option<&Path>,
    quit_hook: bool,
    round: usize,
    env: &[(&str, String)],
) -> Result<Started, String> {
    let first_frame = home.join(format!("first-frame-{round}"));
    let watchdog = home.join(format!("frame-watchdog-{round}"));
    let quit = quit_hook.then(|| home.join(format!("quit-{round}")));
    for file in [Some(&first_frame), Some(&watchdog), quit.as_ref()]
        .into_iter()
        .flatten()
    {
        let _ = std::fs::remove_file(file);
    }
    let mut command = Command::new(client);
    if let Some(rundown) = rundown {
        command.arg("--rundown").arg(rundown);
    }
    command
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CASPAR_TEST_HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env(FIRST_FRAME_FILE_VAR, &first_frame)
        .env(WATCHDOG_FILE_VAR, &watchdog)
        .env_remove(QUIT_FILE_VAR)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(quit) = &quit {
        command.env(QUIT_FILE_VAR, quit);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    let spawned = Instant::now();
    let child = command
        .spawn()
        .map_err(|e| format!("{}: {e}", client.display()))?;
    Ok(Started {
        child,
        first_frame,
        watchdog,
        quit,
        spawned,
    })
}

impl Started {
    /// Waits for the first frame; milliseconds from spawning.
    fn first_frame(&mut self) -> Result<f64, String> {
        loop {
            if self.first_frame.exists() {
                return Ok(self.spawned.elapsed().as_secs_f64() * 1000.0);
            }
            if let Ok(Some(status)) = self.child.try_wait() {
                return Err(format!(
                    "the client exited before its first frame ({status})"
                ));
            }
            if self.spawned.elapsed() > START_TIMEOUT {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return Err(format!(
                    "no first frame within {} s",
                    START_TIMEOUT.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Closes it the normal way (the quit file), or kills it when it was
    /// started without the hook or does not close in time.
    fn close(mut self) -> Result<(), String> {
        let Some(quit) = &self.quit else {
            let _ = self.child.kill();
            let _ = self.child.wait();
            return Ok(());
        };
        std::fs::write(quit, b"").map_err(|e| e.to_string())?;
        let asked = Instant::now();
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => return Err(format!("the client closed with {status}")),
                Ok(None) if asked.elapsed() > CLOSE_TIMEOUT => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return Err(format!(
                        "the client did not close within {} s",
                        CLOSE_TIMEOUT.as_secs()
                    ));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

/// A home folder with its database made by a first, untimed start.
fn prepared_home(client: &Path, parent: &Path, name: &str) -> Result<PathBuf, String> {
    let home = parent.join(name);
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let mut first = start(client, &home, None, true, 0, &[])?;
    first.first_frame()?;
    first.close()?;
    for leftover in ["first-frame-0", "quit-0", "frame-watchdog-0"] {
        let _ = std::fs::remove_file(home.join(leftover));
    }
    Ok(home)
}

/// Copies a folder and everything in it.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// One timed start in a fresh copy of `template`.
fn timed_start(
    client: &Path,
    template: &Path,
    rundown: Option<&Path>,
    round: usize,
) -> Result<f64, String> {
    let home = template.with_file_name(format!("home-round-{round}"));
    let _ = std::fs::remove_dir_all(&home);
    copy_dir(template, &home).map_err(|e| e.to_string())?;
    let mut started = start(client, &home, rundown, false, round, &[])?;
    let ms = started.first_frame();
    let _ = started.close();
    let _ = std::fs::remove_dir_all(&home);
    ms
}

/// Start-up times: `rounds` starts with no rundown and `rounds` with the
/// rundown at `rundown`, alternating.
pub fn startup(
    client: &Path,
    dir: &Path,
    rundown: &Path,
    rounds: usize,
) -> Result<(Vec<f64>, Vec<f64>), String> {
    let template = prepared_home(client, dir, "home-startup")?;
    let mut plain = Vec::new();
    let mut with_rundown = Vec::new();
    // One of each untimed first: the program and fonts into the file cache.
    timed_start(client, &template, None, 0)?;
    timed_start(client, &template, Some(rundown), 0)?;
    for round in 1..=rounds {
        plain.push(timed_start(client, &template, None, round)?);
        with_rundown.push(timed_start(client, &template, Some(rundown), round)?);
    }
    let _ = std::fs::remove_dir_all(&template);
    Ok((plain, with_rundown))
}

/// What the idle run measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Idle {
    /// CPU over the idle period, in percent of one core.
    pub cpu_percent: f64,
    /// Resident memory at its end, MB.
    pub rss_mb: f64,
    /// Resident memory growth over it, MB.
    pub rss_growth_mb: f64,
    /// Frames over the watchdog's 50 ms in it.
    pub long_frames: f64,
}

/// The frame watchdog's long-frame lines in `file` past its first `from`
/// bytes, and the file's length.
fn long_frames_since(file: &Path, from: usize) -> (usize, usize) {
    let text = std::fs::read(file).unwrap_or_default();
    let tail = text.get(from..).unwrap_or_default();
    let long = String::from_utf8_lossy(tail)
        .lines()
        .filter(|line| line.starts_with(LONG_FRAME_PREFIX))
        .count();
    (long, text.len())
}

/// One idle run of `seconds`, with the rundown open.
pub fn idle(client: &Path, dir: &Path, rundown: &Path, seconds: u64) -> Result<Idle, String> {
    let home = prepared_home(client, dir, "home-idle")?;
    let mut started = start(client, &home, Some(rundown), false, 1, &[])?;
    let outcome = (|| {
        started.first_frame()?;
        std::thread::sleep(SETTLE);
        let pid = started.child.id();
        let unreadable = || format!("cannot read /proc/{pid}");
        let before = procstat::read(Some(pid)).ok_or_else(unreadable)?;
        let (_, watched_from) = long_frames_since(&started.watchdog, 0);
        let from = Instant::now();
        std::thread::sleep(Duration::from_secs(seconds));
        let after = procstat::read(Some(pid)).ok_or_else(unreadable)?;
        let wall_ms = from.elapsed().as_secs_f64() * 1000.0;
        let (long_frames, _) = long_frames_since(&started.watchdog, watched_from);
        Ok(Idle {
            cpu_percent: (after.cpu_ms - before.cpu_ms) / wall_ms * 100.0,
            rss_mb: after.rss_mb,
            rss_growth_mb: after.rss_mb - before.rss_mb,
            long_frames: long_frames as f64,
        })
    })();
    started.close()?;
    let _ = std::fs::remove_dir_all(&home);
    outcome
}

/// The variable naming the milestones file (caspar-ui `src/perf.rs`).
const MILESTONES_FILE_VAR: &str = "CASPAR_PERF_MILESTONES_FILE";
/// How many clips make the Library "listed" (caspar-ui `src/perf.rs`).
const LIBRARY_CLIPS_VAR: &str = "CASPAR_PERF_LIBRARY_CLIPS";
/// The longest a cold start may take to list the Library.
const LISTED_TIMEOUT: Duration = Duration::from_secs(120);

/// What one cold start of the big show measured, in ms from spawning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColdStart {
    /// The first frame.
    pub first_frame_ms: f64,
    /// Every server connected.
    pub servers_ms: f64,
    /// The Library listing every clip.
    pub library_ms: f64,
}

/// Items 287: the window started on the stress show's database (item 149):
/// eight servers listing 50,000 clips between them, all of them already in
/// the database from an earlier start, and ten 2,000-item rundowns in Open
/// Recent. `servers` are the addresses and ports the fake servers listen on.
pub fn cold_start(
    client: &Path,
    dir: &Path,
    servers: &[(String, u16)],
    rounds: usize,
) -> Result<Vec<ColdStart>, String> {
    use caspar_perf::stress;
    let template = prepared_home(client, dir, "home-coldstart")?;
    // The show: its servers, Open Recent, no What's New over the window.
    {
        let path = template
            .join(".CasparCG")
            .join("Client")
            .join("Database.s3db");
        let db =
            caspar_db::Database::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        for (server, (address, port)) in servers.iter().enumerate() {
            let formats = vec!["1080p5000"; stress::OSC_CHANNELS as usize].join(",");
            db.insert_device(&caspar_db::DeviceModel::new(
                0,
                stress::server_name(server),
                address.as_str(),
                i32::from(*port),
                "",
                "",
                "",
                "2.4.0",
                "No",
                stress::OSC_CHANNELS,
                formats,
                0,
                0,
            ))
            .map_err(|e| e.to_string())?;
        }
        for tab in 0..stress::TABS {
            let file = dir.join(format!("coldstart-tab-{tab}.xml"));
            std::fs::write(&file, stress::rundown_xml(tab)).map_err(|e| e.to_string())?;
            db.insert_open_recent(&file.to_string_lossy());
        }
        let mut hide = db.get_configuration_by_name("HideWhatsNew");
        hide.value = "true".into();
        db.update_configuration(&hide);
    }
    // One start that fills the database's Library from the servers, closed
    // the normal way: the timed starts find it all there, as a venue does
    // every morning.
    let mut first = start(
        client,
        &template,
        None,
        true,
        0,
        &milestone_env(&template, 0),
    )?;
    let filled = first.milestones(&template.join("milestones-0"));
    first.close()?;
    filled?;
    for leftover in ["first-frame-0", "quit-0", "milestones-0"] {
        let _ = std::fs::remove_file(template.join(leftover));
    }
    let mut samples = Vec::new();
    // One untimed: the program and fonts into the file cache.
    for round in 0..=rounds {
        let home = template.with_file_name(format!("home-coldstart-{round}"));
        let _ = std::fs::remove_dir_all(&home);
        copy_dir(&template, &home).map_err(|e| e.to_string())?;
        let mut started = start(
            client,
            &home,
            None,
            false,
            round,
            &milestone_env(&home, round),
        )?;
        let outcome = started.first_frame().and_then(|first_frame_ms| {
            let (servers_ms, library_ms) =
                started.milestones(&home.join(format!("milestones-{round}")))?;
            Ok(ColdStart {
                first_frame_ms,
                servers_ms,
                library_ms,
            })
        });
        let _ = started.close();
        let _ = std::fs::remove_dir_all(&home);
        if round > 0 {
            samples.push(outcome?);
        }
    }
    let _ = std::fs::remove_dir_all(&template);
    Ok(samples)
}

fn milestone_env(home: &Path, round: usize) -> Vec<(&'static str, String)> {
    vec![
        (
            MILESTONES_FILE_VAR,
            home.join(format!("milestones-{round}"))
                .to_string_lossy()
                .into_owned(),
        ),
        (
            LIBRARY_CLIPS_VAR,
            caspar_perf::stress::LIBRARY_CLIPS.to_string(),
        ),
    ]
}

impl Started {
    /// Waits for both milestones; ms from spawning to when each was reached,
    /// as the client measured it from its own start (the spawn is a few ms
    /// earlier, as for the first frame).
    fn milestones(&mut self, file: &Path) -> Result<(f64, f64), String> {
        loop {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            let at = |name: &str| {
                text.lines()
                    .find_map(|l| l.strip_prefix(name)?.trim().parse::<f64>().ok())
            };
            if let (Some(servers), Some(library)) =
                (at("servers_connected "), at("library_listed "))
            {
                return Ok((servers, library));
            }
            if let Ok(Some(status)) = self.child.try_wait() {
                return Err(format!(
                    "the client exited before the show was up ({status})"
                ));
            }
            if self.spawned.elapsed() > LISTED_TIMEOUT {
                return Err(format!(
                    "servers and Library not up within {} s ({})",
                    LISTED_TIMEOUT.as_secs(),
                    text.trim().replace('\n', ", ")
                ));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_long_frames_after_the_mark_are_counted() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("w");
        assert_eq!(long_frames_since(&file, 0), (0, 0), "no file yet");
        std::fs::write(&file, "long frame: window took 80 ms\n").unwrap();
        let (early, mark) = long_frames_since(&file, 0);
        assert_eq!(early, 1);
        let mut more = std::fs::read_to_string(&file).unwrap();
        more.push_str("stalled frame: window has been running for 1.2 s\n");
        more.push_str("long frame: window took 1200 ms\nlong frame: window took 51 ms\n");
        std::fs::write(&file, more).unwrap();
        assert_eq!(long_frames_since(&file, mark).0, 2);
    }
}
