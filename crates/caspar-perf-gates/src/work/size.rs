//! The client binary's size as a package ships it (item 370): copied, then
//! stripped the way the packaging scripts strip it, in MiB.
//!
//! Linux packages run `strip --strip-unneeded` (packaging/linux/make-deb.sh,
//! make-appimage.sh); macOS ships the binary with its debug map split off by
//! `dsymutil` and local symbols stripped (`strip -S -x`); Windows keeps its
//! debug information in the `.pdb` beside the build, so the `.exe` is
//! measured as it is. See docs/binary-size.md.

use std::path::Path;
use std::process::Command;

/// One sample: the stripped size of `client` in MiB (2^20 bytes).
pub fn run(client: &Path, dir: &Path) -> Result<Vec<f64>, String> {
    let copy = dir.join("size-client");
    std::fs::copy(client, &copy)
        .map_err(|e| format!("copying {} to measure it: {e}", client.display()))?;
    strip(&copy)?;
    let bytes = std::fs::metadata(&copy)
        .map_err(|e| format!("reading the stripped copy's size: {e}"))?
        .len();
    let _ = std::fs::remove_file(&copy);
    Ok(vec![mib(bytes)])
}

/// Bytes to MiB.
pub fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn strip(binary: &Path) -> Result<(), String> {
    let args: &[&str] = if cfg!(target_os = "linux") {
        &["--strip-unneeded"]
    } else if cfg!(target_os = "macos") {
        &["-S", "-x"]
    } else {
        return Ok(());
    };
    let status = Command::new("strip")
        .args(args)
        .arg(binary)
        .status()
        .map_err(|e| format!("running strip (binutils): {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("strip {} failed: {status}", binary.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mib_is_binary_megabytes() {
        assert_eq!(mib(1024 * 1024), 1.0);
        assert_eq!(mib(48 * 1024 * 1024 + 512 * 1024), 48.5);
    }
}
