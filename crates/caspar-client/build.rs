//! The Windows icon and version resource (`src/Shell/Windows.rc`).
//!
//! The C++ build compiles `Windows.rc` against the generated `Version.h`. Here
//! the same resource is written into `OUT_DIR` from the version constants in
//! `caspar-ui` (`shell::version`, the port of `Version.h`), so Explorer's
//! Properties tab and the taskbar show what the C++ client showed:
//!
//! - the CasparCG icon as the first icon group (`IDI_ICON`), which is the one
//!   Explorer and the taskbar use;
//! - `FILEVERSION`/`PRODUCTVERSION` `MAJOR,MINOR,REVISION,0`;
//! - the `FileVersion` string `RC_VERSION`, "2.3.1 <git hash>", with the hash
//!   from `GIT_VERSION` in the environment when `GIT_TIMESTAMP` is set, else
//!   `git rev-parse --short=10`, else "N/A", as `src/CMakeLists.txt` does
//!   (and as caspar-ui's build script does for `shell::version`).
//!
//! Nothing happens on other targets.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let shell_rs = manifest.join("../caspar-ui/src/shell.rs");
    let icon = manifest.join("../../packaging/windows/CasparCG.ico");
    println!("cargo:rerun-if-changed={}", shell_rs.display());
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-env-changed=GIT_VERSION");
    println!("cargo:rerun-if-env-changed=GIT_TIMESTAMP");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let source = fs::read_to_string(&shell_rs).expect("read caspar-ui/src/shell.rs");
    let major = version_const(&source, "MAJOR");
    let minor = version_const(&source, "MINOR");
    let revision = version_const(&source, "REVISION");
    let git = git_version(&manifest);

    let rc = windows_rc(&major, &minor, &revision, &git, &icon);
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("Windows.rc");
    fs::write(&out, rc).expect("write Windows.rc");
    embed_resource::compile(&out, embed_resource::NONE)
        .manifest_required()
        .expect("compile Windows.rc");
}

/// The value of `pub const NAME: … = value;` in `shell::version`, quotes
/// dropped.
fn version_const(source: &str, name: &str) -> String {
    let needle = format!("pub const {name}:");
    let line = source
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with(&needle))
        .unwrap_or_else(|| panic!("no {name} in caspar-ui shell::version"));
    let value = line
        .split('=')
        .nth(1)
        .and_then(|v| v.trim().strip_suffix(';'))
        .unwrap_or_else(|| panic!("cannot read {name} in caspar-ui shell::version"));
    value.trim().trim_matches('"').to_string()
}

fn git_version(manifest: &Path) -> String {
    if env::var("GIT_TIMESTAMP").is_ok_and(|t| !t.is_empty()) {
        return env::var("GIT_VERSION").unwrap_or_default();
    }
    Command::new("git")
        .args(["rev-parse", "--verify", "--short=10", "HEAD"])
        .current_dir(manifest)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "N/A".to_string())
}

fn windows_rc(major: &str, minor: &str, revision: &str, git: &str, icon: &Path) -> String {
    // rc.exe reads backslashes in a string as escapes; forward slashes work.
    let icon = icon.display().to_string().replace('\\', "/");
    let file_version = format!("{major}.{minor}.{revision} {git}");
    format!(
        r#"#include <winver.h>

IDI_ICON    ICON    "{icon}"

VS_VERSION_INFO VERSIONINFO
        FILEVERSION {major},{minor},{revision},0
        PRODUCTVERSION {major},{minor},{revision},0
        BEGIN
                BLOCK "StringFileInfo"
                BEGIN
                        BLOCK "040904b0"
                        BEGIN
                            VALUE "FileVersion", "{file_version}"
                        END
                END
                BLOCK "VarFileInfo"
                BEGIN
                        VALUE "Translation", 0x0409, 1200
                END
        END
"#
    )
}
