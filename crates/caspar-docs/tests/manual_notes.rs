//! The Rust notes in the operator's manual and change list are marked so that
//! `tools/ci/manual-parity.py` can take them out and compare the rest with the
//! C++ client's own copies byte for byte (work item 416). This checks the
//! markers without the C++ checkout: every `<!--rust-->` is closed before the
//! next one opens, every `<!--cpp:...-->` sits right before a Rust note, and
//! the notes the manual promises ("where the two differ, a note says so") are
//! there.

use caspar_docs::repository_root;

const OPEN: &str = "<!--rust-->";
const CLOSE: &str = "<!--/rust-->";
const CPP: &str = "<!--cpp:";

fn read(name: &str) -> String {
    let path = repository_root().join("docs/user").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The text of each Rust note, in order. Panics on a stray or nested marker.
fn notes(name: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(OPEN) {
        assert!(
            !rest[..at].contains(CLOSE),
            "{name}: {CLOSE} without {OPEN} before note {}",
            out.len() + 1
        );
        rest = &rest[at + OPEN.len()..];
        let end = rest
            .find(CLOSE)
            .unwrap_or_else(|| panic!("{name}: note {} is never closed", out.len() + 1));
        let body = &rest[..end];
        assert!(
            !body.contains(OPEN),
            "{name}: note {} opens another inside it",
            out.len() + 1
        );
        out.push(body.to_owned());
        rest = &rest[end + CLOSE.len()..];
    }
    assert!(!rest.contains(CLOSE), "{name}: {CLOSE} after the last note");
    out
}

#[test]
fn rust_notes_are_well_formed() {
    for name in ["MANUAL.html", "CHANGES.html"] {
        let text = read(name);
        let notes = notes(name, &text);
        assert!(!notes.is_empty(), "{name}: no Rust notes");
        for note in &notes {
            assert!(!note.trim().is_empty(), "{name}: an empty Rust note");
            assert!(!note.contains(CPP), "{name}: C++ text inside a Rust note");
        }
        // Each C++ text marker is followed at once by the note replacing it.
        let mut rest = text.as_str();
        while let Some(at) = rest.find(CPP) {
            rest = &rest[at..];
            let end = rest.find("-->").expect("unclosed <!--cpp:");
            assert!(
                rest[end + 3..].starts_with(OPEN),
                "{name}: {} is not followed by a Rust note",
                &rest[..end + 3]
            );
            rest = &rest[end + 3..];
        }
    }
}

#[test]
fn the_manual_notes_where_the_rust_client_differs() {
    let manual = read("MANUAL.html");
    let notes = notes("MANUAL.html", &manual).join("\n");
    // Where the C++ manual's own words would be wrong for this client.
    for needle in [
        "This is the manual of the Rust client",
        "macOS, or a 64-bit Linux desktop",
        "FFmpeg (the previous client used VLC)",
        "by the client itself (the previous client used Windows' own",
        "Ctrl+F6",
        "Press a key...",
        "cargo xtask symbolicate",
        "Basic authentication",
        "WebKit on macOS and Linux",
        "<b>Sort</b>",
        "on macOS and Linux as well",
        "NDI_RUNTIME_DIR_V6",
    ] {
        assert!(notes.contains(needle), "no Rust note says {needle:?}");
    }
    // The C++ words they replace are kept for the comparison.
    assert!(manual.contains("<!--cpp:VLC-->"));
    assert!(manual.contains("<!--cpp:with Windows' own <code>tar.exe</code>-->"));
}
