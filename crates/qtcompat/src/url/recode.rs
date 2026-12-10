//! Port of Qt 6.5 `qurlrecode.cpp`: the percent-encoding engine behind every
//! `QUrl` and `QUrlQuery` component.
//!
//! Qt works on UTF-16 code units; this port works on `char`s. The two agree
//! because every decision Qt makes on a non-ASCII unit is "keep it" or
//! "UTF-8-encode it", and Rust strings cannot hold the unpaired surrogates
//! that would tell them apart.

/// `QUrl::ComponentFormattingOption` values, same bits as Qt.
pub const PRETTY_DECODED: u32 = 0;
/// `QUrl::EncodeSpaces`.
pub const ENCODE_SPACES: u32 = 0x10_0000;
/// `QUrl::EncodeUnicode`.
pub const ENCODE_UNICODE: u32 = 0x20_0000;
/// `QUrl::EncodeDelimiters`.
pub const ENCODE_DELIMITERS: u32 = 0x40_0000 | 0x80_0000;
/// `QUrl::EncodeReserved`.
pub const ENCODE_RESERVED: u32 = 0x100_0000;
/// `QUrl::DecodeReserved`.
pub const DECODE_RESERVED: u32 = 0x200_0000;
/// `QUrl::FullyEncoded`.
pub const FULLY_ENCODED: u32 = ENCODE_SPACES | ENCODE_UNICODE | ENCODE_DELIMITERS | ENCODE_RESERVED;
/// `QUrl::FullyDecoded`.
pub const FULLY_DECODED: u32 = FULLY_ENCODED | DECODE_RESERVED | 0x400_0000;

const DECODE: u8 = 0;
const LEAVE: u8 = 1;
const ENCODE: u8 = 2;

/// A table modification as Qt writes it: low byte the character, high byte
/// the action.
pub type Modification = u16;

/// A modification that decodes `c`.
pub const fn decode(c: char) -> Modification {
    c as u16
}
/// A modification that leaves `c` as it is.
pub const fn leave(c: char) -> Modification {
    0x100 | c as u16
}
/// A modification that encodes `c`.
pub const fn encode(c: char) -> Modification {
    0x200 | c as u16
}

/// `defaultActionTable`, indexed by `c - ' '`.
#[rustfmt::skip]
const DEFAULT_ACTION_TABLE: [u8; 96] = [
    2, // space
    1, // '!' (sub-delim)
    2, // '"'
    1, // '#' (gen-delim)
    1, // '$' (gen-delim)
    2, // '%' (percent)
    1, // '&' (gen-delim)
    1, // "'" (sub-delim)
    1, // '(' (sub-delim)
    1, // ')' (sub-delim)
    1, // '*' (sub-delim)
    1, // '+' (sub-delim)
    1, // ',' (sub-delim)
    0, // '-' (unreserved)
    0, // '.' (unreserved)
    1, // '/' (gen-delim)
    0, 0, 0, 0, 0, // '0' to '4' (unreserved)
    0, 0, 0, 0, 0, // '5' to '9' (unreserved)
    1, // ':' (gen-delim)
    1, // ';' (sub-delim)
    2, // '<'
    1, // '=' (sub-delim)
    2, // '>'
    1, // '?' (gen-delim)
    1, // '@' (gen-delim)
    0, 0, 0, 0, 0, // 'A' to 'E' (unreserved)
    0, 0, 0, 0, 0, // 'F' to 'J' (unreserved)
    0, 0, 0, 0, 0, // 'K' to 'O' (unreserved)
    0, 0, 0, 0, 0, // 'P' to 'T' (unreserved)
    0, 0, 0, 0, 0, 0, // 'U' to 'Z' (unreserved)
    1, // '[' (gen-delim)
    2, // '\'
    1, // ']' (gen-delim)
    2, // '^'
    0, // '_' (unreserved)
    2, // '`'
    0, 0, 0, 0, 0, // 'a' to 'e' (unreserved)
    0, 0, 0, 0, 0, // 'f' to 'j' (unreserved)
    0, 0, 0, 0, 0, // 'k' to 'o' (unreserved)
    0, 0, 0, 0, 0, // 'p' to 't' (unreserved)
    0, 0, 0, 0, 0, 0, // 'u' to 'z' (unreserved)
    2, // '{'
    2, // '|'
    2, // '}'
    0, // '~' (unreserved)
    2, // BSKP
];

