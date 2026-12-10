//! `QFile` operations where Rust's standard library has come to behave
//! differently from Qt.

use std::io;
use std::path::Path;

/// `QFile::remove(fileName)`: delete a file.
///
/// On Windows, Qt calls `DeleteFile`, which refuses a read-only file
/// (`ERROR_ACCESS_DENIED`). `std::fs::remove_file` clears the read-only
/// attribute first and deletes it anyway (since Rust 1.86), so a save that
/// removes and rewrites would replace a read-only rundown the C++ client
/// leaves alone. This keeps Qt's refusal. On other platforms the two agree:
/// `unlink` only needs the folder to be writable.
pub fn remove(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    if cfg!(windows) {
        if let Ok(metadata) = std::fs::symlink_metadata(path) {
            if metadata.is_file() && metadata.permissions().readonly() {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
        }
    }
    std::fs::remove_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A read-only file stays on Windows (as with `QFile::remove`) and goes
    /// on Unix, where only the folder's permissions count.
    // Only this test's own temporary file is made writable again.
    #[allow(clippy::permissions_set_readonly_false)]
    #[test]
    fn read_only_file() {
        let dir = std::env::temp_dir().join(format!("qtcompat-remove-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("locked.txt");
        std::fs::write(&path, "kept").unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions.clone()).unwrap();

        let removed = remove(&path);
        assert_eq!(removed.is_ok(), !cfg!(windows));
        assert_eq!(path.exists(), cfg!(windows));

        if path.exists() {
            permissions.set_readonly(false);
            std::fs::set_permissions(&path, permissions).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(remove(std::env::temp_dir().join("qtcompat-remove-no-such-file")).is_err());
    }
}
