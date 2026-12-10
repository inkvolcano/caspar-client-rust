//! Item 328: release notes parse into the document Qt's
//! `QTextEdit::setMarkdown` builds, block by block and fragment by fragment.
//! The golden file is `oracle/markdown`'s output over every file in
//! `tests/markdown/`: real release bodies from casparcg-builds, the build 322
//! notes, the head of CHANGES.md, a server download text and one file with
//! every construct (see `oracle/markdown/build.sh`).

use std::collections::BTreeMap;
use std::path::Path;

use caspar_common::markdown;

fn golden() -> BTreeMap<String, String> {
    let text = include_str!("golden/markdown.golden");
    let mut out = BTreeMap::new();
    let mut name = String::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("== ") {
            name = rest.to_owned();
            out.insert(name.clone(), String::new());
        } else if !name.is_empty() {
            let body = out.get_mut(&name).expect("named");
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

#[test]
fn every_release_body_parses_as_qt_parses_it() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/markdown");
    let golden = golden();
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("corpus")
        .map(|e| e.expect("entry").file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".md"))
        .collect();
    files.sort();
    assert_eq!(
        files,
        golden.keys().cloned().collect::<Vec<_>>(),
        "the golden file covers the corpus: run oracle/markdown/build.sh"
    );
    let mut failed = Vec::new();
    for name in &files {
        let text = std::fs::read_to_string(dir.join(name)).expect("read");
        let ours = markdown::dump(&markdown::parse(&text));
        let qt = &golden[name];
        if &ours != qt {
            let first = ours
                .lines()
                .zip(qt.lines())
                .position(|(a, b)| a != b)
                .unwrap_or(ours.lines().count().min(qt.lines().count()));
            let around = |t: &str| {
                t.lines()
                    .skip(first.saturating_sub(3))
                    .take(8)
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            failed.push(format!(
                "{name}, line {}:\n--- Qt\n{}\n--- ours\n{}",
                first + 1,
                around(qt),
                around(&ours)
            ));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
}

/// The original's QTextEdit is read-only: links show but do not open there
/// (the port opens them on purpose: common/markdown-links-open).
#[test]
fn links_do_not_open_in_a_read_only_text_edit() {
    let header = include_str!("golden/markdown.golden")
        .lines()
        .next()
        .unwrap();
    assert!(header.contains("links do not open on click"), "{header}");
}
