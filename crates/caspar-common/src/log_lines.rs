//! `Common/LogLines.h`: the client's own log, read back for Help > Show Log.
//!
//! Each entry is written as
//!
//! ```text
//! [2026-11-15 09:38:20.246] [8990] [W] QObject::connect: No such slot ...
//! ```
//!
//! with the level D(ebug), I(nfo), W(arning), C(ritical) or F(atal). A line
//! that does not start with `[` belongs to the entry before it (a long message,
//! a stack), so it is kept with it, and filtered with it.

use regex::Regex;
use std::sync::OnceLock;

/// `LogLines::Entry`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    /// `"2026-11-15 09:38:20.246"`, empty for text before the first entry.
    pub time: String,
    /// D, I, W, C, F; `'?'` when the line has none.
    pub level: char,
    /// The message, continuation lines included.
    pub text: String,
}

/// `LogLines::Filter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Every entry.
    Everything,
    /// Warnings and errors only.
    WarningsAndErrors,
    /// Errors only.
    Errors,
}

/// `QString::contains(needle, Qt::CaseInsensitive)`.
fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

/// `LogLines::passes`: whether an entry is shown under a filter and a search.
/// The search ignores case and the spaces around it.
pub fn passes(entry: &Entry, filter: Filter, search: &str) -> bool {
    let level = entry.level;
    if filter == Filter::WarningsAndErrors && !matches!(level, 'W' | 'C' | 'F') {
        return false;
    }
    if filter == Filter::Errors && !matches!(level, 'C' | 'F') {
        return false;
    }
    let search = search.trim();
    search.is_empty() || contains_ci(&entry.text, search)
}

fn head() -> &'static Regex {
    static HEAD: OnceLock<Regex> = OnceLock::new();
    HEAD.get_or_init(|| {
        Regex::new(
            r"^\[([0-9]{4}-[0-9][0-9]-[0-9][0-9] [0-9][0-9]:[0-9][0-9]:[0-9][0-9]\.[0-9]+)\](?-u:\s)+\[[^\]]*\](?-u:\s)+\[([DIWCF])\](?-u:\s)?(.*)$",
        )
        .unwrap()
    })
}

/// `LogLines::Reader`: reads log text into entries, in pieces, as a growing
/// file is followed.
///
/// A piece can end in the middle of a line; that part is held until the rest
/// arrives, so a message is never cut in two. The entry being read is held
/// too, until the next one starts or [`Reader::flush`] is called.
#[derive(Debug, Clone, Default)]
pub struct Reader {
    rest: String,
    open: Entry,
    has_open: bool,
}

impl Reader {
    /// Creates a `Reader` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The entries finished by this piece.
    pub fn feed(&mut self, piece: &str) -> Vec<Entry> {
        let mut done = Vec::new();
        self.rest.push_str(piece);

        let mut from = 0;
        while let Some(offset) = self.rest[from..].find('\n') {
            let newline = from + offset;
            let mut line = &self.rest[from..newline];
            from = newline + 1;
            if let Some(stripped) = line.strip_suffix('\r') {
                line = stripped;
            }

            if let Some(m) = head().captures(line) {
                if self.has_open {
                    done.push(std::mem::take(&mut self.open));
                }
                self.open = Entry {
                    time: m[1].to_string(),
                    level: m[2].chars().next().unwrap_or('?'),
                    text: m[3].to_string(),
                };
                self.has_open = true;
            } else if self.has_open {
                self.open.text.push('\n');
                self.open.text.push_str(line);
            } else {
                self.open = Entry {
                    time: String::new(),
                    level: '?',
                    text: line.to_string(),
                };
                self.has_open = true;
            }
        }

        self.rest.drain(..from);
        done
    }

    /// The entry still being read, if any, without finishing it.
    pub fn peek(&self) -> Option<&Entry> {
        self.has_open.then_some(&self.open)
    }

    /// The entry still being read, and an unfinished last line, as done.
    pub fn flush(&mut self) -> Vec<Entry> {
        let mut done = Vec::new();
        if !self.rest.is_empty() {
            done.extend(self.feed("\n"));
        }
        if self.has_open {
            done.push(std::mem::take(&mut self.open));
        }
        self.has_open = false;
        self.open = Entry::default();
        done
    }
}

