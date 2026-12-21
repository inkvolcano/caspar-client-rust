//! A panic caught by `crash::catch` is a `[C]` entry naming what was
//! running, written in full once; the same place panicking again is one line
//! on its 2nd, 4th, 8th... time.

use caspar_log::crash;

fn failing_panel() {
    let items: Vec<u8> = Vec::new();
    let _ = items[items.len() + 3];
}

// difference: log/panic-does-not-end-client-itself
// difference: log/place-panics-again-written-short
#[test]
fn a_caught_panic_is_a_c_entry_and_repeats_are_short() {
    let home = tempfile::tempdir().unwrap();
    let logger = caspar_log::init(home.path());
    crash::install_with(None);

    for _ in 0..5 {
        let caught = crash::catch("the Library panel", failing_panel).unwrap_err();
        assert_eq!(
            caught.message,
            "index out of bounds: the len is 0 but the index is 3"
        );
        assert!(caught
            .location
            .as_deref()
            .unwrap()
            // file!() has the separators of the machine that built it.
            .replace('\\', "/")
            .starts_with("crates/caspar-log/tests/caught.rs:"));
    }
    let _ = std::panic::take_hook();
    // The full report is written on the reporter thread.
    crash::flush();

    let text = std::fs::read_to_string(logger.path().unwrap()).unwrap();
    let entries = caspar_common::log_lines::parse(&text);
    assert_eq!(entries.len(), 3, "{text}");
    assert!(entries.iter().all(|e| e.level == 'C'), "{text}");
    let full: Vec<_> = entries
        .iter()
        .filter(|e| e.text.contains("\nstack backtrace:\n"))
        .collect();
    assert_eq!(full.len(), 1, "{text}");
    assert!(full[0]
        .text
        .ends_with("\nCaught in the Library panel; the client keeps running."));
    let again: Vec<&str> = entries
        .iter()
        .filter(|e| e.text.contains(" again ("))
        .map(|e| e.text.as_str())
        .collect();
    assert_eq!(again.len(), 2, "{text}");
    assert!(again[0].contains(" again (2 times): index out of bounds"));
    assert!(again[0].ends_with("(caught in the Library panel)"));
    assert!(again[1].contains(" again (4 times): "));
}
