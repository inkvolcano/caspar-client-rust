//! Locked-down machines (work item 299): a database file or folder the user
//! may not write, a database the user may not read, a home folder where
//! `.CasparCG` cannot be made, and a home path with spaces and non-ASCII
//! characters. The original's side is the `perm ...` cases of
//! `golden/original.txt`, which `oracle/failure_modes/build.sh` runs as an
//! ordinary user.
//!
//! Unix only, and only where file modes are enforced: run as root (some
//! containers) the checks say so and pass.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use caspar_core::client::{open_database, DatabaseSource};
use caspar_db::models::ConfigurationModel;

use crate::{golden, logs};

fn chmod(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// False (with a note) when this process ignores file modes (root).
fn modes_enforced() -> bool {
    let dir = tempfile::tempdir().unwrap();
    let probe = dir.path().join("probe");
    std::fs::write(&probe, b"x").unwrap();
    chmod(&probe, 0o000);
    let enforced = std::fs::read(&probe).is_err();
    chmod(&probe, 0o600);
    if !enforced {
        eprintln!("file modes are not enforced for this user (root?); skipped");
    }
    enforced
}

/// A database made by the port, as the client makes it on first start.
fn new_database(dir: &Path) -> PathBuf {
    let path = dir.join("Database.s3db");
    drop(open_database(&DatabaseSource::File(path.clone())).unwrap());
    path
}

/// Opens it, reads the theme, writes it, and checks each step against the
/// original's case: the same `[C]` line for the write that cannot be made,
/// and the old value read back.
fn writes_as_original(case: &str, path: &Path) {
    logs::start();
    let database = open_database(&DatabaseSource::File(path.to_path_buf()))
        .unwrap_or_else(|e| panic!("{case}: {e}"));
    let theme = || database.get_configuration_by_name("Theme").value;
    assert_eq!(
        golden::line(case, "(initialized; Theme is "),
        format!("\"{}\")", theme()),
        "{case}"
    );
    assert_eq!(logs::taken(), Vec::<String>::new(), "{case}: opening wrote");
    database.update_configuration(&ConfigurationModel::new(0, "Theme", "Light"));
    let expected: Vec<String> = golden::original(case)
        .iter()
        .filter(|l| l.starts_with("[C] ") || l.starts_with("[W] "))
        .cloned()
        .collect();
    assert_eq!(logs::taken(), expected, "{case}");
    assert_eq!(
        golden::line(case, "(updateConfiguration returned; Theme is "),
        format!("\"{}\")", theme()),
        "{case}"
    );
}

#[test]
fn a_read_only_database_file_opens_and_refuses_writes_as_the_original() {
    if !modes_enforced() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = new_database(dir.path());
    chmod(&path, 0o444);
    writes_as_original("perm db-readonly-file", &path);
}

#[test]
fn a_read_only_database_folder_opens_and_refuses_writes_as_the_original() {
    if !modes_enforced() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = new_database(dir.path());
    chmod(dir.path(), 0o555);
    writes_as_original("perm db-readonly-folder", &path);
    chmod(dir.path(), 0o755);
}

// difference: core/clientcore-main-cpp-s-start-stop
/// A database the user may not read, or a home where `.CasparCG` cannot be
/// made: the original fails at the first `CREATE TABLE` with an empty error
/// text and closes; the port says why and keeps the window up (as for a
/// damaged database, failure_modes README.md).
#[test]
fn an_unreadable_database_or_home_is_reported_not_fatal() {
    if !modes_enforced() {
        return;
    }
    for case in ["perm db-unreadable", "perm home-readonly"] {
        assert_eq!(
            golden::original(case).last().map(String::as_str),
            Some("(the client stops here)"),
            "{case}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let path = new_database(dir.path());
    chmod(&path, 0o000);
    let error = open_database(&DatabaseSource::File(path.clone())).err();
    chmod(&path, 0o644);
    let error = error.expect("an unreadable database opened");
    assert!(error.contains("unable to open database file"), "{error}");

    let home = tempfile::tempdir().unwrap();
    chmod(home.path(), 0o555);
    let path = home.path().join(".CasparCG/Client/Database.s3db");
    let error = open_database(&DatabaseSource::File(path)).err();
    chmod(home.path(), 0o755);
    let error = error.expect("a database in a folder that cannot be made opened");
    assert!(!error.is_empty());
}

#[test]
fn a_home_path_with_spaces_and_non_ascii_works_as_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Thé Studio/ホーム dir/.CasparCG/Client");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("Database.s3db");
    drop(open_database(&DatabaseSource::File(path.clone())).unwrap());
    writes_as_original("perm home-unicode-spaces", &path);
}
