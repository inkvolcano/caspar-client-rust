//! The scripts the client writes, byte for byte against the ones the original
//! writes. The golden files are reconstructed from the original's source by
//! oracle/caspar-updater/updater_scripts.py with these same values.

use caspar_updater::scripts::{self, ScriptPaths};

fn paths(script_name: &str) -> ScriptPaths {
    ScriptPaths {
        install_dir: r"C:\Program Files\CasparCG Client".into(),
        zip: r"C:\Program Files\CasparCG Client\updates\casparcg-client-v2.3.1-209-windows.zip"
            .into(),
        folder: r"C:\Program Files\CasparCG Client\updates".into(),
        exe: r"C:\Program Files\CasparCG Client\casparcg-client.exe".into(),
        script_path: format!(r"C:\Program Files\CasparCG Client\updates\{script_name}"),
        running_version: "2.3.1 build 208".into(),
        database_file: r"C:\Users\venue\.CasparCG\Client\Database.s3db".into(),
    }
}

fn same(port: &str, original: &str, what: &str) {
    if port != original {
        let line = port
            .lines()
            .zip(original.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(port.lines().count().min(original.lines().count()));
        panic!(
            "{what} differs from the original at line {}:\n  port:     {:?}\n  original: {:?}",
            line + 1,
            port.lines().nth(line),
            original.lines().nth(line)
        );
    }
}

// difference: updater/scripts-wait-by-image-name-restore-on-copy-failure
// difference: updater/tools-test-updater-py-rebuilds-scripts
#[test]
fn the_updater_is_the_one_the_original_writes() {
    same(
        &scripts::updater_script(&paths("apply-update.cmd")),
        include_str!("golden/updater.cmd"),
        "apply-update.cmd",
    );
}

// difference: updater/scripts-wait-by-image-name-restore-on-copy-failure
#[test]
fn the_restore_script_is_the_one_the_original_writes() {
    same(
        &scripts::restore_script(&paths("restore-previous.cmd")),
        include_str!("golden/restore.cmd"),
        "restore-previous.cmd",
    );
}

#[test]
fn the_restart_script_is_the_one_the_original_writes() {
    same(
        &scripts::restart_script(
            r"C:\Program Files\CasparCG Client\casparcg-client.exe",
            14952,
        ),
        include_str!("golden/restart.cmd"),
        "casparcg-client-restart.cmd",
    );
}

// tools/test-updater.py: theScriptComesOutOfTheSource.
// difference: updater/scripts-wait-by-image-name-restore-on-copy-failure
#[test]
fn the_script_is_whole_and_has_its_paths_spliced_in() {
    let script = scripts::updater_script(&paths("apply-update.cmd"));
    assert!(
        script.len() > 1500,
        "the script was written rather than coming out empty"
    );
    assert!(
        script.contains("Expand-Archive"),
        "it unpacks with Expand-Archive"
    );
    assert!(
        script.contains("tasklist"),
        "it waits for the client to be gone before touching anything"
    );
    assert!(script.contains("robocopy"), "it copies with robocopy");
    assert!(
        script.contains(r#"set "WORK=C:\Program Files\CasparCG Client\updates\staged""#),
        "the paths were spliced in place"
    );
    assert!(
        script.lines().all(|_| true)
            && script.contains("\r\n")
            && !script.replace("\r\n", "").contains('\n'),
        "every line ends in CRLF, as cmd.exe expects"
    );
}

#[test]
fn the_standalone_updater_ships_unchanged() {
    let shipped = scripts::INSTALL_UPDATE_CMD;
    assert!(
        shipped.starts_with(b"@echo off"),
        "install-update.cmd is carried as it is"
    );
    let text = String::from_utf8_lossy(shipped);
    assert!(
        text.contains("casparcg-client-*.zip"),
        "it finds the newest package beside itself"
    );
    assert!(
        text.contains("/XD \"%HERE%\""),
        "and keeps the updates folder out of the backup"
    );
}

/// What DIFFERENCES.md says the scripts do: the update and put-back scripts
/// wait by image name, never by PID; the previous build goes back only on a
/// failed copy, and nothing checks the new build starts. Only the restart
/// script waits for a process id.
// difference: updater/scripts-wait-by-image-name-restore-on-copy-failure
#[test]
fn the_scripts_wait_by_image_name_and_restore_only_on_a_failed_copy() {
    let by_name = "tasklist /fi \"IMAGENAME eq casparcg-client.exe\"";
    for (what, text) in [
        (
            "updater",
            scripts::updater_script(&paths("apply-update.cmd")),
        ),
        (
            "restore",
            scripts::restore_script(&paths("restore-previous.cmd")),
        ),
    ] {
        assert!(text.contains(by_name), "{what} waits by image name");
        assert!(!text.contains("PID eq"), "{what} does not wait by PID");
        assert!(
            text.contains("if %TRIES% GTR 60 goto :stillrunning"),
            "{what}: a minute"
        );
    }

    let updater = scripts::updater_script(&paths("apply-update.cmd"));
    // The only way to the put-back branch is a failed install copy.
    let jumps: Vec<&str> = updater
        .lines()
        .filter(|l| l.contains("goto :copyfailed"))
        .collect();
    assert_eq!(jumps, ["if errorlevel 8 goto :copyfailed"]);
    let install = updater.find("robocopy \"%SOURCE%\" \"%INSTALL%\"").unwrap();
    let jump = updater.find("goto :copyfailed").unwrap();
    assert!(jump > install, "the jump follows the install copy");
    // After starting the new build the script ends: no check that it runs.
    let start = updater.find("start \"\" ").unwrap();
    assert!(updater[start..].lines().nth(1) == Some("exit /b 0"));

    let restart = scripts::restart_script(r"C:\CasparCG\casparcg-client.exe", 4242);
    assert!(restart.contains("tasklist /fi \"PID eq 4242\""));
    assert!(!restart.contains("IMAGENAME"));
}