/// `reservedMask`: the characters `DecodeReserved` turns to "decode" are the
/// ones with a zero here ('"', '<', '>', '\', '^', '`', '{', '|', '}').
fn reserved_masked(index: usize) -> bool {
    matches!(
        (index as u8 + b' ') as char,
        '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}'
    )
}

fn is_hex(c: char) -> bool {
    c.is_ascii_hexdigit()
}

fn decode_nibble(c: char) -> u8 {
    c.to_digit(16).unwrap_or(0) as u8
}

const UPPER_HEX: &[u8; 16] = b"0123456789ABCDEF";

fn push_percent(out: &mut String, byte: u8) {
    out.push('%');
    out.push(UPPER_HEX[(byte >> 4) as usize] as char);
    out.push(UPPER_HEX[(byte & 0xf) as usize] as char);
}

/// `decodePercentEncoding`: the byte at `input[i..i + 3]` if it is `%XX`.
fn decode_percent(input: &[char], i: usize) -> Option<u8> {
    let c1 = *input.get(i + 1)?;
    let c2 = *input.get(i + 2)?;
    if !is_hex(c1) || !is_hex(c2) {
        return None;
    }
    Some(decode_nibble(c1) << 4 | decode_nibble(c2))
}

/// `QUtf8Functions::fromUtf8<QUrlUtf8Traits>`: decode one UTF-8 sequence whose
/// bytes are each written `%XX`, starting with the lead byte at `input[i]`.
/// Returns the character and the number of input chars consumed.
fn encoded_utf8_to_char(input: &[char], i: usize, lead: u8) -> Option<(char, usize)> {
    let (len, mut cp, min) = match lead {
        0xC2..=0xDF => (2, (lead & 0x1F) as u32, 0x80),
        0xE0..=0xEF => (3, (lead & 0x0F) as u32, 0x800),
        0xF0..=0xF4 => (4, (lead & 0x07) as u32, 0x10000),
        _ => return None,
    };
    for n in 1..len {
        let at = i + n * 3;
        // peekByte: a byte that is not '%' or not hex is never a continuation.
        if input.get(at) != Some(&'%') {
            return None;
        }
        let b = decode_percent(input, at)?;
        if b & 0xC0 != 0x80 {
            return None;
        }
        cp = cp << 6 | (b & 0x3F) as u32;
    }
    if cp < min || cp > 0x10FFFF || (0xD800..=0xDFFF).contains(&cp) {
        return None;
    }
    // allowNonCharacters = false
    if (0xFDD0..=0xFDEF).contains(&cp) || cp & 0xFFFE == 0xFFFE {
        return None;
    }
    char::from_u32(cp).map(|c| (c, len * 3))
}

fn is_non_character(cp: u32) -> bool {
    (0xFDD0..=0xFDEF).contains(&cp) || cp & 0xFFFE == 0xFFFE
}

/// `unicodeToEncodedUtf8`. Non-characters fail Qt's UTF-8 encoder, which then
/// writes each UTF-16 unit as a three-byte sequence of its own.
fn push_encoded_utf8(out: &mut String, c: char) {
    let cp = c as u32;
    if is_non_character(cp) {
        let mut units = [0u16; 2];
        for unit in c.encode_utf16(&mut units) {
            let u = *unit;
            push_percent(out, 0xE0 | (u >> 12) as u8);
            push_percent(out, 0x80 | ((u >> 6) as u8 & 0x3F));
            push_percent(out, 0x80 | (u as u8 & 0x3F));
        }
        return;
    }
    let mut buf = [0u8; 4];
    for b in c.encode_utf8(&mut buf).bytes() {
        push_percent(out, b);
    }
}

