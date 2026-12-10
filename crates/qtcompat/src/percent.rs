//! `QByteArray`'s percent encoding.

/// `QByteArray::fromPercentEncoding()`: a `%` with at least two bytes after it
/// takes those two as hex digits. Qt does not check that they are: a byte that
/// is not a hex digit is used as its raw value, and the two are combined as
/// `(a << 4) | b` - kept, so a damaged marker decodes to what Qt makes of it.
pub fn from_percent_encoding(input: &[u8]) -> Vec<u8> {
    fn digit(byte: u8) -> u32 {
        match byte {
            b'0'..=b'9' => (byte - b'0') as u32,
            b'a'..=b'f' => (byte - b'a' + 10) as u32,
            b'A'..=b'F' => (byte - b'A' + 10) as u32,
            other => other as u32,
        }
    }

    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'%' && i + 2 < input.len() {
            out.push(((digit(input[i + 1]) << 4) | digit(input[i + 2])) as u8);
            i += 3;
        } else {
            out.push(input[i]);
            i += 1;
        }
    }
    out
}

/// `QByteArray::toPercentEncoding()` with its defaults (and so
/// `QUrl::toPercentEncoding(text)` of the text's UTF-8): everything but
/// `A-Z a-z 0-9 - . _ ~` is written as `%XX` in capitals.
pub fn to_percent_encoding(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    for &byte in input {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte);
        } else {
            out.extend_from_slice(format!("%{byte:02X}").as_bytes());
        }
    }
    out
}

/// `QUrl::toPercentEncoding(text)`: [`to_percent_encoding`] of the UTF-8.
pub fn to_percent_encoding_str(text: &str) -> String {
    // Only ASCII comes out.
    String::from_utf8(to_percent_encoding(text.as_bytes())).expect("ASCII")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_quirks() {
        assert_eq!(from_percent_encoding(b"C%3A%2Fx%4"), b"C:/x%4");
        assert_eq!(to_percent_encoding("a b/é".as_bytes()), b"a%20b%2F%C3%A9");
        assert_eq!(to_percent_encoding_str("abc 1&2"), "abc%201%262");
        assert_eq!(to_percent_encoding_str("A-z_0.9~"), "A-z_0.9~");
    }
}
