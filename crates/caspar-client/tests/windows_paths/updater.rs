//! The updater's batch scripts with the installation, the download and the
//! settings database in each kind of folder: they are run for real on
//! Windows, and checked as text everywhere.

use std::path::{Path, PathBuf};

use caspar_updater::scripts::{self, ScriptPaths};

use crate::places::{self, Folder, Place};

fn native(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\")
}

struct Install {
    install: PathBuf,
    updates: PathBuf,
    database: PathBuf,
}

fn install(folder: &Folder) -> Install {
    let install = folder.path.join("CasparCG Client");
    let updates = install.join("updates");
    std::fs::create_dir_all(&updates).unwrap();
    std::fs::write(install.join("casparcg-client.exe"), "OLD BUILD 330").unwrap();
    std::fs::write(install.join("Qt6Core.dll"), "old qt").unwrap();
    let profile = folder.path.join(".CasparCG").join("Client");
    std::fs::create_dir_all(&profile).unwrap();
    let database = profile.join("Database.s3db");
    std::fs::write(&database, "settings as they were").unwrap();
    Install {
        install,
        updates,
        database,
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
        database_file: native(&i.database),
    }
}

/// What cmd.exe makes of a script file: the text, decoded in the code page
/// it asks for. Everything up to a `chcp 65001` must be ASCII, since cmd
/// reads it in the console's own code page.
fn as_cmd_reads_it(bytes: &[u8]) -> String {
    let text = String::from_utf8(bytes.to_vec()).expect("a script is UTF-8");
    match text.find("chcp 65001 >nul\r\n") {
        Some(at) => assert!(text[..at].is_ascii(), "{text}"),
        None => assert!(text.is_ascii(), "non-ASCII without chcp 65001:\n{text}"),
    }
    text
}

/// The value cmd.exe gives a `set "NAME=..."` line: `%%` is one `%`.
fn set_value(text: &str, name: &str) -> String {
    let prefix = format!("set \"{name}=");
    let line = text
        .lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no {name} in\n{text}"));
    line[prefix.len()..line.len() - 1].replace("%%", "%")
}

// difference: updater/paths-mean-something-cmd-exe-escaped
#[test]
fn scripts_carry_every_path_intact() {
    places::each(|place, folder| {
        let i = install(folder);
        let p = paths(&i, "apply-update.cmd", "2.3.1 build 330");
        let updater = as_cmd_reads_it(&scripts::to_cmd_file(&scripts::updater_script(&p)));
        assert_eq!(set_value(&updater, "INSTALL"), p.install_dir);
        assert_eq!(set_value(&updater, "ZIP"), p.zip);
        assert_eq!(set_value(&updater, "WORK"), format!("{}\\staged", p.folder));

        let restore = as_cmd_reads_it(&scripts::to_cmd_file(&scripts::restore_script(&p)));
        assert_eq!(set_value(&restore, "INSTALL"), p.install_dir);

        let restart = as_cmd_reads_it(&scripts::to_cmd_file(&scripts::restart_script(
            &p.exe, 4242,
        )));
        assert!(restart.contains(&p.exe.replace('%', "%%")));

        // An ordinary folder gives exactly the C++ client's script.
        if place == Place::Plain || place == Place::Long || place == Place::OneDrive {
            assert!(updater.is_ascii() && !updater.contains("chcp"));
        }
    });
}

/// An installation at a drive root (`D:\`): robocopy must not get `"D:\"`,
/// whose `\"` it reads as an escaped quote.
// difference: updater/paths-mean-something-cmd-exe-escaped
#[test]
fn an_installation_at_a_drive_root() {
    let p = ScriptPaths {
        install_dir: r"D:\".into(),
        zip: r"D:\updates\package.zip".into(),
        folder: r"D:\updates".into(),
        exe: r"D:\casparcg-client.exe".into(),
        script_path: r"D:\updates\apply-update.cmd".into(),
        running_version: "2.3.1 build 330".into(),
        database_file: r"C:\Users\op\.CasparCG\Client\Database.s3db".into(),
    };
    for text in [scripts::updater_script(&p), scripts::restore_script(&p)] {
        assert_eq!(set_value(&text, "INSTALL"), r"D:\.");
        assert!(!text.contains("INSTALL=D:\\\""), "{text}");
    }
}

