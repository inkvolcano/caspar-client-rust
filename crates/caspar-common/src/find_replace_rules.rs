//! `Common/FindReplaceRules.h`: find and replace in rundowns (build 310), the
//! text rules kept apart from the widgets.
//!
//! The replacement is literal: no pattern characters in what is looked for,
//! and no back-references in what replaces it - an operator types `\1` or `$1`
//! and gets exactly that. Whole words means the match does not touch a letter,
//! digit or underscore on either side.
//!
//! Positions are UTF-16 code units, as the original's `QString` indexes are,
//! and case is ignored by Qt's simple case folding, character by character.

/// The kinds of text that can be searched, each its own tick box. The values
/// are the original's flag bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Kind {
    /// The item's label in the rundown.
    Label = 1,
    /// A template field's value.
    FieldValue = 2,
    /// The operator note (299).
    Note = 4,
    /// An HTML item's page address.
    Url = 8,
    /// A custom command item's AMCP lines.
    AmcpCommand = 16,
    /// A shell command item's command line.
    ShellLine = 32,
}

/// What each kind is called in the window.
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

/// The search's tick boxes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Whether upper and lower case must match.
    pub match_case: bool,
    /// Whether a match must be a whole word.
    pub whole_words: bool,
}

/// A letter, a digit or an underscore, judged on one UTF-16 code unit as
/// `QString::at()` gives it.
fn is_word_unit(unit: u16) -> bool {
    qtcompat::qchar::unit_is_letter_or_number(unit) || unit == u16::from(b'_')
}

fn matches_utf16(text: &[u16], find: &[u16], options: &Options) -> Vec<usize> {
    let mut found = Vec::new();
    if find.is_empty() {
        return found;
    }

    let (folded_text, folded_find);
    let (haystack, needle) = if options.match_case {
        (text, find)
    } else {
        folded_text = qtcompat::qchar::folded_utf16(text);
        folded_find = qtcompat::qchar::folded_utf16(find);
        (folded_text.as_slice(), folded_find.as_slice())
    };

    let mut from = 0;
    while let Some(at) = qtcompat::string::index_of_utf16(haystack, needle, from) {
        let end = at + find.len();
        let clear_left = at == 0 || !is_word_unit(text[at - 1]) || !is_word_unit(find[0]);
        let clear_right =
            end >= text.len() || !is_word_unit(text[end]) || !is_word_unit(find[find.len() - 1]);
        if !options.whole_words || (clear_left && clear_right) {
            found.push(at);
            from = end;
        } else {
            from = at + 1;
        }
    }
    found
}

/// Whether `find` is in `text` at all, whole words aside: nearly every row
/// of a big show has no match, and this answers that without copying the
/// text into folded UTF-16 (Find All over 20,000 rows spent most of its time
/// there, item 289).
fn may_match(text: &str, find: &str, options: &Options) -> bool {
    if find.is_empty() {
        return false;
    }
    if options.match_case {
        text.contains(find)
    } else {
        qtcompat::string::contains_case_insensitive(text, find)
    }
}

/// Where each match starts, left to right, never overlapping, in UTF-16 code
/// units.
pub fn matches(text: &str, find: &str, options: &Options) -> Vec<usize> {
    if !may_match(text, find, options) {
        return Vec::new();
    }
    let text: Vec<u16> = text.encode_utf16().collect();
    let find: Vec<u16> = find.encode_utf16().collect();
    matches_utf16(&text, &find, options)
}

/// How many matches there are.
pub fn count(text: &str, find: &str, options: &Options) -> usize {
    matches(text, find, options).len()
}

