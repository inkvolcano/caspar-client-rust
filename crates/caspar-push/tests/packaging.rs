//! Template Push ships in the client's release packages (packaging/push/),
//! where the C++ tool was left out of every package.

mod common;

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).unwrap()
}

// difference: push/ships-release-packages
#[test]
fn every_client_package_carries_template_push() {
    assert!(
        read("packaging/linux/make-deb.sh").contains("/../push/add-to-deb.sh\" \"$PUSH_BINARY\"")
    );
    assert!(read("packaging/macos/package.sh").contains("/../push/make-app.sh\""));
    assert!(read("packaging/windows/package.ps1").contains("..\\push\\stage.ps1"));
    assert!(read("packaging/push/stage.ps1").contains("\"CasparCG Template Push.exe\""));
    assert!(read("packaging/push/make-app.sh").contains("NAME=\"CasparCG Template Push\""));
}

// difference: push/ships-release-packages
#[cfg(target_os = "linux")]
#[test]
fn the_deb_gets_one_binary_and_nothing_else() {
    use std::os::unix::fs::PermissionsExt;
    let have_strip = std::process::Command::new("strip")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !have_strip {
        eprintln!("no strip here: skipped");
        return;
    }
    let dir = common::TempDir::new("deb");
    let binary = dir.join("caspar-push");
    std::fs::copy("/bin/true", &binary).unwrap();
    let pkg = dir.join("pkg");
    let status = std::process::Command::new("bash")
        .arg(repo().join("packaging/push/add-to-deb.sh"))
        .arg(&binary)
        .arg(&pkg)
        .status()
        .unwrap();
    assert!(status.success());
    let installed = pkg.join("usr/bin/casparcg-template-push");
    let mode = std::fs::metadata(&installed).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    // No desktop entry and no icon, as the C++ tool had neither.
    let mut files = Vec::new();
    let mut stack = vec![pkg.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                files.push(p);
            }
        }
    }
    assert_eq!(files, [installed]);
}
