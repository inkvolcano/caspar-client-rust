//! Crates whose public API has settled carry `#![deny(missing_docs)]`, so an
//! undocumented public item fails the build. A crate is added to [`STABLE`]
//! when it gains the attribute; this test stops it from being dropped again
//! and names the crates that still have to get there.

use caspar_docs::repository_root;

/// Crates that deny missing docs. Add a crate here in the same change that adds
/// the attribute to its `lib.rs`.
const STABLE: &[&str] = &[
    "caspar-amcp",
    "caspar-commands",
    "caspar-common",
    "caspar-core",
    "caspar-db",
    "caspar-docs",
    "caspar-gpi",
    "caspar-log",
    "caspar-ndi",
    "caspar-ops",
    "caspar-osc",
    "caspar-panel-action",
    "caspar-panel-inspector",
    "caspar-panel-library",
    "caspar-panel-ndi",
    "caspar-panel-rundown",
    "caspar-panel-settings",
    "caspar-panel-status",
    "caspar-perf",
    "caspar-perf-gates",
    "caspar-playout",
    "caspar-preview",
    "caspar-push",
    "caspar-renderer",
    "caspar-repository",
    "caspar-rundown",
    "caspar-screens",
    "caspar-settings",
    "caspar-sheets",
    "caspar-ui",
    "caspar-updater",
    "caspar-web",
    "qtcompat",
];

fn root_source(krate: &std::path::Path) -> Option<std::path::PathBuf> {
    ["src/lib.rs", "src/main.rs"]
        .iter()
        .map(|p| krate.join(p))
        .find(|p| p.exists())
}

fn denies_missing_docs(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .any(|l| l.starts_with("#![") && l.contains("deny(") && l.contains("missing_docs"))
}

#[test]
fn stable_crates_deny_missing_docs() {
    let crates = repository_root().join("crates");
    let mut lost = Vec::new();
    let mut pending = Vec::new();
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap() {
        let dir = entry.unwrap().path();
        let Some(source) = root_source(&dir) else {
            continue;
        };
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let denies = denies_missing_docs(&std::fs::read_to_string(&source).unwrap());
        if STABLE.contains(&name.as_str()) && !denies {
            lost.push(name.clone());
        } else if !denies {
            pending.push(name.clone());
        }
        names.push(name);
    }
    for name in STABLE {
        assert!(
            names.iter().any(|n| n == name),
            "{name} is listed as stable but there is no crates/{name}"
        );
    }
    pending.sort();
    if !pending.is_empty() {
        println!("not yet #![deny(missing_docs)]: {}", pending.join(", "));
    }
    assert!(
        lost.is_empty(),
        "these crates are listed as stable but no longer deny missing docs: {lost:?}"
    );
}
