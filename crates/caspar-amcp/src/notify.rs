//! `CasparDevice::sendNotification`: a complete reply as the events the rest
//! of the client listens to. Each variant is one of the original's signals.

use caspar_common::{media_listing, timecode};

use crate::models::{CasparData, CasparMedia, CasparTemplate, CasparThumbnail};
use crate::parser::{AmcpCommand, Reply};

/// What a reply means to the rest of the client.
#[derive(Debug, Clone, PartialEq)]
pub enum DeviceEvent {
    /// The connection came up or went down.
    ConnectionStateChanged {
        /// `true` when connected.
        connected: bool,
    },
    /// `INFO`: one line per channel.
    InfoChanged(Vec<String>),
    /// `INFO SYSTEM`: the server's XML.
    InfoSystemChanged(Vec<String>),
    /// `CLS`: the server's media.
    MediaChanged(Vec<CasparMedia>),
    /// `TLS`: the server's templates.
    TemplateChanged(Vec<CasparTemplate>),
    /// `DATA LIST`: the server's stored data.
    DataChanged(Vec<CasparData>),
    /// `VERSION`: the version line.
    VersionChanged(String),
    /// The first line of a reply, for anything watching the raw traffic.
    ResponseChanged(String),
    /// A reply the server refused: the code and the line as it was sent. 501
    /// is the one worth watching - the server is up but cannot scan its own
    /// media or template folder, so the Library looks empty.
    CommandFailed {
        /// The failure code, `400` and up.
        code: i32,
        /// The reply's header line.
        line: String,
    },
    /// `THUMBNAIL LIST`: the server's thumbnails.
    ThumbnailChanged(Vec<CasparThumbnail>),
    /// `THUMBNAIL RETRIEVE`: the thumbnail, base64-encoded PNG.
    ThumbnailRetrieveChanged(String),
    /// A reply arrived: its first line, trimmed. Sent by the connection
    /// before the reply's other events, never by [`interpret`]. The original
    /// writes `Received message from <address>:<port>: <line>\r\n` to the log
    /// at this point, on the GUI thread, and its Library slots run right
    /// after; the port writes the line where the replies are handled in that
    /// same order ([`log_received`]), so the log reads as the original's.
    Received(String),
}

/// `CasparDevice::readMessage`'s log line for a reply from `address:port`.
/// Called by whoever handles the server's [`DeviceEvent::Received`] in order
/// with the reply's other events (`caspar-core`'s `LibraryManager`).
pub fn log_received(address: &str, port: impl std::fmt::Display, first_line: &str) {
    tracing::debug!("Received message from {address}:{port}: {first_line}\\r\\n");
}

/// `QString::trimmed`.
fn trimmed(s: &str) -> String {
    s.trim_matches(char::is_whitespace).to_string()
}

/// The name in a `TLS`, `DATA LIST` or `THUMBNAIL LIST` row: everything before
/// the first `" `, separators made forward, one quote off each end.
fn quoted_name(line: &str) -> String {
    let first = line.split("\" ").next().unwrap_or("");
    let mut name = first.replace('\\', "/");
    if name.starts_with('"') {
        name.remove(0);
    }
    if name.ends_with('"') {
        name.pop();
    }
    name
}

