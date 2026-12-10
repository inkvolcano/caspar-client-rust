//! tools/test-updater.py and tools/test-bootstrap.py: the scripts that swap
//! the installation, RUN against a throwaway installation with a throwaway
//! package. Windows only (they are cmd.exe batch files); skipped, with a
//! note, while a real client is open, because the scripts wait for it.
#![cfg(windows)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use caspar_updater::scripts::{self, ScriptPaths};

fn client_is_running() -> bool {
    let out = Command::new("tasklist")
        .args(["/fi", "IMAGENAME eq casparcg-client.exe"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    out.contains("casparcg-client.exe")
}

fn native(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\")
}

fn zip_folder(into: &Path, folder: &str, files: &[(&str, &str)]) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(into).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for (name, content) in files {
        zip.start_file(format!("{folder}/{name}"), options).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

struct Install {
    _dir: tempfile::TempDir,
    work: PathBuf,
    install: PathBuf,
    updates: PathBuf,
}

fn install(extra: bool) -> Install {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().to_path_buf();
    let install = work.join("install");
    let updates = install.join("updates");
    std::fs::create_dir_all(&updates).unwrap();
    std::fs::write(install.join("casparcg-client.exe"), "OLD BUILD 208").unwrap();
    std::fs::write(install.join("Qt6Core.dll"), "old qt").unwrap();
    if extra {
        std::fs::create_dir_all(install.join("Data")).unwrap();
        std::fs::write(install.join("Data/local.db"), "the database").unwrap();
    }
    Install {
        _dir: dir,
        work,
        install,
        updates,
    }
}

fn paths(i: &Install, name: &str, running: &str) -> ScriptPaths {
    ScriptPaths {
        install_dir: native(&i.install),
        zip: native(&i.updates.join("package.zip")),
        folder: native(&i.updates),
        exe: native(&i.install.join("casparcg-client.exe")),
        script_path: native(&i.updates.join(name)),
        running_version: running.into(),
        database_file: native(&i.work.join("profile/Database.s3db")),
    }
}

/// Writes the script without its last `start`, runs it, and returns the exit
/// code and the executable's contents.
fn run(i: &Install, text: String, name: &str) -> (i32, String) {
    let text: String = text
        .split_inclusive("\r\n")
        .filter(|l| !l.starts_with("start \"\""))
        .collect();
    let script = i.updates.join(name);
    std::fs::write(&script, text).unwrap();
    let mut child = Command::new("cmd.exe")
        .args(["/c", &native(&script)])
        // As a client started from Explorer: no PowerShell 7 module path for
        // the script's Windows PowerShell (Expand-Archive fails with it).
        .env_remove("PSModulePath")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(b"\n");
    let code = child.wait().unwrap().code().unwrap_or(-1);
    let exe = std::fs::read_to_string(i.install.join("casparcg-client.exe"))
        .unwrap_or("<missing>".into());
    (code, exe)
}

fn good_package(i: &Install) {
    zip_folder(
        &i.updates.join("package.zip"),
        "casparcg-client-v2.3.1-209",
        &[
            ("casparcg-client.exe", "NEW BUILD 209"),
            ("Qt6Core.dll", "new qt"),
        ],
    );
}

#[test]
fn the_updater_and_the_restore_for_real() {
    if client_is_running() {
        eprintln!("the CasparCG Client is running on this machine, and the scripts wait for it to close: skipped");
        return;
    }

    // A new build actually replaces the old one.
    let i = install(true);
    std::fs::create_dir_all(i.work.join("profile")).unwrap();
    std::fs::write(
        i.work.join("profile/Database.s3db"),
        "settings as they were",
    )
    .unwrap();
    good_package(&i);
    let (code, exe) = run(
        &i,
        scripts::updater_script(&paths(&i, "apply-update.cmd", "2.3.1 build 208")),
        "apply-update.cmd",
    );
    assert_eq!(code, 0, "the updater finished without an error");
    assert_eq!(exe, "NEW BUILD 209", "the executable was replaced");
    assert!(
        !i.install.join("casparcg-client-v2.3.1-209").exists(),
        "the folder inside the package was not copied in as a folder"
    );
    assert!(
        i.install.join("Data/local.db").exists(),
        "files the new build does not carry were left alone"
    );
    assert_eq!(
        std::fs::read_to_string(i.updates.join("previous/casparcg-client.exe")).unwrap(),
        "OLD BUILD 208",
        "the build that was running is kept"
    );
    assert!(
        !i.updates.join("previous/updates").exists(),
        "the backup did not copy the updates folder into itself"
    );
    assert_eq!(
        std::fs::read_to_string(i.updates.join("previous/update-backup-of.txt"))
            .unwrap()
            .trim(),
        "2.3.1 build 208",
        "the kept build is named"
    );
    assert_eq!(
        std::fs::read_to_string(i.updates.join("previous/Database-at-update.s3db")).unwrap(),
        "settings as they were",
        "and the settings database is copied beside it"
    );
    assert!(
        !i.install.join("update-backup-of.txt").exists(),
        "the note does not land in the installation"
    );

    // Put back, and forward again.
    let (code, exe) = run(
        &i,
        scripts::restore_script(&paths(&i, "restore-previous.cmd", "2.3.1 build 209")),
        "restore-previous.cmd",
    );
    assert_eq!(
        code, 0,
        "putting back the previous build finished without an error"
    );
    assert_eq!(
        exe, "OLD BUILD 208",
        "the executable is the previous build again"
    );
    assert_eq!(
        std::fs::read_to_string(i.install.join("Qt6Core.dll")).unwrap(),
        "old qt",
        "and so are its libraries"
    );
    assert_eq!(
        std::fs::read_to_string(i.updates.join("previous/casparcg-client.exe")).unwrap(),
        "NEW BUILD 209",
        "they traded places"
    );
    assert_eq!(
        std::fs::read_to_string(i.updates.join("previous/update-backup-of.txt"))
            .unwrap()
            .trim(),
        "2.3.1 build 209"
    );
    assert!(
        !i.updates.join("replaced").exists(),
        "nothing is left half-swapped"
    );
    let (code, exe) = run(
        &i,
        scripts::restore_script(&paths(&i, "restore-previous.cmd", "2.3.1 build 208")),
        "restore-previous.cmd",
    );
    assert!(
        code == 0 && exe == "NEW BUILD 209",
        "doing it again goes forward again"
    );

    // Nothing to put back changes nothing.
    let i = install(false);
    let (code, exe) = run(
        &i,
        scripts::restore_script(&paths(&i, "restore-previous.cmd", "2.3.1 build 208")),
        "restore-previous.cmd",
    );
    assert!(
        code != 0 && exe == "OLD BUILD 208",
        "with no kept build, putting one back fails and changes nothing"
    );

    // A package with no client in it, and something that is not a zip.
    let i = install(false);
    zip_folder(
        &i.updates.join("package.zip"),
        "something-else",
        &[("readme.txt", "not a build")],
    );
    let (code, exe) = run(
        &i,
        scripts::updater_script(&paths(&i, "apply-update.cmd", "2.3.1 build 208")),
        "apply-update.cmd",
    );
    assert!(
        code != 0 && exe == "OLD BUILD 208",
        "a package with no client in it changes nothing"
    );
    assert!(
        !i.updates.join("previous").exists(),
        "nothing was even backed up"
    );

    let i = install(false);
    std::fs::write(i.updates.join("package.zip"), "not a zip file").unwrap();
    let (code, exe) = run(
        &i,
        scripts::updater_script(&paths(&i, "apply-update.cmd", "2.3.1 build 208")),
        "apply-update.cmd",
    );
    assert!(
        code != 0 && exe == "OLD BUILD 208",
        "an unreadable package fails and changes nothing"
    );
}

/// tools/test-bootstrap.py: the standalone updater works out where it is.
#[test]
fn the_standalone_updater_for_real() {
    if client_is_running() {
        eprintln!("the CasparCG Client is running: skipped");
        return;
    }
    let i = install(true);
    zip_folder(
        &i.updates.join("casparcg-client-v2.3.1-209-windows.zip"),
        "casparcg-client-v2.3.1-209",
        &[("casparcg-client.exe", "OLDER 209")],
    );
    std::thread::sleep(std::time::Duration::from_millis(1100));
    zip_folder(
        &i.updates.join("casparcg-client-v2.3.1-210-windows.zip"),
        "casparcg-client-v2.3.1-210",
        &[
            ("casparcg-client.exe", "NEW BUILD 210"),
            ("Qt6Core.dll", "new qt"),
        ],
    );
    let script = String::from_utf8(scripts::INSTALL_UPDATE_CMD.to_vec()).unwrap();
    let (code, exe) = run(&i, script.clone(), "install-update.cmd");
    assert_eq!(code, 0, "it ran without an error");
    assert_eq!(
        exe, "NEW BUILD 210",
        "it took the newest package and found the installation on its own"
    );
    assert!(i.install.join("Data/local.db").exists());
    assert_eq!(
        std::fs::read_to_string(i.updates.join("previous/casparcg-client.exe")).unwrap(),
        "OLD BUILD 208"
    );

    // From the wrong folder: stops.
    let i = install(false);
    let elsewhere = i.work.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let wrong = Install {
        _dir: tempfile::tempdir().unwrap(),
        work: i.work.clone(),
        install: i.install.clone(),
        updates: elsewhere,
    };
    let (code, exe) = run(&wrong, script.clone(), "install-update.cmd");
    assert!(
        code != 0 && exe == "OLD BUILD 208",
        "run from the wrong folder it stops"
    );

    // Nothing beside it.
    let i = install(false);
    let (code, exe) = run(&i, script, "install-update.cmd");
    assert!(
        code != 0 && exe == "OLD BUILD 208",
        "with no package beside it, it stops and changes nothing"
    );
}
