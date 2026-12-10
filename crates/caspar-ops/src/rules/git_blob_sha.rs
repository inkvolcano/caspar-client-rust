//! `src/Common/GitBlobSha.h`: how Git names a file's contents, sha1 of
//! `"blob <length>\0"` then the bytes.

use sha1::{Digest, Sha1};

pub fn git_blob_sha_of(content: &[u8]) -> String {
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", content.len()).as_bytes());
    hash.update(content);
    hex(&hash.finalize())
}

/// sha1 of the bytes as lowercase hex, `QCryptographicHash::hash(.., Sha1).toHex()`.
pub fn sha1_hex(content: &[u8]) -> String {
    hex(&Sha1::digest(content))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
