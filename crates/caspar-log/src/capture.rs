//! For tests: catches what the client's own crates log through the `log`
//! facade, per thread, so each test sees only its own lines however the
//! harness schedules them. Installs itself as the process's logger on first
//! use, so a test binary that uses it must not install another.

use std::sync::{Mutex, OnceLock};
use std::thread::ThreadId;

struct Capture {
    lines: Mutex<Vec<(ThreadId, log::Level, String)>>,
}

impl log::Log for Capture {
    fn enabled(&self, _metadata: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        // The client's own crates; not what reqwest, hyper or rustls say.
        let target = record.target();
        if !(target.starts_with("caspar") || target.starts_with("qtcompat")) {
            return;
        }
        self.lines.lock().unwrap_or_else(|e| e.into_inner()).push((
            std::thread::current().id(),
            record.level(),
            record.args().to_string(),
        ));
    }
    fn flush(&self) {}
}

fn capture() -> &'static Capture {
    static CAPTURE: OnceLock<&'static Capture> = OnceLock::new();
    CAPTURE.get_or_init(|| {
        let capture: &'static Capture = Box::leak(Box::new(Capture {
            lines: Mutex::new(Vec::new()),
        }));
        log::set_logger(capture).expect("no other logger in this test binary");
        log::set_max_level(log::LevelFilter::Trace);
        capture
    })
}

/// Starts catching, and forgets what this thread logged before.
pub fn start() {
    taken();
}

/// What this thread logged since the last call, with the letter the client's
/// log file gives the level: `[C]` error, `[W]` warn, `[I]` info, `[D]` debug
/// and trace.
pub fn taken() -> Vec<String> {
    let me = std::thread::current().id();
    let mut lines = capture().lines.lock().unwrap_or_else(|e| e.into_inner());
    let mut mine = Vec::new();
    lines.retain(|(thread, level, text)| {
        if *thread != me {
            return true;
        }
        let letter = match level {
            log::Level::Error => 'C',
            log::Level::Warn => 'W',
            log::Level::Info => 'I',
            _ => 'D',
        };
        mine.push(format!("[{letter}] {text}"));
        false
    });
    mine
}
