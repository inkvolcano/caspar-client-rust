//! `src/Widgets/MediaInfoClient`: asks a server's media scanner what a file
//! is, for the Inspector's Media line (`caspar_common::media_info_summary` writes the
//! line). The scanner runs beside every CasparCG server on port 8000 and keeps
//! ffprobe's findings for each file, so the client opens no file itself and a
//! server on another machine works the same as a local one.
//!
//! Answers are kept for ten minutes, a scanner that did not answer for thirty
//! seconds, and all of them are dropped when the Library is refreshed.
//!
//! Sans-IO: [`MediaInfoClient::request`] answers from the cache or says what
//! to fetch; the caller fetches (on a worker, [`fetch`] does it with a 3 s
//! timeout) and hands the result to [`MediaInfoClient::answered`].

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::host::Devices;
use caspar_common::media_info_summary;

/// The default; a server's own config, or Settings, can say otherwise.
pub const SCANNER_PORT: u16 = 8000;
const KEEP_KNOWN_MS: i64 = 10 * 60 * 1000;
const KEEP_UNANSWERED_MS: i64 = 30 * 1000;
/// A request gives up after this long.
pub const TIMEOUT: Duration = Duration::from_millis(3000);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    text: String,
    known: bool,
    at: i64,
}

/// What a request comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    /// Known now: the text, and whether it describes the file (false when it
    /// says why nothing is known).
    /// Known now.
    Done {
        /// What to show.
        text: String,
        /// Whether it describes the file.
        known: bool,
    },
    /// Fetch this and pass the result to `answered` with the same key.
    Fetch(FetchRequest),
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// A request to the media scanner.
pub struct FetchRequest {
    /// The cache key.
    pub key: String,
    /// The scanner's host.
    pub host: String,
    /// The scanner's port.
    pub port: u16,
    /// Path and query as sent, already percent-encoded.
    pub path: String,
    /// Whether it is a still image.
    pub still: bool,
}

impl FetchRequest {
    /// The request URL.
    pub fn url(&self) -> String {
        format!("http://{}:{}{}", self.host, self.port, self.path)
    }
}

/// `QUrl::setPath` then the encoded form: what may not stand in a path is
/// percent-encoded, non-ASCII as UTF-8.
pub fn encode_path(path: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        let keep = b.is_ascii_graphic() && !b"\"#%<>?[\\]^`{|}".contains(&b);
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[derive(Debug, Default)]
/// Asks the media scanner about clips and stills, and remembers the answers.
pub struct MediaInfoClient {
    cache: HashMap<String, Entry>,
}

impl MediaInfoClient {
    /// A client with nothing remembered.
    pub fn new() -> Self {
        Self::default()
    }

    /// A Library refresh: a clip replaced under the same name should not keep
    /// describing the old one.
    pub fn forget(&mut self) {
        self.cache.clear();
    }

    /// What is known about `name` on `device`, or what to fetch.
    pub fn request(
        &self,
        devices: &dyn Devices,
        scanner_port: u16,
        device_name: &str,
        media_name: &str,
        still: bool,
        now_ms: i64,
    ) -> Lookup {
        let Some(device) = devices.model(device_name) else {
            return Lookup::Done {
                text: String::new(),
                known: false,
            };
        };
        if media_name.trim().is_empty() {
            return Lookup::Done {
                text: String::new(),
                known: false,
            };
        }
        let host = device.address;
        let upper = media_name.to_uppercase();
        let key = format!("{host}|{upper}|{}", if still { 1 } else { 0 });
        if let Some(entry) = self.cache.get(&key) {
            if now_ms - entry.at
                < if entry.known {
                    KEEP_KNOWN_MS
                } else {
                    KEEP_UNANSWERED_MS
                }
            {
                return Lookup::Done {
                    text: entry.text.clone(),
                    known: entry.known,
                };
            }
        }
        // The scanner's ids are the names the server lists, in capitals, with folders.
        Lookup::Fetch(FetchRequest {
            key,
            host,
            port: scanner_port,
            path: encode_path(&format!("/media/info/{upper}")),
            still,
        })
    }

    /// The fetch finished: `Ok((status, body))`, or `Err` when nothing answered
    /// (a network error with no HTTP status). Gives what to show.
    pub fn answered(
        &mut self,
        request: &FetchRequest,
        result: Result<(u16, Vec<u8>), ()>,
        now_ms: i64,
    ) -> (String, bool) {
        let mut entry = Entry {
            text: String::new(),
            known: false,
            at: now_ms,
        };
        match result {
            Err(()) => {
                entry.text = format!(
                    "The scanner on {}:{} did not answer",
                    request.host, request.port
                )
            }
            Ok((_, body)) => {
                entry.text = media_info_summary::summarize(&body, request.still);
                entry.known = !entry.text.is_empty();
                if !entry.known {
                    entry.text = "The scanner has no details for this file".into();
                }
            }
        }
        let shown = (entry.text.clone(), entry.known);
        self.cache.insert(request.key.clone(), entry);
        shown
    }
}

/// A plain HTTP/1.1 GET with the scanner's 3 s timeout. `None` when nothing
/// answered; any HTTP status is an answer.
///
/// Through the system's HTTP proxy when it names one for the scanner's URL
/// (the original's `QNetworkAccessManager` asked; `qtcompat::proxy`), with
/// the whole URL as the request target.
pub fn fetch(request: &FetchRequest) -> Option<(u16, Vec<u8>)> {
    use qtcompat::proxy::{system_proxy, ProxyKind, Query};
    let proxy = system_proxy(Query::Url {
        scheme: "http",
        host: &request.host.to_lowercase(),
        port: Some(request.port),
    })
    .filter(|p| p.kind == ProxyKind::Http);
    let (host, port, target) = match &proxy {
        Some(p) => (
            p.host.as_str(),
            p.port,
            format!("http://{}:{}{}", request.host, request.port, request.path),
        ),
        None => (request.host.as_str(), request.port, request.path.clone()),
    };
    let addr = (host, port).to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&addr, TIMEOUT).ok()?;
    stream.set_read_timeout(Some(TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(TIMEOUT)).ok()?;
    let proxy_authorization = proxy
        .as_ref()
        .and_then(|p| p.basic_authorization())
        .map(|auth| format!("Proxy-Authorization: {auth}\r\n"))
        .unwrap_or_default();
    let head = format!(
        "GET {} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\nAccept-Encoding: identity\r\n{proxy_authorization}\r\n",
        target, request.host, request.port
    );
    stream.write_all(head.as_bytes()).ok()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).ok()?;
    parse_response(&raw)
}

