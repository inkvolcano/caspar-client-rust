//! Reading what a server says: `AmcpDevice::readMessage` and its parser.
//!
//! AMCP replies start with a header line, `<code> <COMMAND> ...`, and the code
//! decides how many lines follow:
//!
//! * `200` - several lines of data, ended by an empty line;
//! * `201` and `400` - exactly one more line;
//! * anything else - the header is the whole reply.
//!
//! One deliberate difference from the original: it did not reset after a
//! failed reply (code 400 and up), so after a `400 ERROR` it waited for a
//! second line forever and every later reply - and every connection change -
//! was swallowed; after a one-line failure the next reply was reported with the
//! failed line as its first line. Here every reply ends with a reset.

/// `AmcpDevice::AmcpDeviceCommand`: which command a reply answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmcpCommand {
    /// No known command: a header the client does not recognise.
    None,
    /// Not a reply: the connection came up or went down.
    ConnectionState,
    /// `LOAD`.
    Load,
    /// `LOADBG`.
    LoadBg,
    /// `PLAY`.
    Play,
    /// `STOP`.
    Stop,
    /// `CG`.
    Cg,
    /// `CLS`.
    Cls,
    /// `CINF`.
    Cinf,
    /// `VERSION`.
    Version,
    /// `TLS`.
    Tls,
    /// `INFO`.
    Info,
    /// `INFO SYSTEM`.
    InfoSystem,
    /// `DATA LIST`.
    DataList,
    /// `DATA RETRIEVE`.
    DataRetrieve,
    /// `CLEAR`.
    Clear,
    /// `SET`.
    Set,
    /// `MIXER`.
    Mixer,
    /// `CALL`.
    Call,
    /// `REMOVE`.
    Remove,
    /// `ADD`.
    Add,
    /// `SWAP`.
    Swap,
    /// `STATUS`.
    Status,
    /// `ERROR`.
    Error,
    /// `THUMBNAIL LIST`.
    ThumbnailList,
    /// `THUMBNAIL RETRIEVE`.
    ThumbnailRetrieve,
}

impl AmcpCommand {
    /// `AmcpDevice::translateCommand`.
    pub fn translate(command: &str) -> AmcpCommand {
        match command {
            "LOAD" => AmcpCommand::Load,
            "LOADBG" => AmcpCommand::LoadBg,
            "PLAY" => AmcpCommand::Play,
            "STOP" => AmcpCommand::Stop,
            "CG" => AmcpCommand::Cg,
            "CLS" => AmcpCommand::Cls,
            "CINF" => AmcpCommand::Cinf,
            "VERSION" => AmcpCommand::Version,
            "TLS" => AmcpCommand::Tls,
            "INFO" => AmcpCommand::Info,
            "INFO SYSTEM" => AmcpCommand::InfoSystem,
            "DATA LIST" => AmcpCommand::DataList,
            "DATA RETRIEVE" => AmcpCommand::DataRetrieve,
            "CLEAR" => AmcpCommand::Clear,
            "SET" => AmcpCommand::Set,
            "MIXER" => AmcpCommand::Mixer,
            "CALL" => AmcpCommand::Call,
            "REMOVE" => AmcpCommand::Remove,
            "ADD" => AmcpCommand::Add,
            "SWAP" => AmcpCommand::Swap,
            "STATUS" => AmcpCommand::Status,
            "ERROR" => AmcpCommand::Error,
            "THUMBNAIL LIST" => AmcpCommand::ThumbnailList,
            "THUMBNAIL RETRIEVE" => AmcpCommand::ThumbnailRetrieve,
            _ => AmcpCommand::None,
        }
    }
}

/// A whole reply: the header's code, the command it answers, and every line
/// including the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// The header's code: `200`, `201`, `400`, `404`...
    pub code: i32,
    /// The command the header names.
    pub command: AmcpCommand,
    /// Every line of the reply, the header first, without `\r\n`.
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// The original also declares an "expecting one line" state that nothing ever
/// enters: a one-line reply is complete at its header.
enum State {
    Header,
    Twoline,
    Multiline,
}

