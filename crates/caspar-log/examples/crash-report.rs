//! Writes a crash report the way the client does: a panic, caught, logged
//! with its frames block under `<home>/.CasparCG/Client/Logs`.
//!
//! ```text
//! cargo run --release -p caspar-log --example crash-report -- <home>
//! ```
//!
//! The symbols workflow (.github/workflows/symbols.yml) builds it as a
//! release is built, splits its symbols with packaging/symbols.sh (or keeps
//! the .pdb on Windows), runs it, and checks that `cargo xtask symbolicate`
//! names `deliberately_crash` and this file from the log.

use std::path::PathBuf;

#[inline(never)]
fn deliberately_crash(items: &[u32]) -> u32 {
    // An index past the end, as a panel drawing a removed row would.
    items[std::hint::black_box(3)]
}

fn main() {
    let home = PathBuf::from(std::env::args().nth(1).expect("usage: crash-report <home>"));
    caspar_log::init(&home);
    caspar_log::crash::install_with(None);
    caspar_log::frames::set_release("v0.0.0-0");
    let caught = caspar_log::crash::catch("the crash-report example", || {
        deliberately_crash(std::hint::black_box(&[]))
    });
    // The report is written on the reporter thread: wait for it, as the
    // client does before it quits.
    caspar_log::crash::flush();
    println!(
        "{}",
        caught.expect_err("deliberately_crash returned instead of panicking")
    );
}
