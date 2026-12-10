//! The RRUP wire protocol without I/O: framing (`RrupDevice::readMessage`),
//! command recognition (`translateCommand`), what each message means
//! (`RepositoryDevice::sendNotification`) and what the client sends
//! (`writeMessage`, `subscribe`).
//!
//! Server to client, each message ended by an empty line:
//!
//! ```text
//! ADD\r\n<StoryId>\r\n<xml>...</xml>\r\n\r\n
//! REMOVE\r\n<StoryId>\r\n\r\n
//! ```
//!
//! Client to server: `SUBSCRIBE <rundown> <profile>\r\n`.

use crate::model::RepositoryChange;

/// `RrupDevice::RrupDeviceCommand`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RrupCommand {
    None,
    Add,
    Remove,
}

/// `RrupDevice::translateCommand`: exact, case-sensitive.
pub fn translate_command(command: &str) -> RrupCommand {
    match command {
        "ADD" => RrupCommand::Add,
        "REMOVE" => RrupCommand::Remove,
        _ => RrupCommand::None,
    }
}

/// Splits the byte stream into messages at each "\r\n\r\n".
///
/// The original decodes with a streaming UTF-8 decoder and searches the
/// decoded text; searching the bytes is the same, because "\r\n\r\n" is ASCII
/// and UTF-8 never uses ASCII bytes inside a multi-byte character.
#[derive(Default, Debug)]
pub struct RrupParser {
    fragments: Vec<u8>,
}

impl RrupParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add received bytes; returns every message they complete, without its
    /// terminating empty line.
    pub fn feed(&mut self, data: &[u8]) -> Vec<String> {
        self.fragments.extend_from_slice(data);
        let mut responses = Vec::new();
        while let Some(pos) = self.fragments.windows(4).position(|w| w == b"\r\n\r\n") {
            let response: Vec<u8> = self.fragments.drain(..pos + 4).take(pos).collect();
            responses.push(String::from_utf8_lossy(&response).into_owned());
        }
        responses
    }

    /// Drop a partial message (used when a new connection starts).
    pub fn clear(&mut self) {
        self.fragments.clear();
    }
}

/// `QString::trimmed()`: Qt's whitespace set is Unicode White_Space, the
/// same as Rust's.
fn trimmed(s: &str) -> String {
    s.trim().to_string()
}

/// What `RepositoryDevice::sendNotification` makes of one message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notification {
    Changed(RepositoryChange),
    /// Not ADD or REMOVE: the original ignores it.
    Ignored,
    /// ADD or REMOVE without the lines it needs. The original indexes past
    /// the end of the line list here and crashes; the port drops the message
    /// (see DIFFERENCES.md).
    Malformed,
}

pub fn notification(response: &str) -> Notification {
    let lines: Vec<&str> = response.split("\r\n").collect();
    match translate_command(lines[0]) {
        RrupCommand::Add => match (lines.get(1), lines.get(2)) {
            (Some(story_id), Some(data)) => {
                Notification::Changed(RepositoryChange::add(trimmed(story_id), trimmed(data)))
            }
            _ => Notification::Malformed,
        },
        RrupCommand::Remove => match lines.get(1) {
            Some(story_id) => Notification::Changed(RepositoryChange::remove(trimmed(story_id))),
            None => Notification::Malformed,
        },
        RrupCommand::None => Notification::Ignored,
    }
}

/// `RrupDevice::writeMessage`: the bytes sent for `message`.
pub fn encode_message(message: &str) -> Vec<u8> {
    format!("{}\r\n", trimmed(message)).into_bytes()
}

/// `RepositoryDevice::subscribe`: "SUBSCRIBE rundown profile".
///
/// The original builds this with chained `QString::arg`, which would also
/// substitute a "%1" typed inside the rundown name with the profile. The
/// port inserts both as written (see DIFFERENCES.md).
pub fn subscribe_message(rundown: &str, profile: &str) -> String {
    format!("SUBSCRIBE {rundown} {profile}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_split_anywhere_including_inside_utf8() {
        let mut p = RrupParser::new();
        let msg = "ADD\r\n42\r\n<xml>ü</xml>\r\n\r\nREMOVE\r\n7\r\n\r\n".as_bytes();
        let mut out = Vec::new();
        for b in msg.chunks(1) {
            out.extend(p.feed(b));
        }
        assert_eq!(out, vec!["ADD\r\n42\r\n<xml>ü</xml>", "REMOVE\r\n7"]);
    }

    #[test]
    fn add_and_remove_become_changes() {
        assert_eq!(
            notification("ADD\r\n 42 \r\n <xml/> \r\nignored"),
            Notification::Changed(RepositoryChange::add("42", "<xml/>"))
        );
        assert_eq!(
            notification("REMOVE\r\n7"),
            Notification::Changed(RepositoryChange::remove("7"))
        );
        assert_eq!(notification("add\r\n7"), Notification::Ignored);
        assert_eq!(notification("ADD\r\n7"), Notification::Malformed);
        assert_eq!(notification("REMOVE"), Notification::Malformed);
    }

    #[test]
    fn writes_trimmed_lines() {
        assert_eq!(
            encode_message(&subscribe_message("news 18:00", "web ")),
            b"SUBSCRIBE news 18:00 web\r\n"
        );
        assert_eq!(subscribe_message("a%1b", "p"), "SUBSCRIBE a%1b p");
    }
}
