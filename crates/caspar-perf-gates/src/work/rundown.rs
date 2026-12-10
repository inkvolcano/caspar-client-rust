//! `rundown_open_2000_ms`: File > Open of a 2,000-item rundown, from the
//! file on disk to the rows in the rundown: `QFile` text-mode read,
//! `pasteXml` (every row built, as RundownTreeBaseWidget::pasteXml builds
//! them; the C++ logs this as "Building N rundown items took M ms" from
//! 150 ms on) and RundownTiming's hard-out read, which runs on every open.
//!
//! The rundown is `caspar_perf::rundown_xml`, the same file the Criterion
//! benches and the C++ timing oracle use.

use std::path::Path;
use std::time::Instant;

use caspar_commands::rundown_file;
use caspar_common::rundown_timing;
use caspar_perf::{rundown_xml, RUNDOWN_ITEMS, RUNDOWN_PICTURES};
use caspar_rundown::{CommandRundown, TriggerBanks};

/// Writes the rundown to `dir` and returns its path.
pub fn write_fixture(dir: &Path) -> std::io::Result<std::path::PathBuf> {
    let path = dir.join("perf rundown 2000.xml");
    std::fs::write(&path, rundown_xml(RUNDOWN_ITEMS, RUNDOWN_PICTURES))?;
    Ok(path)
}

/// One open; returns milliseconds and the rows built.
pub fn open_once(path: &Path) -> Result<(f64, usize), String> {
    let started = Instant::now();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = rundown_file::read_text(&bytes);
    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown.open_xml(&text)?;
    let hard_out = rundown_timing::hard_out_in(&text);
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    std::hint::black_box(&hard_out);
    Ok((ms, rundown.tree().len()))
}

/// `rounds` opens after one warm-up (file cache, allocator).
pub fn run(dir: &Path, rounds: usize) -> Result<Vec<f64>, String> {
    let path = write_fixture(dir).map_err(|e| e.to_string())?;
    let (_, rows) = open_once(&path)?;
    if rows < RUNDOWN_ITEMS {
        return Err(format!(
            "the rundown opened with {rows} rows, expected at least {RUNDOWN_ITEMS}"
        ));
    }
    (0..rounds)
        .map(|_| open_once(&path).map(|(ms, _)| ms))
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn opens_every_row() {
        let dir = tempfile::tempdir().unwrap();
        let samples = super::run(dir.path(), 1).unwrap();
        assert_eq!(samples.len(), 1);
        assert!(samples[0] > 0.0);
    }
}