/// `LogLines::parse`: a whole log at once.
pub fn parse(text: &str) -> Vec<Entry> {
    let mut reader = Reader::new();
    let mut entries = reader.feed(text);
    entries.extend(reader.flush());
    entries
}

/// `LogLines::format`: time of day, level and message, two spaces apart.
pub fn format(entry: &Entry) -> String {
    if entry.time.is_empty() {
        return entry.text.clone();
    }
    // QString::mid(11) counts UTF-16 units; the time is all BMP characters.
    let time: String = entry.time.chars().skip(11).collect();
    format!("{}  {}  {}", time, entry.level, entry.text)
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-loglines.cpp`.

    use super::*;

    // Lines as the client writes them, from a real log of 2026-11-15.
    const LOG: &str = "[2026-11-15 09:38:20.246] [8990] [D] Starting CasparCG Client 2.3.1.fc570e46a6\r\n\
        [2026-11-15 09:38:23.785] [8990] [W] QObject::connect: No such slot RundownWidget::tabCloseRequested(int)\r\n\
        [2026-11-15 09:38:24.595] [8990] [I] libpng warning: iCCP: known incorrect sRGB profile\r\n\
        [2026-11-15 09:38:25.001] [8990] [C] Failed to execute sql query: SELECT 1\r\n    \
        second line of the same message\r\n\
        [2026-11-15 09:38:27.314] [8990] [D] Starting the client took 7061 ms\r\n";

    #[test]
    fn log_lines() {
        let log = LOG;
        assert!(
            log.contains("\r\n    second line"),
            "the continuation line keeps its indent"
        );

        let entries = parse(log);
        assert_eq!(entries.len(), 5, "five entries: {}", entries.len());
        assert!(
            entries[1].level == 'W'
                && entries[1].time == "2026-11-15 09:38:23.785"
                && entries[1].text.starts_with("QObject::connect"),
            "time, level and message read"
        );
        assert_eq!(
            entries[3].text,
            "Failed to execute sql query: SELECT 1\n    second line of the same message",
            "a line without a head belongs to the entry before it"
        );

        let (mut warnings, mut errors, mut matching) = (0, 0, 0);
        for entry in &entries {
            warnings += passes(entry, Filter::WarningsAndErrors, "") as i32;
            errors += passes(entry, Filter::Errors, "") as i32;
            matching += passes(entry, Filter::Everything, "  STARTING ") as i32;
        }
        assert!(
            warnings == 2 && errors == 1,
            "warnings and errors: 2; errors only: 1"
        );
        assert_eq!(matching, 2, "search ignores case and the spaces around it");
        assert!(
            passes(&entries[3], Filter::Errors, "second line"),
            "and finds a word on a continuation line"
        );

        // Following a log that is still being written: text arrives in pieces,
        // cut anywhere - here in the middle of the second line, then of the
        // fourth. The log is ASCII, so byte offsets are the original's
        // character offsets.
        let mut reader = Reader::new();
        let mut followed = reader.feed(&log[..140]);
        assert!(
            followed.is_empty(),
            "an entry is finished only once the next one has fully arrived: {}",
            followed.len()
        );
        followed.extend(reader.feed(&log[140..290]));
        followed.extend(reader.feed(&log[290..]));
        assert!(
            reader
                .peek()
                .is_some_and(|e| e.text.starts_with("Starting the client took")),
            "the entry still being written can be seen before it is finished"
        );
        followed.extend(reader.flush());
        assert!(
            followed.len() == entries.len()
                && followed[1].text == entries[1].text
                && followed[3].text == entries[3].text,
            "and the pieces read the same as the whole, no message cut in two"
        );

        assert!(
            format(&entries[1]).starts_with("09:38:23.785  W  QObject::connect"),
            "shown with its time, level and message"
        );
        assert_eq!(
            parse("not a log line\n")[0].level,
            '?',
            "text that is not an entry is still shown"
        );
    }
}