/// The reply state machine, fed one line (without its `\r\n`) at a time.
#[derive(Debug, Clone)]
pub struct ReplyParser {
    state: State,
    code: i32,
    command: AmcpCommand,
    response: Vec<String>,
}

impl Default for ReplyParser {
    fn default() -> Self {
        ReplyParser {
            state: State::Header,
            code: 0,
            command: AmcpCommand::None,
            response: Vec::new(),
        }
    }
}

impl ReplyParser {
    /// A parser waiting for a header.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one line; a reply comes back when it is complete.
    pub fn feed_line(&mut self, line: &str) -> Option<Reply> {
        match self.state {
            State::Header => self.parse_header(line),
            State::Twoline => self.parse_twoline(line),
            State::Multiline => self.parse_multiline(line),
        }
    }

    /// `AmcpDevice::resetDevice`: forget any reply in progress. The connection
    /// calls this when it connects or drops, as the original's notification
    /// of a connection change did.
    pub fn reset(&mut self) {
        *self = ReplyParser::default();
    }

    /// True while part of a reply has been read.
    pub fn is_mid_reply(&self) -> bool {
        !self.response.is_empty()
    }

    fn parse_header(&mut self, line: &str) -> Option<Reply> {
        if line.is_empty() {
            return None;
        }

        // QString::split(" ") keeps empty parts, so two spaces make an empty
        // token, exactly as here.
        let tokens: Vec<&str> = line.split(' ').collect();
        self.code = qtcompat::to_int(tokens[0]).unwrap_or(0);

        match self.code {
            200 => self.state = State::Multiline,
            201 | 400 => self.state = State::Twoline,
            _ => {
                // Every failure the server can report lands here, named so it
                // can be attributed to the command that failed.
                if tokens.len() > 1 {
                    self.command = AmcpCommand::translate(tokens[1]);
                }
                return self.parse_oneline(line);
            }
        }

        // The original indexes the second token unconditionally and would
        // crash on a bare "200"; such a header answers no known command.
        self.command = tokens
            .get(1)
            .map(|t| AmcpCommand::translate(t))
            .unwrap_or(AmcpCommand::None);
        if tokens.len() > 3 {
            self.command = AmcpCommand::translate(&format!("{} {}", tokens[1], tokens[2]));
        }

        self.response.push(line.to_string());
        None
    }

    fn parse_oneline(&mut self, line: &str) -> Option<Reply> {
        self.response.push(line.to_string());
        Some(self.take())
    }

    fn parse_twoline(&mut self, line: &str) -> Option<Reply> {
        self.response.push(line.to_string());
        if self.response.len() == 2 {
            return Some(self.take());
        }
        None
    }

    fn parse_multiline(&mut self, line: &str) -> Option<Reply> {
        if line.is_empty() {
            return Some(self.take());
        }
        self.response.push(line.to_string());
        None
    }

    fn take(&mut self) -> Reply {
        let reply = Reply {
            code: self.code,
            command: self.command,
            lines: std::mem::take(&mut self.response),
        };
        self.reset();
        reply
    }
}

/// `readMessage`'s framing: bytes in, `\r\n`-terminated lines out.
///
/// A lone `\n` is not a line end; it stays inside the line.
#[derive(Debug, Default, Clone)]
pub struct LineDecoder {
    decoder: QtUtf8Decoder,
    fragments: String,
}

impl LineDecoder {
    /// A decoder at the start of a connection: nothing held, BOM not yet seen.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add what the socket delivered and take every complete line.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.decoder.decode_into(bytes, &mut self.fragments);

        // Lines are cut from a moving offset and the consumed front removed
        // once per read. Removing each line from the front as the original
        // does is cheap on a QString (Qt 6 moves its start pointer) but moves
        // the rest of the buffer on a String: a 40,000-line reply arriving in
        // one read took 1.5 s that way against 10 ms in the original
        // (docs/performance.md).
        let mut lines = Vec::new();
        let mut start = 0;
        while let Some(position) = self.fragments[start..].find("\r\n") {
            lines.push(self.fragments[start..start + position].to_string());
            start += position + 2;
        }
        self.fragments.drain(..start);
        lines
    }
}

