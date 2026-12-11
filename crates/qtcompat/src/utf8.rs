//! Qt's UTF-8 decoding: `QString::fromUtf8` for whole buffers and the
//! stateful `QStringDecoder` (Qt 5's `QTextDecoder`) for a stream read in
//! pieces, quirks included, and `QString::toUtf8` of UTF-16 that may hold a
//! lone surrogate.

/// `QString::fromUtf8()`: every byte that does not belong to a complete,
/// valid sequence becomes its own U+FFFD. (Rust's lossy decoding gives one
/// U+FFFD for a whole broken sequence, so `F0 9F 8E` is three to Qt and one to
/// Rust.) A byte order mark at the very start is dropped, as Qt drops it.
pub fn from_utf8(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        for _ in chunk.invalid() {
            out.push('\u{FFFD}');
        }
    }
    out
}

/// `QString::toUtf8()` of UTF-16 that may hold lone surrogates: Qt writes each
/// lone surrogate as `?`. (A JSON `"\ud800"` escape is one way to make one.)
pub fn utf16_to_string(units: &[u16]) -> String {
    char::decode_utf16(units.iter().copied())
        .map(|unit| unit.unwrap_or('?'))
        .collect()
}

/// The stateful UTF-8 `QStringDecoder` (`QTextDecoder` in Qt 5) that the
/// client reads sockets through, quirks included, as measured against Qt 6.4:
///
/// * a byte that does not start or continue a valid character becomes one
///   U+FFFD, and decoding restarts at the next byte - so `E2 82 41` is two
///   replacements and an `A`, not one;
/// * a sequence cut off by the end of a read is held for the next, provided
///   every byte so far is a continuation byte (its validity is only judged
///   once it is complete);
/// * a held sequence that the next read does not complete validly becomes one
///   U+FFFD, and the first byte of that read is lost - decoding resumes at its
///   second byte, whatever went wrong;
/// * a byte order mark is dropped only as the very first character.
#[derive(Debug, Default, Clone)]
pub struct Utf8Decoder {
    held: Vec<u8>,
    header_done: bool,
}

fn sequence_length(lead: u8) -> Option<usize> {
    match lead {
        0xC2..=0xDF => Some(2),
        0xE0..=0xEF => Some(3),
        0xF0..=0xF4 => Some(4),
        _ => None,
    }
}

fn is_continuation(byte: u8) -> bool {
    (0x80..=0xBF).contains(&byte)
}

impl Utf8Decoder {
    /// A decoder at the start of a stream.
    pub fn new() -> Self {
        Self::default()
    }

    /// Decodes one read's bytes.
    pub fn decode(&mut self, bytes: &[u8]) -> String {
        let mut out = String::new();
        self.decode_into(bytes, &mut out);
        out
    }

    /// Whether a sequence cut off by the last read is waiting for the next.
    pub fn has_pending(&self) -> bool {
        !self.held.is_empty()
    }

    fn emit(&mut self, c: char, out: &mut String) {
        if !self.header_done {
            self.header_done = true;
            if c == '\u{FEFF}' {
                return;
            }
        }
        out.push(c);
    }

