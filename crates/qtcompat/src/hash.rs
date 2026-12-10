//! `QCryptographicHash` as the client uses it.

use md5::{Digest, Md5};

/// `QString(QCryptographicHash::hash(bytes, QCryptographicHash::Md5).toHex())`:
/// 32 lower-case hex digits.
pub fn md5_hex(bytes: &[u8]) -> String {
    let digest = Md5::digest(bytes);
    let mut hex = String::with_capacity(32);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}