fn recode(input: &[char], encoding: u32, table: &[u8; 96], retry_bad_encoding: bool) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let c = input[i];
        let cu = c as u32;
        let mut action = ENCODE;
        if (0x20..0x80).contains(&cu) {
            action = table[(cu - 0x20) as usize];
            if action != ENCODE {
                out.push(c);
                i += 1;
                continue;
            }
        }

        // non_trivial:
        if c == '%' && retry_bad_encoding {
            out.push_str("%25");
            i += 1;
            continue;
        }
        if c == '%' {
            let decoded = if i + 2 >= input.len() {
                None
            } else {
                decode_percent(input, i)
            };
            let Some(decoded) = decoded else {
                return recode(input, encoding, table, true);
            };
            if decoded >= 0x80 {
                if encoding & ENCODE_UNICODE == 0 {
                    if let Some((ch, used)) = encoded_utf8_to_char(input, i, decoded) {
                        out.push(ch);
                        i += used;
                        continue;
                    }
                }
                action = LEAVE;
            } else if decoded >= 0x20 {
                action = table[(decoded - 0x20) as usize];
            }
            if action == DECODE {
                out.push(decoded as char);
            } else {
                out.push('%');
                out.push(input[i + 1].to_ascii_uppercase());
                out.push(input[i + 2].to_ascii_uppercase());
            }
            i += 3;
            continue;
        }
        if cu >= 0x80 {
            if encoding & ENCODE_UNICODE != 0 {
                push_encoded_utf8(&mut out, c);
            } else {
                out.push(c);
            }
            i += 1;
            continue;
        }
        // case 3: encode
        push_percent(&mut out, cu as u8);
        i += 1;
    }
    out
}

/// FullyDecoded: decode every `%XX`; give up (copy the input) on a bad one.
fn fully_decode(input: &str) -> Option<String> {
    if !input.contains('%') {
        return None;
    }
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if chars.len() - i < 3 || !is_hex(chars[i + 1]) || !is_hex(chars[i + 2]) {
                return Some(input.to_string());
            }
            let b = decode_nibble(chars[i + 1]) << 4 | decode_nibble(chars[i + 2]);
            out.push(if b >= 0x80 { '\u{FFFD}' } else { b as char });
            i += 3;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    Some(out)
}

/// `qt_urlRecode`. Returns `None` when nothing needed changing (Qt returns 0
/// and appends nothing), otherwise the recoded text.
pub fn url_recode(input: &str, encoding: u32, modifications: &[Modification]) -> Option<String> {
    if encoding & FULLY_DECODED == FULLY_DECODED {
        return fully_decode(input);
    }
    let mut table = DEFAULT_ACTION_TABLE;
    if encoding & DECODE_RESERVED != 0 {
        for (i, entry) in table.iter_mut().enumerate() {
            if reserved_masked(i) {
                *entry = DECODE;
            }
        }
    }
    if encoding & ENCODE_SPACES == 0 {
        table[0] = DECODE;
    }
    for m in modifications {
        table[((m & 0xff) as u8 - b' ') as usize] = (m >> 8) as u8;
    }
    let chars: Vec<char> = input.chars().collect();
    let out = recode(&chars, encoding, &table, false);
    if out == input {
        None
    } else {
        Some(out)
    }
}

/// `qt_urlRecode` followed by "or append the input unchanged".
pub fn recoded(input: &str, encoding: u32, modifications: &[Modification]) -> String {
    url_recode(input, encoding, modifications).unwrap_or_else(|| input.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_percent_turns_every_percent_into_25() {
        assert_eq!(recoded("%41%zz", 0, &[]), "%2541%25zz");
        assert_eq!(recoded("%41", 0, &[]), "A");
    }

    #[test]
    fn utf8_sequences_decode_unless_unicode_is_encoded() {
        assert_eq!(recoded("%c3%bc", 0, &[]), "ü");
        assert_eq!(recoded("%c3%bc", FULLY_ENCODED, &[]), "%C3%BC");
        assert_eq!(recoded("ü", FULLY_ENCODED, &[]), "%C3%BC");
        // overlong and lone continuation bytes stay encoded
        assert_eq!(recoded("%C0%80%80", 0, &[]), "%C0%80%80");
    }

    #[test]
    fn unchanged_input_reports_none() {
        assert_eq!(url_recode("abc", 0, &[]), None);
        assert_eq!(url_recode("%3A", 0, &[]), None);
        assert_eq!(url_recode("%3a", 0, &[]), Some("%3A".into()));
    }
}
