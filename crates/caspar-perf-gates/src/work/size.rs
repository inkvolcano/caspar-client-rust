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

/// Whether `client` was built with wgpu in it (the fallback renderer, item
/// 247): its crates' source paths stay in the binary after stripping, in
/// panic locations.
pub fn has_wgpu(client: &Path) -> Result<bool, String> {
    let bytes = std::fs::read(client).map_err(|e| format!("reading {}: {e}", client.display()))?;
    Ok(contains(&bytes, b"wgpu-core") || contains(&bytes, b"wgpu_core"))
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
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
    fn finds_wgpu_in_a_binary() {
        let dir = tempfile::tempdir().unwrap();
        let with = dir.path().join("with");
        std::fs::write(
            &with,
            b"\0\0/cargo/registry/src/x/wgpu-core-30.0.2/src/device.rs\0",
        )
        .unwrap();
        let without = dir.path().join("without");
        std::fs::write(&without, b"\0egui_glow\0eframe\0").unwrap();
        assert!(has_wgpu(&with).unwrap());
        assert!(!has_wgpu(&without).unwrap());
    }

    #[test]
    fn mib_is_binary_megabytes() {
        assert_eq!(mib(1024 * 1024), 1.0);
        assert_eq!(mib(48 * 1024 * 1024 + 512 * 1024), 48.5);
    }
}