/// The text with every match replaced, as typed.
pub fn replaced(text: &str, find: &str, with: &str, options: &Options) -> String {
    if !may_match(text, find, options) {
        return text.to_string();
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let find_units: Vec<u16> = find.encode_utf16().collect();
    let at = matches_utf16(&units, &find_units, options);
    if at.is_empty() {
        return text.to_string();
    }

    let with_units: Vec<u16> = with.encode_utf16().collect();
    let mut out: Vec<u16> = Vec::with_capacity(units.len());
    let mut from = 0;
    for start in at {
        out.extend_from_slice(&units[from..start]);
        out.extend_from_slice(&with_units);
        from = start + find_units.len();
    }
    out.extend_from_slice(&units[from..]);
    String::from_utf16_lossy(&out)
}

/// One line of text shown in the list: long text cut around its first match,
/// line breaks shown as a mark, so every match fits on its row. `room` is in
/// UTF-16 code units; the original's default is 80.
pub fn excerpt(text: &str, find: &str, options: &Options, room: usize) -> String {
    let flat = text.replace("\r\n", "\u{21b5} ").replace('\n', "\u{21b5} ");
    let units: Vec<u16> = flat.encode_utf16().collect();
    if units.len() <= room {
        return flat;
    }

    let find_units: Vec<u16> = find.encode_utf16().collect();
    let first = matches_utf16(&units, &find_units, options)
        .first()
        .copied()
        .unwrap_or(0);
    let mut start = first.saturating_sub(room / 3);
    if start + room > units.len() {
        start = units.len().saturating_sub(room);
    }
    let end = (start + room).min(units.len());
    let mut cut = String::from_utf16_lossy(&units[start..end]);
    if start > 0 {
        cut.insert(0, '\u{2026}');
    }
    if start + room < units.len() {
        cut.push('\u{2026}');
    }
    cut
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-findreplace.cpp`: what counts as a match, and
    //! what the text becomes.

    use super::*;

    fn expect(actual: String, expected: &str, what: &str) {
        assert!(
            actual == expected,
            "{what}\n        got      {actual}\n        expected {expected}"
        );
    }

    const PLAIN: Options = Options {
        match_case: false,
        whole_words: false,
    };
    const MATCH_CASE: Options = Options {
        match_case: true,
        whole_words: false,
    };
    const WORDS: Options = Options {
        match_case: false,
        whole_words: true,
    };

    #[test]
    fn replacing() {
        expect(
            replaced("Jan de Vries - Jan", "Jan", "Piet", &PLAIN),
            "Piet de Vries - Piet",
            "every match replaced",
        );
        expect(
            replaced("jan JAN Jan", "jan", "Piet", &PLAIN),
            "Piet Piet Piet",
            "case ignored unless asked",
        );
        expect(
            replaced("jan JAN Jan", "Jan", "Piet", &MATCH_CASE),
            "jan JAN Piet",
            "match case: only the exact spelling",
        );
        expect(
            replaced("Jan Janssen", "Jan", "Piet", &WORDS),
            "Piet Janssen",
            "whole words: not inside a longer word",
        );
        expect(
            replaced("Jan_2 Jan", "Jan", "Piet", &WORDS),
            "Jan_2 Piet",
            "an underscore is part of a word",
        );
        expect(
            replaced("(Jan)", "Jan", "Piet", &WORDS),
            "(Piet)",
            "brackets are not part of a word",
        );
        expect(
            replaced("score: 2-1", "2-1", "3-1", &WORDS),
            "score: 3-1",
            "whole words with a dash inside the search",
        );
        expect(
            replaced("a.b.c", ".", "/", &PLAIN),
            "a/b/c",
            "a dot is a dot, not a pattern",
        );
        expect(
            replaced("x+y", "+", "\\1 $1", &PLAIN),
            "x\\1 $1y",
            "the replacement is literal: no back-references",
        );
        expect(
            replaced("aaaa", "aa", "b", &PLAIN),
            "bb",
            "matches never overlap",
        );
        expect(
            replaced("aaa", "aa", "b", &PLAIN),
            "ba",
            "the leftover stays",
        );
        expect(
            replaced("Seizoen 2025", "2025", "", &PLAIN),
            "Seizoen ",
            "replacing with nothing removes it",
        );
        expect(
            replaced("unchanged", "", "x", &PLAIN),
            "unchanged",
            "nothing to look for: nothing changes",
        );
        expect(
            replaced("caf\u{e9}", "CAF\u{c9}", "bar", &PLAIN),
            "bar",
            "case ignored beyond ASCII",
        );
        expect(
            replaced("line one\nline two", "line", "Line", &MATCH_CASE),
            "Line one\nLine two",
            "across lines",
        );
    }

    #[test]
    fn counting() {
        assert!(
            count("Jan Janssen jan", "jan", &PLAIN) == 3,
            "count: three, any case"
        );
        assert!(
            count("Jan Janssen jan", "jan", &WORDS) == 2,
            "count: two whole words"
        );
        assert!(
            count("JanJan Jan", "Jan", &WORDS) == 1,
            "a whole word next to itself is not two words"
        );
        assert!(count("", "x", &PLAIN) == 0, "empty text: no match");
    }

    #[test]
    fn excerpts() {
        expect(
            excerpt("short text", "text", &PLAIN, 80),
            "short text",
            "short text shown whole",
        );
        expect(
            excerpt("one\ntwo", "two", &PLAIN, 80),
            "one\u{21b5} two",
            "a line break shown as a mark",
        );
        let long_text = format!("{}needle{}", "a".repeat(100), "b".repeat(100));
        let cut = excerpt(&long_text, "needle", &PLAIN, 40);
        assert!(
            cut.contains("needle") && cut.starts_with('\u{2026}') && cut.ends_with('\u{2026}'),
            "long text cut around its match, marked at both ends"
        );
        assert!(
            kind_text(Kind::Label) == "Label" && kind_text(Kind::ShellLine) == "Shell command",
            "what each kind is called"
        );
    }
}