/// The stateful UTF-8 `QTextDecoder` the original reads through, quirks
/// included, as measured against Qt 6.4:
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
pub struct QtUtf8Decoder {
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

impl QtUtf8Decoder {
    /// A decoder at the start of a stream.
    pub fn new() -> Self {
        Self::default()
    }

    /// Decodes what arrived, holding back an incomplete final sequence.
    pub fn decode(&mut self, bytes: &[u8]) -> String {
        let mut out = String::new();
        self.decode_into(bytes, &mut out);
        out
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

    /// [`QtUtf8Decoder::decode`], appending to `out`.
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

    fn feed(parser: &mut ReplyParser, lines: &[&str]) -> Vec<Reply> {
        lines.iter().filter_map(|l| parser.feed_line(l)).collect()
    }

    #[test]
    fn a_one_line_reply_is_complete_at_once() {
        let mut p = ReplyParser::new();
        let replies = feed(&mut p, &["202 PLAY OK"]);
        assert_eq!(
            replies,
            [Reply {
                code: 202,
                command: AmcpCommand::Play,
                lines: vec!["202 PLAY OK".into()]
            }]
        );
    }

    #[test]
    fn a_two_word_command_is_recognised() {
        let mut p = ReplyParser::new();
        let replies = feed(&mut p, &["201 INFO SYSTEM OK", "<xml/>"]);
        assert_eq!(replies[0].command, AmcpCommand::InfoSystem);
        assert_eq!(replies[0].lines.len(), 2);
    }

    #[test]
    fn a_listing_ends_at_the_empty_line() {
        let mut p = ReplyParser::new();
        assert!(feed(&mut p, &["200 CLS OK", "\"A\" MOVIE"]).is_empty());
        let replies = feed(&mut p, &[""]);
        assert_eq!(replies[0].lines, ["200 CLS OK", "\"A\" MOVIE"]);
    }

    #[test]
    fn a_400_does_not_swallow_every_later_reply() {
        // The original never recovered from this.
        let mut p = ReplyParser::new();
        let replies = feed(&mut p, &["400 ERROR", "PLAYY 1-10", "202 PLAY OK"]);
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0].code, 400);
        assert_eq!(replies[1].lines, ["202 PLAY OK"]);
    }

    #[test]
    fn a_bare_code_is_not_a_crash() {
        let mut p = ReplyParser::new();
        assert!(feed(&mut p, &["200"]).is_empty());
        assert_eq!(feed(&mut p, &[""])[0].command, AmcpCommand::None);
    }

    #[test]
    fn lines_are_split_on_crlf_only() {
        let mut d = LineDecoder::new();
        assert_eq!(d.push(b"202 PLAY OK\r\n201 INFO"), ["202 PLAY OK"]);
        assert_eq!(d.push(b" OK\r\na\nb\r\n"), ["201 INFO OK", "a\nb"]);
        assert_eq!(d.push(b"\r"), Vec::<String>::new());
        assert_eq!(d.push(b"\n"), [""]);
    }

    #[test]
    fn a_character_split_between_reads_arrives_whole() {
        let mut d = LineDecoder::new();
        let bytes = "\"ünï\"\r\n".as_bytes();
        assert!(d.push(&bytes[..2]).is_empty()); // splits the ü
        assert_eq!(d.push(&bytes[2..]), ["\"ünï\""]);
    }

    #[test]
    fn malformed_bytes_become_replacement_characters() {
        let mut d = LineDecoder::new();
        assert_eq!(d.push(b"a\xffb\r\n"), ["a\u{FFFD}b"]);
    }

    /// Every case measured against Qt 6.4's QTextDecoder; the oracle's
    /// decoder.golden covers the same ground through the line framing.
    #[test]
    fn decoding_matches_qt() {
        let cases: &[(&[&[u8]], &str)] = &[
            (&[b"\xE2\x82A"], "\u{FFFD}\u{FFFD}A"),
            (&[b"\xE2\x82", b"A"], "\u{FFFD}"),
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
            let mut d = QtUtf8Decoder::new();
            let got: String = chunks.iter().map(|c| d.decode(c)).collect();
            assert_eq!(&got, wanted, "{chunks:x?}");
        }
    }
}
