//! `CasparDevice::sendNotification`: a complete reply as the events the rest
//! of the client listens to. Each variant is one of the original's signals.

use caspar_common::{media_listing, timecode};

use crate::models::{CasparData, CasparMedia, CasparTemplate, CasparThumbnail};
use crate::parser::{AmcpCommand, Reply};

#[derive(Debug, Clone, PartialEq)]
pub enum DeviceEvent {
    /// The connection came up or went down.
    ConnectionStateChanged {
        connected: bool,
    },
    /// `INFO`: one line per channel.
    InfoChanged(Vec<String>),
    /// `INFO SYSTEM`: the server's XML.
    InfoSystemChanged(Vec<String>),
    MediaChanged(Vec<CasparMedia>),
    TemplateChanged(Vec<CasparTemplate>),
    DataChanged(Vec<CasparData>),
    VersionChanged(String),
    /// The first line of a reply, for anything watching the raw traffic.
    ResponseChanged(String),
    /// A reply the server refused: the code and the line as it was sent. 501
    /// is the one worth watching - the server is up but cannot scan its own
    /// media or template folder, so the Library looks empty.
    CommandFailed {
        code: i32,
        line: String,
    },
    ThumbnailChanged(Vec<CasparThumbnail>),
    ThumbnailRetrieveChanged(String),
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

    match reply.command {
        AmcpCommand::Cls => {
            events.push(DeviceEvent::ResponseChanged(lines[0].clone()));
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
            events.push(DeviceEvent::ResponseChanged(lines[0].clone()));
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
            events.push(DeviceEvent::ResponseChanged(lines[0].clone()));
            let items = body
                .iter()
                .map(|l| CasparData {
                    name: quoted_name(l),
                })
                .collect();
            events.push(DeviceEvent::DataChanged(items));
        }
        AmcpCommand::ThumbnailList => {
            events.push(DeviceEvent::ResponseChanged(lines[0].clone()));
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