fn parse_response(raw: &[u8]) -> Option<(u16, Vec<u8>)> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let status: u16 = head.split_whitespace().nth(1)?.parse().ok()?;
    let mut body = raw[split + 4..].to_vec();
    let chunked = head.lines().any(|l| {
        l.to_ascii_lowercase().starts_with("transfer-encoding:")
            && l.to_ascii_lowercase().contains("chunked")
    });
    if chunked {
        let mut out = Vec::new();
        let mut rest = &body[..];
        while let Some(eol) = rest.windows(2).position(|w| w == b"\r\n") {
            let size = usize::from_str_radix(
                String::from_utf8_lossy(&rest[..eol])
                    .split(';')
                    .next()?
                    .trim(),
                16,
            )
            .ok()?;
            rest = &rest[eol + 2..];
            if size == 0 || rest.len() < size {
                break;
            }
            out.extend_from_slice(&rest[..size]);
            rest = rest.get(size + 2..).unwrap_or(&[]);
        }
        body = out;
    }
    Some((status, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::DeviceInfo;
    use crate::mock::MockDevices;

    fn devices() -> MockDevices {
        let mut d = MockDevices::default();
        d.devices.push(DeviceInfo {
            name: "Main".into(),
            address: "10.0.0.5".into(),
            ..Default::default()
        });
        d
    }

    #[test]
    fn asks_once_and_keeps_answers_for_their_time() {
        let d = devices();
        let mut c = MediaInfoClient::new();
        assert_eq!(
            c.request(&d, 8000, "Nope", "a", false, 0),
            Lookup::Done {
                text: String::new(),
                known: false
            }
        );
        assert_eq!(
            c.request(&d, 8000, "Main", "  ", false, 0),
            Lookup::Done {
                text: String::new(),
                known: false
            }
        );
        let Lookup::Fetch(req) = c.request(&d, 8000, "Main", "news/Open 1#", false, 0) else {
            panic!()
        };
        assert_eq!(
            req.url(),
            "http://10.0.0.5:8000/media/info/NEWS/OPEN%201%23"
        );
        assert_eq!(req.key, "10.0.0.5|NEWS/OPEN 1#|0");

        let body = br#"{"streams":[{"codec":{"type":"video","long_name":"H.264 / AVC"},"width":1920,"height":1080,"nb_frames":"250","duration":"10"}],"field_order":"progressive","format":{"duration":"10.2"}}"#;
        assert_eq!(
            c.answered(&req, Ok((200, body.to_vec())), 1000),
            ("H.264 1920x1080 25p \u{b7} 0:10".into(), true)
        );
        assert!(matches!(
            c.request(
                &d,
                8000,
                "Main",
                "NEWS/OPEN 1#",
                false,
                1000 + KEEP_KNOWN_MS - 1
            ),
            Lookup::Done { known: true, .. }
        ));
        assert!(matches!(
            c.request(
                &d,
                8000,
                "Main",
                "NEWS/OPEN 1#",
                false,
                1000 + KEEP_KNOWN_MS
            ),
            Lookup::Fetch(_)
        ));

        assert_eq!(
            c.answered(&req, Err(()), 0),
            ("The scanner on 10.0.0.5:8000 did not answer".into(), false)
        );
        assert!(matches!(
            c.request(
                &d,
                8000,
                "Main",
                "NEWS/OPEN 1#",
                false,
                KEEP_UNANSWERED_MS - 1
            ),
            Lookup::Done { known: false, .. }
        ));
        assert_eq!(
            c.answered(&req, Ok((404, b"nope".to_vec())), 0),
            ("The scanner has no details for this file".into(), false)
        );
        c.forget();
        assert!(matches!(
            c.request(&d, 8000, "Main", "NEWS/OPEN 1#", false, 1),
            Lookup::Fetch(_)
        ));
    }

    #[test]
    fn reads_plain_and_chunked_replies() {
        assert_eq!(
            parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}"),
            Some((200, b"{}".to_vec()))
        );
        assert_eq!(
            parse_response(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{\"\r\n1\r\n}\r\n0\r\n\r\n"),
            Some((200, b"{\"}".to_vec()))
        );
    }
}
