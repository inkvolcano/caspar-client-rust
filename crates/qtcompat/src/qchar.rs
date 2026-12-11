//! `QChar`'s character classes and case folding, from tables generated out of
//! Qt itself by `oracle/qtcompat/qchar_tables.cpp`. Rust's own Unicode
//! properties are newer and defined differently in places (Rust calls the
//! Devanagari vowel sign U+093E alphabetic; Qt does not call it a letter), so
//! these agree with Qt code point for code point instead.

use std::cmp::Ordering;

use crate::qchar_tables as tables;

fn in_ranges(ranges: &[(u32, u32)], code: u32) -> bool {
    ranges
        .binary_search_by(|&(low, high)| {
            if high < code {
                Ordering::Less
            } else if low > code {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        })
        .is_ok()
}

/// Whether Qt's own UTS #46 table (from the Unicode version Qt was built
/// with) makes a host name holding `c` invalid. The `idna` crate follows a
/// newer Unicode, so it maps or keeps some of these (Georgian capitals, code
/// points Qt's Unicode had not assigned, such as U+13600).
#[cfg(feature = "url")]
pub(crate) fn idna_rejected(c: char) -> bool {
    in_ranges(tables::IDNA_REJECTED, c as u32)
}

/// `QChar::isLetterOrNumber(char32_t)`: general category L* or N*.
pub fn is_letter_or_number(c: char) -> bool {
    in_ranges(tables::LETTER_OR_NUMBER, c as u32)
}

/// `QChar::isLetterOrNumber()` on one UTF-16 code unit, as `QString::at()`
/// hands it over: half of a surrogate pair is never a letter or a number.
pub fn unit_is_letter_or_number(unit: u16) -> bool {
    char::from_u32(unit as u32).is_some_and(is_letter_or_number)
}

/// `QChar::isLetterOrNumber()` judged per UTF-16 unit, for code that walks a
/// `QString` unit by unit: a character outside the basic plane is two
/// surrogates to Qt, and a surrogate is neither.
pub fn is_letter_or_number_bmp(c: char) -> bool {
    (c as u32) <= 0xFFFF && is_letter_or_number(c)
}

/// `QChar::isDigit(char32_t)`: general category Nd, so `٣` is a digit and
/// `²` is not.
pub fn is_digit(c: char) -> bool {
    in_ranges(tables::DIGIT, c as u32)
}

/// `QChar::isSpace(char32_t)`: what `QString::trimmed()` and
/// `simplified()` take off.
pub fn is_space(c: char) -> bool {
    in_ranges(tables::SPACE, c as u32)
}

/// The strong direction of a character (`QChar::direction` is `DirL`, or
/// `DirR`/`DirAL`), `None` for weak and neutral ones (digits, signs,
/// spaces, punctuation).
pub fn strong_direction(c: char) -> Option<Direction> {
    if in_ranges(tables::DIR_L, c as u32) {
        Some(Direction::LeftToRight)
    } else if in_ranges(tables::DIR_R_AL, c as u32) {
        Some(Direction::RightToLeft)
    } else {
        None
    }
}

/// A strong text direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Latin, Cyrillic, CJK...
    LeftToRight,
    /// Hebrew, Arabic (and the Arabic letter mark).
    RightToLeft,
}

/// `QString::isRightToLeft`: the first strong character is right-to-left.
/// Text with none (digits alone) is left-to-right.
pub fn is_right_to_left(text: &str) -> bool {
    text.chars().find_map(strong_direction) == Some(Direction::RightToLeft)
}

/// `QChar::toCaseFolded(char32_t)`: Unicode simple case folding.
pub fn to_case_folded(c: char) -> char {
    match tables::CASE_FOLD.binary_search_by_key(&(c as u32), |&(from, _)| from) {
        Ok(index) => char::from_u32(tables::CASE_FOLD[index].1).unwrap_or(c),
        Err(_) => c,
    }
}

/// UTF-16 with every code point case-folded, as Qt's case-insensitive
/// comparisons and searches see it. Simple folding never moves a character
/// between the BMP and the planes above it, so the result has the same length
/// and its offsets are the original's. A lone surrogate is kept as it is.
pub fn folded_utf16(units: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(units.len());
    for decoded in char::decode_utf16(units.iter().copied()) {
        match decoded {
            Ok(c) => {
                let mut buffer = [0u16; 2];
                out.extend_from_slice(to_case_folded(c).encode_utf16(&mut buffer));
            }
            Err(lone) => out.push(lone.unpaired_surrogate()),
        }
    }
    debug_assert_eq!(out.len(), units.len());
    out
}

/// [`folded_utf16`] of a Rust string.
pub fn folded(text: &str) -> Vec<u16> {
    folded_utf16(&text.encode_utf16().collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_and_folding_come_from_qt() {
        assert!(is_letter_or_number('a') && is_letter_or_number('7') && is_letter_or_number('é'));
        assert!(is_letter_or_number('東') && is_letter_or_number('½'));
        assert!(
            !is_letter_or_number('_') && !is_letter_or_number('-') && !is_letter_or_number(' ')
        );
        assert!('\u{093E}'.is_alphabetic() && !is_letter_or_number('\u{093E}'));
        assert!(!unit_is_letter_or_number(0xD835));

        assert!(is_digit('7') && is_digit('\u{0663}') && !is_digit('\u{00B2}') && !is_digit('x'));
        assert!(is_space('\u{3000}') && is_space('\u{85}') && !is_space('\u{200B}'));

        assert_eq!(to_case_folded('A'), 'a');
        assert_eq!(to_case_folded('É'), 'é');
        assert_eq!(to_case_folded('ς'), 'σ');
        assert_eq!(to_case_folded('ſ'), 's');
        assert_eq!(to_case_folded('ß'), 'ß');
    }
}
