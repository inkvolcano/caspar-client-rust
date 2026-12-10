//! `src/Common/FindReplaceRules.h`: literal find and replace over rundown text.
//!
//! Positions are counted in characters. Qt counts UTF-16 units; the two agree
//! for everything in the basic plane, and differ only in where an excerpt is
//! cut around an emoji.

use super::qt::is_letter_or_number;

/// The kinds of text that can be searched, each its own tick box (bit flags,
/// as in the original).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Label = 1,
    FieldValue = 2,
    Note = 4,
    Url = 8,
    AmcpCommand = 16,
    ShellLine = 32,
}

pub const ALL_KINDS: [Kind; 6] = [Kind::Label, Kind::FieldValue, Kind::Note, Kind::Url, Kind::AmcpCommand, Kind::ShellLine];

pub fn kind_text(kind: Kind) -> &'static str {
    match kind {
        Kind::Label => "Label",
        Kind::FieldValue => "Field value",
        Kind::Note => "Note",
        Kind::Url => "Page address",
        Kind::AmcpCommand => "AMCP command",
        Kind::ShellLine => "Shell command",
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    pub match_case: bool,
    pub whole_words: bool,
}

pub fn is_word_character(c: char) -> bool {
    is_letter_or_number(c) || c == '_'
}

fn fold(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

fn index_of(text: &[char], find: &[char], from: usize, case_sensitive: bool) -> Option<usize> {
    if find.len() > text.len() {
        return None;
    }
    (from..=text.len() - find.len()).find(|&at| {
        text[at..at + find.len()]
            .iter()
            .zip(find)
            .all(|(a, b)| if case_sensitive { a == b } else { fold(*a) == fold(*b) })
    })
}

/// Where each match starts, left to right, never overlapping.
pub fn matches(text: &str, find: &str, options: Options) -> Vec<usize> {
    let text: Vec<char> = text.chars().collect();
    let find: Vec<char> = find.chars().collect();
    let mut found = Vec::new();
    if find.is_empty() {
        return found;
    }
    let mut from = 0;
    while let Some(at) = index_of(&text, &find, from, options.match_case) {
        let end = at + find.len();
        let clear_left = at == 0 || !is_word_character(text[at - 1]) || !is_word_character(find[0]);
        let clear_right =
            end >= text.len() || !is_word_character(text[end]) || !is_word_character(find[find.len() - 1]);
        if !options.whole_words || (clear_left && clear_right) {
            found.push(at);
            from = end;
        } else {
            from = at + 1;
        }
    }
    found
}

pub fn count(text: &str, find: &str, options: Options) -> usize {
    matches(text, find, options).len()
}

/// The text with every match replaced, as typed.
pub fn replaced(text: &str, find: &str, with: &str, options: Options) -> String {
    let at = matches(text, find, options);
    if at.is_empty() {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let len = find.chars().count();
    let mut out = String::new();
    let mut from = 0;
    for start in at {
        out.extend(&chars[from..start]);
        out.push_str(with);
        from = start + len;
    }
    out.extend(&chars[from..]);
    out
}

/// One line of text for the list: long text cut around its first match.
pub fn excerpt(text: &str, find: &str, options: Options, room: usize) -> String {
    let flat = text.replace("\r\n", "\u{21b5} ").replace('\n', "\u{21b5} ");
    let chars: Vec<char> = flat.chars().collect();
    if chars.len() <= room {
        return flat;
    }
    let at = matches(&flat, find, options);
    let first = at.first().copied().unwrap_or(0);
    let mut start = first.saturating_sub(room / 3);
    if start + room > chars.len() {
        start = chars.len().saturating_sub(room);
    }
    let end = (start + room).min(chars.len());
    let mut cut: String = chars[start..end].iter().collect();
    if start > 0 {
        cut = format!("\u{2026}{cut}");
    }
    if start + room < chars.len() {
        cut.push('\u{2026}');
    }
    cut
}
