//! Where Qt's text cursors stop: `QTextLayout::nextCursorPosition` and
//! `previousCursorPosition` (Qt 6.4) in their two modes, as `QLineEdit` and
//! `QPlainTextEdit` move with Left/Right (`SkipCharacters`, by grapheme
//! cluster) and Ctrl+Left/Right (`SkipWords`).
//!
//! Qt's words are not Unicode's: a word runs until white space or one of
//! `QTextEngine::atWordSeparator`'s 29 ASCII punctuation marks, a run of those
//! marks is a word of its own, and the white space after a word belongs to
//! it (Ctrl+Right lands on the start of the next word, not the end of this
//! one). `_` is not a separator, so `new_world` is one word.
//!
//! Positions here count Unicode scalar values (`char`s), where Qt counts
//! UTF-16 units; they agree on text without surrogate pairs.

use unicode_segmentation::UnicodeSegmentation;

/// `QTextLayout::CursorMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorMode {
    /// One grapheme cluster (Left, Right, Delete).
    SkipCharacters,
    /// One word, with the white space after it (Ctrl+Left, Ctrl+Right).
    SkipWords,
}

/// `QTextEngine::atWordSeparator`: the punctuation that ends a word.
pub fn is_word_separator(c: char) -> bool {
    matches!(
        c,
        '.' | ','
            | '?'
            | '!'
            | '@'
            | '#'
            | '$'
            | ':'
            | ';'
            | '-'
            | '<'
            | '>'
            | '['
            | ']'
            | '('
            | ')'
            | '{'
            | '}'
            | '='
            | '/'
            | '+'
            | '%'
            | '&'
            | '^'
            | '*'
            | '\''
            | '"'
            | '`'
            | '~'
            | '|'
            | '\\'
    )
}

/// The `whiteSpace` character attribute: `QChar::isSpace`.
pub fn is_white_space(c: char) -> bool {
    crate::qchar::is_space(c)
}

/// True at every position a grapheme cluster starts or the text ends
/// (`QCharAttributes::graphemeBoundary`), one entry per position `0..=len`.
pub fn grapheme_boundaries(text: &[char]) -> Vec<bool> {
    let mut out = vec![false; text.len() + 1];
    let s: String = text.iter().collect();
    // Byte offsets to char offsets.
    let mut byte_to_char = Vec::with_capacity(s.len() + 1);
    for (i, c) in text.iter().enumerate() {
        for _ in 0..c.len_utf8() {
            byte_to_char.push(i);
        }
    }
    byte_to_char.push(text.len());
    for (byte, _) in s.grapheme_indices(true) {
        out[byte_to_char[byte]] = true;
    }
    out[text.len()] = true;
    out
}

/// `QTextLayout::nextCursorPosition(pos, mode)` on one line of `text`.
pub fn next_cursor_position(text: &[char], pos: usize, mode: CursorMode) -> usize {
    let len = text.len();
    if pos >= len {
        return pos;
    }
    let mut pos = pos;
    match mode {
        CursorMode::SkipCharacters => {
            let boundaries = grapheme_boundaries(text);
            pos += 1;
            while pos < len && !boundaries[pos] {
                pos += 1;
            }
        }
        CursorMode::SkipWords => {
            if is_word_separator(text[pos]) {
                pos += 1;
                while pos < len && is_word_separator(text[pos]) {
                    pos += 1;
                }
            } else {
                while pos < len && !is_white_space(text[pos]) && !is_word_separator(text[pos]) {
                    pos += 1;
                }
            }
            while pos < len && is_white_space(text[pos]) {
                pos += 1;
            }
        }
    }
    pos
}

/// `QTextLayout::previousCursorPosition(pos, mode)` on one line of `text`.
pub fn previous_cursor_position(text: &[char], pos: usize, mode: CursorMode) -> usize {
    let len = text.len();
    if pos == 0 || pos > len {
        return pos;
    }
    let mut pos = pos;
    match mode {
        CursorMode::SkipCharacters => {
            let boundaries = grapheme_boundaries(text);
            pos -= 1;
            while pos > 0 && !boundaries[pos] {
                pos -= 1;
            }
        }
        CursorMode::SkipWords => {
            while pos > 0 && is_white_space(text[pos - 1]) {
                pos -= 1;
            }
            if pos > 0 && is_word_separator(text[pos - 1]) {
                pos -= 1;
                while pos > 0 && is_word_separator(text[pos - 1]) {
                    pos -= 1;
                }
            } else {
                while pos > 0 && !is_white_space(text[pos - 1]) && !is_word_separator(text[pos - 1])
                {
                    pos -= 1;
                }
            }
        }
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn words_stop_at_punctuation_runs_and_take_the_space_after() {
        let t = chars("hello brave new_world  foo.bar,baz");
        let mut stops = vec![];
        let mut p = 0;
        loop {
            let n = next_cursor_position(&t, p, CursorMode::SkipWords);
            if n == p {
                break;
            }
            stops.push(n);
            p = n;
        }
        assert_eq!(stops, [6, 12, 23, 26, 27, 30, 31, 34]);
        let mut back = vec![];
        let mut p = t.len();
        loop {
            let n = previous_cursor_position(&t, p, CursorMode::SkipWords);
            if n == p {
                break;
            }
            back.push(n);
            p = n;
        }
        assert_eq!(back, [31, 30, 27, 26, 23, 12, 6, 0]);
    }

    #[test]
    fn characters_move_by_grapheme() {
        // e + combining acute is one cluster; a flag is two scalars.
        let t = chars("e\u{301}x\u{1F1F3}\u{1F1F1}");
        assert_eq!(next_cursor_position(&t, 0, CursorMode::SkipCharacters), 2);
        assert_eq!(next_cursor_position(&t, 3, CursorMode::SkipCharacters), 5);
        assert_eq!(
            previous_cursor_position(&t, 5, CursorMode::SkipCharacters),
            3
        );
        assert_eq!(
            previous_cursor_position(&t, 2, CursorMode::SkipCharacters),
            0
        );
    }
}
