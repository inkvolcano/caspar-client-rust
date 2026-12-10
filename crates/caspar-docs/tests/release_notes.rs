//! `release_notes` against the original `tools/release-notes.py`.
//!
//! `tests/golden/release_notes/*.diff` are changelog diffs: hand-written ones
//! for the edges and the C++ client's real `CHANGES.md` diff since build 318.
//! Each `*.golden` beside them is what the original returns for that diff,
//! written by `oracle/release_notes/build.sh`.

use std::path::Path;
use std::process::Command;

use caspar_docs::release_notes::{
    base_commit, notes_from_diff, notes_since, CHANGELOG, VERSION_FILE,
};

#[test]
fn every_diff_gives_the_originals_notes() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/release_notes");
    let mut cases = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "diff") {
            continue;
        }
        let diff = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
        let golden =
            String::from_utf8(std::fs::read(path.with_extension("golden")).unwrap()).unwrap();
        assert_eq!(
            notes_from_diff(&diff),
            golden,
            "{}",
            path.file_name().unwrap().to_string_lossy()
        );
        cases += 1;
    }
    assert!(cases >= 6, "only {cases} cases found in {}", dir.display());
}

fn git(repo: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

fn commit(repo: &Path, files: &[(&str, &str)], message: &str) {
    for (name, text) in files {
        let path = repo.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        git(repo, &["add", name]);
    }
    git(repo, &["commit", "-q", "-m", message]);
}

/// A repository with builds 4, 5 and 6, where build 6's commit (the one that
/// moves the build number away from 5) is also the one that gained the new
/// changelog lines, as release commits in the C++ client do.
fn history(version_file: &str, spell: fn(u32) -> String) -> tempdir::TempDir {
    let dir = tempdir::TempDir::new();
    let repo = dir.path();
    git(repo, &["init", "-q"]);
    let old = "# Changelog\n\n## First\n\n- first\n";
    commit(
        repo,
        &[(version_file, &spell(4)), ("CHANGES.md", old)],
        "build 4",
    );
    commit(repo, &[(version_file, &spell(5))], "build 5");
    commit(
        repo,
        &[
            (version_file, &spell(6)),
            (
                "CHANGES.md",
                "# Changelog\n\n## Second\n\n- second\n\n---\n\n## First\n\n- first\n",
            ),
        ],
        "build 6",
    );
    commit(
        repo,
        &[(
            "CHANGES.md",
            "# Changelog\n\n## Second\n\n- second\n\n---\n\n## First\n\n- first\n- more\n",
        )],
        "after build 6",
    );
    dir
}

fn cpp(build: u32) -> String {
    format!("#pragma once\n#define DEV_BUILD_ID \"{build}\"\n")
}

fn rust(build: u32) -> String {
    format!("pub mod version {{\n    pub const DEV_BUILD_ID: &str = \"{build}\";\n}}\n")
}

#[test]
fn notes_since_a_build_in_either_spelling() {
    for (file, spell) in [
        ("src/Common/Version.h.in", cpp as fn(u32) -> String),
        ("crates/caspar-ui/src/shell.rs", rust),
    ] {
        let dir = history(file, spell);
        let repo = dir.path();
        assert!(base_commit(repo, file, 5).unwrap().ends_with('^'));
        assert_eq!(
            notes_since(repo, file, "CHANGES.md", 5),
            "### Second\n\n- second\n\n---\n\n### First\n\n- more"
        );
        // Build 6 is the current one: no commit has moved away from it yet.
        assert_eq!(base_commit(repo, file, 6), None);
        assert_eq!(notes_since(repo, file, "CHANGES.md", 6), "");
        assert_eq!(
            notes_since(repo, file, "CHANGES.md", 4),
            notes_since(repo, file, "CHANGES.md", 5)
        );
        assert_eq!(notes_since(repo, file, "CHANGES.md", 99), "");
    }
}

/// The Rust repository's own shape: the changelog arrives carried over from
/// the C++ client with a Rust section on top, the build moves 321 -> 322
/// after more Rust lines, and more come after 322.
#[test]
fn notes_since_the_last_cpp_build_are_the_whole_rust_section() {
    let file = "crates/caspar-ui/src/shell.rs";
    let version = |build: u32| {
        format!(
            "pub mod version {{\n    pub const DEV_BUILD_ID: &str = \"{build}\";\n    pub const LAST_CPP_BUILD: u32 = 321;\n}}\n"
        )
    };
    let dir = tempdir::TempDir::new();
    let repo = dir.path();
    git(repo, &["init", "-q"]);
    let cpp_part = "## Nestable Groups\n\n- groups in groups\n";
    commit(
        repo,
        &[
            (file, &version(321)),
            (
                "CHANGES.md",
                &format!(
                    "# Changelog\n\n---\n\n## The Rust Client\n\n- rewritten\n\n---\n\n{cpp_part}"
                ),
            ),
        ],
        "carried over",
    );
    commit(
        repo,
        &[
            (file, &version(322)),
            (
                "CHANGES.md",
                &format!("# Changelog\n\n---\n\n## The Rust Client\n\n- rewritten\n- linux\n\n---\n\n{cpp_part}"),
            ),
        ],
        "build 322",
    );
    commit(
        repo,
        &[(
            "CHANGES.md",
            &format!("# Changelog\n\n---\n\n## The Rust Client\n\n- rewritten\n- linux\n\n### Fixed\n- a fix\n\n---\n\n{cpp_part}"),
        )],
        "after 322",
    );
    // The rule under the section comes too, as the original gives it for a
    // section that gained lines (`notes_since_a_build_in_either_spelling`).
    let whole = "### The Rust Client\n\n- rewritten\n- linux\n\n#### Fixed\n- a fix\n\n---";
    assert_eq!(notes_since(repo, file, "CHANGES.md", 321), whole);
    // A venue on an older C++ build gets the same: the C++ changes between
    // are in the notes of the C++ releases the update window also shows.
    assert_eq!(notes_since(repo, file, "CHANGES.md", 318), whole);
    // After the first Rust build, from its commit as before.
    assert_eq!(notes_since(repo, file, "CHANGES.md", 322), "");
}

#[test]
fn version_file_and_section_helpers() {
    use caspar_docs::release_notes::{last_cpp_build, without_section};
    assert_eq!(
        last_cpp_build("    pub const LAST_CPP_BUILD: u32 = 321;\n"),
        Some(321)
    );
    assert_eq!(last_cpp_build("#define DEV_BUILD_ID \"321\"\n"), None);
    assert_eq!(
        without_section("# C\n\n## A\n- a\n\n## B\n- b\n", "A"),
        "# C\n\n## B\n- b\n"
    );
}

/// The shipped changelog: since the last C++ build, the notes are the Rust
/// section and nothing from the C++ sections below it.
#[test]
fn the_real_changelog_since_the_last_cpp_build() {
    let root = caspar_docs::repository_root();
    if !root.join(".git").exists() {
        return; // a source package, not a checkout
    }
    let shallow = std::process::Command::new("git")
        .args([
            "-C",
            root.to_str().unwrap(),
            "rev-parse",
            "--is-shallow-repository",
        ])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true")
        .unwrap_or(true);
    if shallow {
        return; // CI's default checkout has no history to read
    }
    let notes = notes_since(&root, VERSION_FILE, CHANGELOG, 321);
    assert!(notes.starts_with("### The Rust Client\n"), "{notes}");
    assert_eq!(
        notes.matches("\n### ").count(),
        0,
        "one section only:\n{notes}"
    );
}

/// Just enough of a temporary directory, removed on drop.
mod tempdir {
    use std::path::{Path, PathBuf};

    pub struct TempDir(PathBuf);

    impl TempDir {
        pub fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static N: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "caspar-docs-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
