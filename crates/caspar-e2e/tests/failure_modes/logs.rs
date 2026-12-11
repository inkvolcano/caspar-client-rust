//! Catches what the crates log through `log`, per thread, so each test sees
//! only its own lines however the harness schedules them.

use std::sync::{Mutex, OnceLock};
use std::thread::ThreadId;

struct Capture {
    lines: Mutex<Vec<(ThreadId, log::Level, String)>>,
}

impl log::Log for Capture {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            self.lines.lock().unwrap().push((
                std::thread::current().id(),
                record.level(),
                record.args().to_string(),
            ));
        }
    }
    fn flush(&self) {}
}

fn capture() -> &'static Capture {
    static CAPTURE: OnceLock<&'static Capture> = OnceLock::new();
    CAPTURE.get_or_init(|| {
        let capture: &'static Capture = Box::leak(Box::new(Capture {
            lines: Mutex::new(Vec::new()),
        }));
        log::set_logger(capture).expect("only this logger");
        log::set_max_level(log::LevelFilter::Info);
        capture
    })
}

/// Start listening (call before the code under test runs).
pub fn start() {
    capture();
}

/// What this thread logged since the start, as the client's log file shows
/// the level: `[W]` qWarning / `warn!`, `[C]` qCritical / `error!`.
pub fn taken() -> Vec<String> {
    let me = std::thread::current().id();
    let mut lines = capture().lines.lock().unwrap();
    let mut mine = Vec::new();
    lines.retain(|(thread, level, text)| {
        if *thread != me {
            return true;
        }
        let letter = match level {
            log::Level::Error => 'C',
            log::Level::Warn => 'W',
            _ => 'I',
        };
        mine.push(format!("[{letter}] {text}"));
        false
    });
    mine
}