#[cfg(windows)]
mod run {
    use std::io::Write;
    use std::process::Command;

    use super::*;

    fn client_is_running() -> bool {
        let out = Command::new("tasklist")
            .args(["/fi", "IMAGENAME eq casparcg-client.exe"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();
        out.contains("casparcg-client.exe")
    }

    fn package(i: &Install) {
        let mut zip =
            zip::ZipWriter::new(std::fs::File::create(i.updates.join("package.zip")).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (name, content) in [
            ("casparcg-client.exe", "NEW BUILD 331"),
            ("Qt6Core.dll", "new qt"),
        ] {
            zip.start_file(format!("casparcg-client-v2.3.1-331/{name}"), options)
                .unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    /// Runs the script as the client starts it (`platform::start_script`),
    /// with its last `start` turned into a copy that shows which file it
    /// would have started.
    fn run(script: &Path, text: &str) -> i32 {
        run_bytes(script, text, scripts::to_cmd_file)
    }

    fn run_bytes(script: &Path, text: &str, encode: fn(&str) -> Vec<u8>) -> i32 {
        let text: String = text
            .split_inclusive("\r\n")
            .map(|line| match line.strip_prefix("start \"\" ") {
                Some(rest) => format!(
                    "copy /y {} \"%TEMP%\\{}\" >nul\r\n",
                    rest.trim_end(),
                    marker_name()
                ),
                None => line.to_string(),
            })
            .collect();
        std::fs::write(script, encode(&text)).unwrap();
        use std::os::windows::process::CommandExt;
        let mut child = caspar_updater::platform::script_command(&native(script))
            // CREATE_NO_WINDOW, as the client starts it: a console of its own,
            // in the machine's OEM code page. The one a CI step runs in can be
            // set to UTF-8.
            .creation_flags(0x0800_0000)
            // A test run from PowerShell 7 (pwsh, CI's default shell) hands
            // down its PSModulePath, and the script's Windows PowerShell 5.1
            // then loads PowerShell 7's Archive module: Expand-Archive fails
            // ("Cannot find an overload for ExtractToDirectory"). A client
            // started from Explorer or the Start menu has no such path.
            .env_remove("PSModulePath")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(b"\n");
        let output = child.wait_with_output().unwrap();
        eprintln!("{}", String::from_utf8_lossy(&output.stdout));
        output.status.code().unwrap_or(-1)
    }

    /// The file that shows what the script started: one for each test, which
    /// run side by side in processes or threads of their own.
    fn marker_name() -> String {
        let thread: String = format!("{:?}", std::thread::current().id())
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        format!("started-{}-{thread}.txt", std::process::id())
    }

    fn started() -> String {
        let marker = std::env::temp_dir().join(marker_name());
        let text = std::fs::read_to_string(&marker).unwrap_or_else(|_| "<nothing>".into());
        let _ = std::fs::remove_file(marker);
        text
    }

    fn read(path: PathBuf) -> String {
        std::fs::read_to_string(&path).unwrap_or_else(|_| format!("<no {}>", path.display()))
    }

    #[test]
    fn update_put_back_and_restart_for_real() {
        if client_is_running() {
            eprintln!("a CasparCG Client is running here and the scripts wait for it: skipped");
            return;
        }
        places::each(|_place, folder| {
            let i = install(folder);
            package(&i);
            let script = i.updates.join("apply-update.cmd");
            let code = run(
                &script,
                &scripts::updater_script(&paths(&i, "apply-update.cmd", "2.3.1 build 330")),
            );
            assert_eq!(code, 0, "the updater finished");
            assert_eq!(read(i.install.join("casparcg-client.exe")), "NEW BUILD 331");
            assert_eq!(read(i.install.join("Qt6Core.dll")), "new qt");
            assert_eq!(
                read(i.updates.join("previous/casparcg-client.exe")),
                "OLD BUILD 330"
            );
            assert_eq!(
                read(i.updates.join("previous/Database-at-update.s3db")),
                "settings as they were",
                "the settings database was found and kept"
            );
            assert_eq!(started(), "NEW BUILD 331", "the new build was started");

            let script = i.updates.join("restore-previous.cmd");
            let code = run(
                &script,
                &scripts::restore_script(&paths(&i, "restore-previous.cmd", "2.3.1 build 331")),
            );
            assert_eq!(code, 0, "putting back finished");
            assert_eq!(read(i.install.join("casparcg-client.exe")), "OLD BUILD 330");
            assert_eq!(
                read(i.updates.join("previous/casparcg-client.exe")),
                "NEW BUILD 331"
            );
            assert_eq!(started(), "OLD BUILD 330");

            // The restart waits for a process that is gone, then starts.
            let script = i.updates.join("restart.cmd");
            let exe = native(&i.install.join("casparcg-client.exe"));
            let code = run(&script, &scripts::restart_script(&exe, 4_000_000_000));
            assert_eq!(code, 0);
            assert_eq!(started(), "OLD BUILD 330", "the restart found the client");
        });
    }

    /// The C++ client's encoding (UTF-8, no `chcp`) under a non-ASCII
    /// folder: cmd.exe reads the path in the OEM code page and the update
    /// does not happen. This is what `to_cmd_file` fixes; if this ever
    /// passes, the note in docs/windows-paths.md is wrong.
    #[test]
    fn the_original_encoding_misses_a_non_ascii_installation() {
        if client_is_running() {
            return;
        }
        let folder = Folder::new(Place::NonAscii).unwrap();
        let i = install(&folder);
        package(&i);
        let script = i.updates.join("apply-update.cmd");
        let text = scripts::updater_script(&paths(&i, "apply-update.cmd", "2.3.1 build 330"));
        let code = run_bytes(&script, &text, |t| t.as_bytes().to_vec());
        assert_ne!(code, 0, "the original's script failed");
        assert_eq!(read(i.install.join("casparcg-client.exe")), "OLD BUILD 330");
        let _ = started();
    }

    /// The same, run: a folder made a drive with `subst`, with the client
    /// installed at its root.
    #[test]
    fn update_at_a_drive_root_for_real() {
        if client_is_running() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let Some(letter) = ('M'..='Y')
            .rev()
            .find(|l| !Path::new(&format!("{l}:\\")).exists())
        else {
            eprintln!("no free drive letter: skipped");
            return;
        };
        let drive = format!("{letter}:");
        let made = Command::new("subst")
            .args([drive.as_str(), &native(dir.path())])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !made {
            eprintln!("subst failed: skipped");
            return;
        }
        struct Unsubst(String);
        impl Drop for Unsubst {
            fn drop(&mut self) {
                let _ = Command::new("subst").args([self.0.as_str(), "/d"]).status();
            }
        }
        let _unsubst = Unsubst(drive.clone());

        let root = PathBuf::from(format!("{drive}\\"));
        let i = Install {
            install: root.clone(),
            updates: root.join("updates"),
            database: root.join("profile").join("Database.s3db"),
        };
        std::fs::create_dir_all(&i.updates).unwrap();
        std::fs::create_dir_all(root.join("profile")).unwrap();
        std::fs::write(&i.database, "settings as they were").unwrap();
        std::fs::write(root.join("casparcg-client.exe"), "OLD BUILD 330").unwrap();
        package(&i);
        let mut p = paths(&i, "apply-update.cmd", "2.3.1 build 330");
        p.install_dir = format!("{drive}\\");
        let code = run(
            &i.updates.join("apply-update.cmd"),
            &scripts::updater_script(&p),
        );
        assert_eq!(code, 0, "the updater finished");
        assert_eq!(read(root.join("casparcg-client.exe")), "NEW BUILD 331");
        assert_eq!(
            read(i.updates.join("previous/casparcg-client.exe")),
            "OLD BUILD 330"
        );
        let _ = started();
    }
}
