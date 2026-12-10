//! Rundown and preset files from older builds of the C++ client (work item
//! 293).
//!
//! `tests/compat/<build>/` holds what the C++ client of that build wrote
//! (`oracle/rundown_history/build.sh`, one build per version of its item
//! code since the fork, and the official client it started from): every
//! item type with every property set, saved as a rundown (`rundown.xml.gz`)
//! and exported as a preset (`preset.xml.gz`). Beside each, what the current
//! C++ client saves after opening it (`*.saved.xml.gz`). The Rust client must
//! open each old file to the same rows, field by field, and so save the same
//! bytes.

use std::io::Read;
use std::path::{Path, PathBuf};

use caspar_commands::ptree::{read_xml, Ptree};
use caspar_commands::rundown_file;

fn compat() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compat")
}

fn gunzip(path: &Path) -> Vec<u8> {
    let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(file)
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

/// Every leaf under `tree` as `path = value`, in document order.
fn leaves(tree: &Ptree, path: &str, out: &mut Vec<String>) {
    if tree.children.is_empty() {
        out.push(format!("{path} = {:?}", tree.data));
        return;
    }
    for (name, child) in &tree.children {
        leaves(child, &format!("{path}/{name}"), out);
    }
}

/// The rows of a saved rundown, each as its fields.
fn rows(saved: &[u8]) -> Vec<Vec<String>> {
    let tree = read_xml(&String::from_utf8_lossy(saved)).expect("saved file parses");
    let items = tree.child("items").expect("<items>");
    let mut rows = vec![Vec::new()];
    for (name, child) in &items.children {
        let mut fields = Vec::new();
        leaves(child, name, &mut fields);
        if name == "item" {
            rows.push(fields);
        } else {
            rows[0].extend(fields);
        }
    }
    rows
}

/// What differs between the rows the C++ client loaded and ours, row by row
/// and field by field.
fn differences(cpp: &[u8], rust: &[u8]) -> Vec<String> {
    let (cpp, rust) = (rows(cpp), rows(rust));
    let mut out = Vec::new();
    if cpp.len() != rust.len() {
        out.push(format!(
            "{} rows in the C++ client, {} here",
            cpp.len() - 1,
            rust.len() - 1
        ));
    }
    for (index, (c, r)) in cpp.iter().zip(&rust).enumerate() {
        let what = if index == 0 {
            "the rundown".to_string()
        } else {
            format!("row {index}")
        };
        for field in c.iter().filter(|f| !r.contains(f)) {
            out.push(format!("{what}: C++ {field}"));
        }
        for field in r.iter().filter(|f| !c.contains(f)) {
            out.push(format!("{what}: Rust {field}"));
        }
    }
    out
}

fn builds() -> Vec<String> {
    let mut builds: Vec<String> = std::fs::read_dir(compat())
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    builds.sort();
    builds
}

#[test]
fn files_from_every_older_build_open_as_in_the_current_cpp_client() {
    let builds = builds();
    // 117 to 321 by item-code version, and the official client before the
    // fork (releases.txt; 111's own commit does not compile).
    assert!(builds.len() >= 12, "{builds:?}");
    let mut failures = Vec::new();
    for build in &builds {
        let dir = compat().join(build);
        for kind in ["rundown", "preset"] {
            let old = gunzip(&dir.join(format!("{kind}.xml.gz")));
            let cpp = gunzip(&dir.join(format!("{kind}.saved.xml.gz")));
            let opened = rundown_file::open_rundown(&old);
            assert!(opened.loaded(), "{build}/{kind}: {:?}", opened.read.error);
            let rust = opened.save();
            if rust != cpp {
                let mut found = differences(&cpp, &rust);
                if found.is_empty() {
                    found.push("same rows and fields, different bytes".into());
                }
                found.truncate(20);
                failures.push(format!("{build}/{kind}:\n  {}", found.join("\n  ")));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The older files are older: most builds wrote fewer item types or fewer
/// fields than the current client saves (six of the twelve when this was
/// written; the rest changed how items play, not what they write), so the
/// comparison above is of real upgrades, not only of files that were already
/// current.
#[test]
fn the_older_files_are_not_what_the_current_client_writes() {
    let mut upgraded = 0;
    for build in builds() {
        let dir = compat().join(&build);
        let old = gunzip(&dir.join("rundown.xml.gz"));
        let cpp = gunzip(&dir.join("rundown.saved.xml.gz"));
        if old != cpp {
            upgraded += 1;
        }
    }
    assert!(
        upgraded >= 6,
        "only {upgraded} builds wrote something older"
    );
}

/// Named layouts live in the database (LayoutPreset table), as the JSON
/// `LayoutPreset::serialise` wrote. The first version (build 201) listed its
/// panels by hand and had no iNews panel; the current one reads them from the
/// panel registry. The Rust client reads either as the current C++ client
/// does (`layout-presets.txt`).
#[test]
fn named_layouts_from_older_builds_read_as_in_the_current_cpp_client() {
    let text = std::fs::read_to_string(compat().join("layout-presets.txt")).unwrap();
    let mut checked = 0;
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let parts: Vec<&str> = line.split('\t').collect();
        let [build, scope, json, cpp] = parts[..] else {
            panic!("bad line: {line}");
        };
        let rust: Vec<String> = caspar_settings::layout::deserialise(json, scope)
            .into_iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        assert_eq!(rust.join("|"), cpp, "build {build}, {scope}");
        checked += 1;
    }
    assert_eq!(checked, 4);
}
