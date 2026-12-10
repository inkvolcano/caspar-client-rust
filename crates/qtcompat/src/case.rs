//! `QString::toUpper` and `QString::toLower`.
//!
//! Qt maps each character on its own, from the Unicode tables it was built
//! with. Rust's `str::to_uppercase`/`to_lowercase` differ in two ways:
//!
//! - Rust's tables are newer. The case pairs added in Unicode 16 and 17
//!   (Cyrillic tje, Latin additions, Garay, Beria Erfe) are left unchanged
//!   by Qt 6.4 and 6.5; the lists below were made by comparing every code
//!   point through Qt 6.4.2 with Rust's mapping.
//! - Rust lower-cases a word-final capital sigma to `ς`; Qt always gives `σ`.
//!
//! Found by caspar-playout's `tests/differential.rs` (template data sent in
//! upper case).

/// Characters Rust upper-cases that Qt leaves as they are.
const UPPER_UNCHANGED: &[(u32, u32)] = &[
    (0x19b, 0x19b),
    (0x264, 0x264),
    (0x1c8a, 0x1c8a),
    (0xa7cd, 0xa7cd),
    (0xa7cf, 0xa7cf),
    (0xa7d3, 0xa7d3),
    (0xa7d5, 0xa7d5),
    (0xa7db, 0xa7db),
    (0x10d70, 0x10d85),
    (0x16ebb, 0x16ed3),
];

/// Characters Rust lower-cases that Qt leaves as they are.
const LOWER_UNCHANGED: &[(u32, u32)] = &[
    (0x1c89, 0x1c89),
    (0xa7cb, 0xa7cc),
    (0xa7ce, 0xa7ce),
    (0xa7d2, 0xa7d2),
    (0xa7d4, 0xa7d4),
    (0xa7da, 0xa7da),
    (0xa7dc, 0xa7dc),
    (0x10d50, 0x10d65),
    (0x16ea0, 0x16eb8),
];

fn listed(table: &[(u32, u32)], c: char) -> bool {
    let c = c as u32;
    table.iter().any(|&(from, to)| (from..=to).contains(&c))
}

/// `QString::toUpper()`: full (special-casing) upper case, `ß` → `SS`.
pub fn to_upper(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if listed(UPPER_UNCHANGED, c) {
            out.push(c);
        } else {
            out.extend(c.to_uppercase());
        }
    }
    out
}

/// `QString::toLower()`: per character, so a final sigma is `σ`.
pub fn to_lower(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if listed(LOWER_UNCHANGED, c) {
            out.push(c);
        } else {
            out.extend(c.to_lowercase());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_qt_6_4() {
        // Printed by Qt 6.4.2: QString("ΑΣ ΑΣΑ").toLower(), and toUpper of
        // special-cased letters.
        assert_eq!(to_lower("ΑΣ ΑΣΑ"), "ασ ασα");
        assert_eq!(to_upper("ŉ ǰ ﬃ İ straße"), "ʼN J̌ FFI İ STRASSE");
        assert_eq!(to_upper("\u{1c8a}\u{10d70}a"), "\u{1c8a}\u{10d70}A");
        assert_eq!(to_lower("\u{1c89}\u{a7cb}A"), "\u{1c89}\u{a7cb}a");
    }
}