    /// Decodes one read's bytes onto the end of `out`.
    pub fn decode_into(&mut self, bytes: &[u8], out: &mut String) {
        let mut i = 0;

        if !self.held.is_empty() {
            let needed = sequence_length(self.held[0]).expect("only a valid lead is held");
            let mut sequence = std::mem::take(&mut self.held);
            let mut failed = false;
            while sequence.len() < needed && i < bytes.len() {
                if !is_continuation(bytes[i]) {
                    failed = true;
                    break;
                }
                sequence.push(bytes[i]);
                i += 1;
            }
            if !failed && sequence.len() < needed {
                self.held = sequence;
                return;
            }
            match (!failed)
                .then(|| std::str::from_utf8(&sequence).ok())
                .flatten()
            {
                Some(text) => {
                    let c = text.chars().next().expect("one character");
                    self.emit(c, out);
                }
                None => {
                    self.emit('\u{FFFD}', out);
                    i = 1.min(bytes.len());
                }
            }
        }

        while i < bytes.len() {
            let byte = bytes[i];
            if byte < 0x80 {
                self.emit(byte as char, out);
                i += 1;
                continue;
            }
            let Some(needed) = sequence_length(byte) else {
                self.emit('\u{FFFD}', out);
                i += 1;
                continue;
            };
            let available = bytes.len() - i;
            if available < needed {
                if bytes[i + 1..].iter().all(|b| is_continuation(*b)) {
                    self.held = bytes[i..].to_vec();
                    return;
                }
                self.emit('\u{FFFD}', out);
                i += 1;
                continue;
            }
            match std::str::from_utf8(&bytes[i..i + needed]) {
                Ok(text) => {
                    let c = text.chars().next().expect("one character");
                    self.emit(c, out);
                    i += needed;
                }
                Err(_) => {
                    self.emit('\u{FFFD}', out);
                    i += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_sequence_is_pending_until_the_next_read() {
        let mut d = Utf8Decoder::new();
        assert!(!d.has_pending());
        assert_eq!(d.decode(b"a\xc3"), "a");
        assert!(d.has_pending());
        assert_eq!(d.decode(b"\xa9"), "\u{e9}");
        assert!(!d.has_pending());
    }

    #[test]
    fn from_utf8_replaces_each_bad_byte() {
        assert_eq!(from_utf8(b"a\xe2\x82"), "a\u{FFFD}\u{FFFD}");
        assert_eq!(from_utf8(b"\xed\xa0\x80"), "\u{FFFD}\u{FFFD}\u{FFFD}");
        assert_eq!(
            from_utf8(b"\xF0\x9F\x8Ex\xC3\xA9"),
            "\u{FFFD}\u{FFFD}\u{FFFD}x\u{e9}"
        );
        assert_eq!(from_utf8(b"\xef\xbb\xbfbom"), "bom");
        assert_eq!(from_utf8(b"a\xef\xbb\xbf"), "a\u{FEFF}");
    }

    #[test]
    fn lone_surrogates_become_question_marks() {
        assert_eq!(utf16_to_string(&[0x2f, 0xdfa5, 0xd83c]), "/??");
        assert_eq!(utf16_to_string(&[0xd83c, 0xdfa5]), "\u{1F3A5}");
    }

    #[test]
    fn decoder_matches_qt_across_reads() {
        // Measured against Qt 6.4's QStringDecoder by caspar-amcp's oracle.
        let cases: &[(&[&[u8]], &str)] = &[
            (&[b"\xE2\x82", b"AB"], "\u{FFFD}B"),
            (&[b"\xE2", b"\x82A"], "\u{FFFD}A"),
            (&[b"\xE2", b"\xE2\x82\xAC"], "\u{FFFD}\u{FFFD}\u{FFFD}"),
            (&[b"\xF0\x9F", b"\x98AB"], "\u{FFFD}AB"),
            (&[b"\xE2\x82", b"\x80\x80B"], "\u{2080}\u{FFFD}B"),
            (&[b"\xED", b"\xA0\x80A"], "\u{FFFD}\u{FFFD}A"),
            (&[b"\xED\xA0", b"\x80A"], "\u{FFFD}A"),
            (&[b"\xC0"], "\u{FFFD}"),
            (&[b"\xC0\x80A"], "\u{FFFD}\u{FFFD}A"),
            (&[b"\xE2A"], "\u{FFFD}A"),
            (&[b"\xF0\x9F\x98"], ""),
            (&[b"\xF0\x9F\x98", b"\x80"], "\u{1F600}"),
            (&[b"\xEF\xBB\xBFA"], "A"),
            (&[b"A", b"\xEF\xBB\xBFB"], "A\u{FEFF}B"),
            (&[b"\xEF", b"\xBB", b"\xBFA"], "A"),
            (&[b"\xEF\xBB\xBF", b"\xEF\xBB\xBFA"], "\u{FEFF}A"),
            (&[b"\xEF\xBB", b"A"], "\u{FFFD}"),
        ];
        for (chunks, wanted) in cases {
            let mut d = Utf8Decoder::new();
            let got: String = chunks.iter().map(|c| d.decode(c)).collect();
            assert_eq!(&got, wanted, "{chunks:x?}");
        }
    }
}