/// The events one reply produces, in the order the original emits them.
pub fn interpret(reply: &Reply) -> Vec<DeviceEvent> {
    let lines = &reply.lines;
    let mut events = Vec::new();

    // A refusal is said before anything tries to read it as data, and still
    // passed on as a response for anything watching the raw traffic.
    if reply.code >= 400 && !lines.is_empty() {
        let line = trimmed(&lines[0]);
        events.push(DeviceEvent::CommandFailed {
            code: reply.code,
            line: line.clone(),
        });
        events.push(DeviceEvent::ResponseChanged(line));
        return events;
    }

    let body = lines.get(1..).unwrap_or(&[]);
    // `ReplyParser` always puts the header first; a reply made by hand may
    // have no lines at all.
    let header = lines.first().cloned().unwrap_or_default();

    match reply.command {
        AmcpCommand::Cls => {
            events.push(DeviceEvent::ResponseChanged(header.clone()));
            let items = body
                .iter()
                .map(|line| media_listing::parse_line(line))
                .filter(|entry| entry.is_valid())
                .map(|entry| {
                    // The timecode the Library shows: the length and the rate,
                    // both from the one parse.
                    let timecode = if entry.has_duration() && entry.fps > 0.0 {
                        timecode::from_seconds(entry.duration_ms as f64 / 1000.0, entry.fps, false)
                    } else {
                        String::new()
                    };
                    CasparMedia {
                        name: entry.name,
                        kind: entry.kind,
                        timecode,
                        size: entry.size_bytes,
                        timestamp: entry.timestamp,
                    }
                })
                .collect();
            events.push(DeviceEvent::MediaChanged(items));
        }
        AmcpCommand::Tls => {
            events.push(DeviceEvent::ResponseChanged(header.clone()));
            let items = body
                .iter()
                .map(|l| CasparTemplate {
                    name: quoted_name(l),
                })
                .collect();
            events.push(DeviceEvent::TemplateChanged(items));
        }
        AmcpCommand::Info => events.push(DeviceEvent::InfoChanged(body.to_vec())),
        AmcpCommand::InfoSystem => events.push(DeviceEvent::InfoSystemChanged(body.to_vec())),
        AmcpCommand::DataList => {
            events.push(DeviceEvent::ResponseChanged(header.clone()));
            let items = body
                .iter()
                .map(|l| CasparData {
                    name: quoted_name(l),
                })
                .collect();
            events.push(DeviceEvent::DataChanged(items));
        }
        AmcpCommand::ThumbnailList => {
            events.push(DeviceEvent::ResponseChanged(header.clone()));
            // A row without a timestamp and a size would crash the original;
            // here it is left out.
            let items = body
                .iter()
                .filter_map(|line| {
                    let rest = line.split("\" ").nth(1)?;
                    let rest = trimmed(rest);
                    let mut fields = rest.split(' ');
                    let timestamp = fields.next()?.to_string();
                    let size = fields.next()?.to_string();
                    Some(CasparThumbnail {
                        name: quoted_name(line),
                        timestamp,
                        size,
                    })
                })
                .collect();
            events.push(DeviceEvent::ThumbnailChanged(items));
        }
        AmcpCommand::ThumbnailRetrieve => {
            if let Some(data) = body.first() {
                events.push(DeviceEvent::ThumbnailRetrieveChanged(data.clone()));
            }
        }
        AmcpCommand::Version => {
            if let Some(version) = body.first() {
                events.push(DeviceEvent::VersionChanged(version.clone()));
            }
        }
        _ => {
            if let Some(first) = lines.first() {
                events.push(DeviceEvent::ResponseChanged(first.clone()));
            }
        }
    }

    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::ReplyParser;

    fn events(lines: &[&str]) -> Vec<DeviceEvent> {
        let mut parser = ReplyParser::new();
        lines
            .iter()
            .filter_map(|l| parser.feed_line(l))
            .flat_map(|r| interpret(&r))
            .collect()
    }

    #[test]
    fn a_clip_whose_length_is_unknown_has_no_timecode() {
        let got = events(&[
            "200 CLS OK",
            "\"KNOWN\" MOVIE 100 20170413141413 50 1/25",
            "\"NO FRAMES\" MOVIE 100 20170413141413 abc 1/25",
            "",
        ]);
        let DeviceEvent::MediaChanged(items) = &got[1] else {
            panic!("{got:?}");
        };
        assert_eq!(items[0].timecode, "00:00:02:00");
        assert_eq!(items[1].name, "NO FRAMES");
        assert_eq!(items[1].timecode, "");
    }

    #[test]
    fn a_reply_without_lines_reads_as_empty() {
        for command in [
            AmcpCommand::Cls,
            AmcpCommand::Tls,
            AmcpCommand::DataList,
            AmcpCommand::ThumbnailList,
            AmcpCommand::Info,
        ] {
            for code in [200, 404] {
                let reply = Reply {
                    code,
                    command,
                    lines: Vec::new(),
                };
                // Nothing to read, and nothing to panic on.
                let _ = interpret(&reply);
            }
        }
    }

    #[test]
    fn a_thumbnail_row_without_a_size_is_left_out() {
        // The original would read past the end of this row and crash.
        let got = events(&[
            "200 THUMBNAIL LIST OK",
            "\"AMB\" 20121101T160514 1149",
            "\"BROKEN\" 20121101T160514",
            "\"NOTHING\"",
            "",
        ]);
        assert_eq!(
            got,
            [
                DeviceEvent::ResponseChanged("200 THUMBNAIL LIST OK".into()),
                DeviceEvent::ThumbnailChanged(vec![CasparThumbnail {
                    name: "AMB".into(),
                    timestamp: "20121101T160514".into(),
                    size: "1149".into(),
                }]),
            ]
        );
    }

    #[test]
    fn a_version_or_thumbnail_with_no_body_says_nothing() {
        // A 200 with no lines before the blank one leaves no body to read.
        assert!(events(&["200 VERSION OK", ""]).is_empty());
        assert!(events(&["200 THUMBNAIL RETRIEVE OK", ""]).is_empty());
    }

    #[test]
    fn bare_headers_answer_no_command() {
        assert_eq!(
            events(&["201", "data"]),
            [DeviceEvent::ResponseChanged("201".into())]
        );
        assert_eq!(
            events(&["400", "what"]),
            [
                DeviceEvent::CommandFailed {
                    code: 400,
                    line: "400".into()
                },
                DeviceEvent::ResponseChanged("400".into()),
            ]
        );
    }

    #[test]
    fn a_failure_is_reported_trimmed_and_a_success_as_sent() {
        assert_eq!(
            events(&["501 CLS FAILED  "]),
            [
                DeviceEvent::CommandFailed {
                    code: 501,
                    line: "501 CLS FAILED".into()
                },
                DeviceEvent::ResponseChanged("501 CLS FAILED".into()),
            ]
        );
        assert_eq!(
            events(&["202 PLAY OK  "]),
            [DeviceEvent::ResponseChanged("202 PLAY OK  ".into())]
        );
    }

    #[test]
    fn info_lists_every_line_after_the_header() {
        assert_eq!(
            events(&["200 INFO OK", "1 1080i5000 PLAYING", ""]),
            [DeviceEvent::InfoChanged(vec!["1 1080i5000 PLAYING".into()])]
        );
        assert_eq!(
            events(&["200 INFO OK", ""]),
            [DeviceEvent::InfoChanged(vec![])]
        );
    }

    #[test]
    fn template_and_data_names_lose_their_quotes_and_backslashes() {
        assert_eq!(
            events(&["200 TLS OK", "\"A\\B C\" 1 2", "bare", ""])[1],
            DeviceEvent::TemplateChanged(vec![
                CasparTemplate {
                    name: "A/B C".into()
                },
                CasparTemplate {
                    name: "bare".into()
                },
            ])
        );
    }
}
