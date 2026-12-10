//! Every crate of the workspace carries `#![deny(missing_docs)]` in each of
//! its library and binary roots, so an undocumented public item fails the
//! build. This test stops a root from losing the attribute, and makes a new
//! crate or binary add it from the start.
//!
//! CI also builds the docs with `RUSTDOCFLAGS=-D warnings` (the `doc` job in
//! `.github/workflows/ci.yml`), so a broken intra-doc link fails too.

use std::path::{Path, PathBuf};

use caspar_docs::repository_root;

/// The workspace members, read from the root `Cargo.toml`, with `dir/*`
/// expanded to every directory beneath `dir` that has a `Cargo.toml`.
fn members(root: &Path) -> Vec<PathBuf> {
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let line = manifest
        .lines()
        .find(|l| l.trim_start().starts_with("members"))
        .expect("the root Cargo.toml lists its members on one line");
    let list = &line[line.find('[').unwrap() + 1..line.rfind(']').unwrap()];
    let mut members = Vec::new();
    for member in list.split(',').map(|m| m.trim().trim_matches('"')) {
        if member.is_empty() {
            continue;
        }
        if let Some(dir) = member.strip_suffix("/*") {
            let mut dirs: Vec<PathBuf> = std::fs::read_dir(root.join(dir))
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.join("Cargo.toml").exists())
                .collect();
            dirs.sort();
            members.extend(dirs);
        } else {
            members.push(root.join(member));
        }
    }
    members
}

/// `src/lib.rs`, `src/main.rs` and `src/bin/*.rs`: the roots Cargo finds on
/// its own. The members that name a `[[bin]]` or `[lib]` path use these too.
fn roots(member: &Path) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = ["src/lib.rs", "src/main.rs"]
        .iter()
        .map(|p| member.join(p))
        .filter(|p| p.exists())
        .collect();
    if let Ok(bins) = std::fs::read_dir(member.join("src/bin")) {
        let mut bins: Vec<PathBuf> = bins
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "rs"))
            .collect();
        bins.sort();
        roots.extend(bins);
    }
    roots
}

fn denies_missing_docs(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .any(|l| l.starts_with("#![") && l.contains("deny(") && l.contains("missing_docs"))
}

#[test]
fn every_crate_denies_missing_docs() {
    let root = repository_root();
    let members = members(&root);
    assert!(
        members.iter().any(|m| m.ends_with("crates/caspar-client")),
        "the member list was not read: {members:?}"
    );
    let mut missing = Vec::new();
    let mut checked = 0;
    for member in &members {
        let roots = roots(member);
        assert!(
            !roots.is_empty(),
            "{} has no library or binary root",
            member.display()
        );
        for source in roots {
            checked += 1;
            if !denies_missing_docs(&std::fs::read_to_string(&source).unwrap()) {
                missing.push(source.strip_prefix(&root).unwrap().display().to_string());
            }
        }
    }
    assert!(checked > 40, "only {checked} roots found");
    assert!(
        missing.is_empty(),
        "add #![deny(missing_docs)] to these crate roots and document their public items: {missing:?}"
    );
}
