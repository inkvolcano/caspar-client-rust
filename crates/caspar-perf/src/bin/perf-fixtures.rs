//! Writes the bench workloads to files for the C++ timing oracle:
//!
//!     cargo run -p caspar-perf --bin perf-fixtures -- <dir>
#![deny(missing_docs)]
use std::{env, fs, path::PathBuf};

use caspar_perf::*;

fn main() -> std::io::Result<()> {
    let dir = PathBuf::from(
        env::args()
            .nth(1)
            .unwrap_or_else(|| "oracle/perf/fixtures".into()),
    );
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("cls_library.bin"), cls_reply(LIBRARY_CLIPS))?;
    fs::write(dir.join("cls_amcp.bin"), cls_reply(AMCP_LINES))?;
    fs::write(
        dir.join("timecodes.txt"),
        library_timecodes(LIBRARY_CLIPS).join("\n") + "\n",
    )?;
    fs::write(
        dir.join("rundown.xml"),
        rundown_xml(RUNDOWN_ITEMS, RUNDOWN_PICTURES),
    )?;
    fs::write(dir.join("frame_1080p.bgra"), frame_1080p())?;
    eprintln!("fixtures written to {}", dir.display());
    Ok(())
}
