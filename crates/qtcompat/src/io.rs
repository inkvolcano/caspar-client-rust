//! `QIODevice` reading as the client opens its files.

/// What `QIODevice::readAll` gives for a file opened with `QIODevice::Text`:
/// every carriage return is dropped, on every platform, whether or not a line
/// feed follows it.
pub fn read_text_mode(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().copied().filter(|&b| b != b'\r').collect()
}
