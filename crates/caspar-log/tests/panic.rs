//! A panic is written to the log as an `[F]` entry, with its backtrace kept
//! in the same entry, and the panicking thread unwinds as before.

use caspar_log::crash;

// difference: log/panic-written-log
#[test]
fn a_panic_is_an_f_entry() {
    let home = tempfile::tempdir().unwrap();
    let logger = caspar_log::init(home.path());
    crash::install_with(None);

    let joined = std::thread::Builder::new()
        .name("worker".into())
        .spawn(|| {
            let items: Vec<u8> = Vec::new();
            let i = items.len() + 3;
            items[i]
        })
        .unwrap()
        .join();
    assert!(joined.is_err());
    let _ = std::panic::take_hook();

    let text = std::fs::read_to_string(logger.path().unwrap()).unwrap();
    let entries = caspar_common::log_lines::parse(&text);
    assert_eq!(entries.len(), 1, "{text}");
    let entry = &entries[0];
    assert_eq!(entry.level, 'F');
    assert!(
        entry
            .text
            // file!() has the separators of the machine that built it.
            .replace('\\', "/")
            .starts_with("thread 'worker' panicked at crates/caspar-log/tests/panic.rs:"),
        "{}",
        entry.text
    );
    assert!(entry
        .text
        .contains("index out of bounds: the len is 0 but the index is 3"));
    assert!(entry.text.contains("\nstack backtrace:\n"));
    // Module+offset frames under the backtrace, for cargo xtask symbolicate.
    let frames = entry
        .text
        .split_once(&format!("\n{}", caspar_log::frames::HEADER))
        .expect("a frames block")
        .1;
    assert!(frames.contains("\n  #0 "), "{frames}");
}
