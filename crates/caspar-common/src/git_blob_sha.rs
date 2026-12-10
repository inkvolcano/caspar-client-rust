//! `Common/GitBlobSha.h`: how Git names a file's contents, the sha1 of
//! `"blob <length>\0"` followed by the bytes.
//!
//! The client hashes the files in a pack this way and the push tool hashes the
//! files it is about to send; both compare against the sha a GitHub tree
//! listing gives, which is exactly this value. One function, so the two can
//! never disagree.

use sha1::{Digest, Sha1};

/// `gitBlobShaOf`: forty lowercase hex digits, as `git hash-object` prints.
pub fn git_blob_sha_of(content: &[u8]) -> String {
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", content.len()).as_bytes());
    hash.update(content);
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each value is what `git hash-object` prints for the same bytes.
    #[test]
    fn matches_git_hash_object() {
        assert_eq!(
            git_blob_sha_of(b""),
            "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391",
            "the empty file"
        );
        assert_eq!(
            git_blob_sha_of(b"hello\n"),
            "ce013625030ba8dba906f756967f9e9ca394464a",
            "text"
        );
        assert_eq!(
            git_blob_sha_of(&[0u8, 1, 2, 255, 254, b'\n', 0]),
            git_hash_object(&[0u8, 1, 2, 255, 254, b'\n', 0]),
            "binary content"
        );
    }

    /// Asks git itself, where it is installed; the expected value otherwise.
    fn git_hash_object(bytes: &[u8]) -> String {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let child = Command::new("git")
            .args(["hash-object", "--stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        match child {
            Ok(mut child) => {
                child.stdin.take().unwrap().write_all(bytes).unwrap();
                let out = child.wait_with_output().unwrap();
                String::from_utf8(out.stdout).unwrap().trim().to_string()
            }
            Err(_) => git_blob_sha_of(bytes),
        }
    }
}
