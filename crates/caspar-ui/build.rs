//! `BUILD_VERSION` and `BUILD_TIMESTAMP` of `Version.h`, worked out as the C++
//! client's `src/CMakeLists.txt` does:
//!
//! - `GIT_TIMESTAMP` set and not empty in the environment: both come from the
//!   environment (`GIT_TIMESTAMP`, `GIT_VERSION`);
//! - otherwise, in a git checkout: `git log -n 1 --format=format:%ai` and
//!   `git rev-parse --verify --short=10 HEAD`;
//! - otherwise "" and "N/A".
//!
//! They reach the code as `CASPAR_GIT_TIMESTAMP` and `CASPAR_GIT_VERSION`
//! (`shell::version::BUILD_TIMESTAMP`, `BUILD_VERSION`).

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.join("../..");
    println!("cargo:rerun-if-env-changed=GIT_TIMESTAMP");
    println!("cargo:rerun-if-env-changed=GIT_VERSION");
    watch_head(&root);

    let (timestamp, version) = match env::var("GIT_TIMESTAMP") {
        Ok(t) if !t.is_empty() => (t, env::var("GIT_VERSION").unwrap_or_default()),
        _ if root.join(".git").exists() => (
            git(&root, &["log", "-n", "1", "--format=format:%ai"]).unwrap_or_default(),
            git(&root, &["rev-parse", "--verify", "--short=10", "HEAD"])
                .unwrap_or_else(|| "N/A".to_string()),
        ),
        _ => (String::new(), "N/A".to_string()),
    };
    println!("cargo:rustc-env=CASPAR_GIT_TIMESTAMP={timestamp}");
    println!("cargo:rustc-env=CASPAR_GIT_VERSION={version}");
}

/// Rebuild when the checked-out commit moves: HEAD, and the branch it names.
fn watch_head(root: &Path) {
    let git_dir = root.join(".git");
    let head = git_dir.join("HEAD");
    if !head.is_file() {
        return;
    }
    println!("cargo:rerun-if-changed={}", head.display());
    if let Ok(text) = std::fs::read_to_string(&head) {
        if let Some(branch) = text.trim().strip_prefix("ref: ") {
            let file = git_dir.join(branch);
            if file.is_file() {
                println!("cargo:rerun-if-changed={}", file.display());
            }
            let packed = git_dir.join("packed-refs");
            if packed.is_file() {
                println!("cargo:rerun-if-changed={}", packed.display());
            }
        }
    }
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
}
