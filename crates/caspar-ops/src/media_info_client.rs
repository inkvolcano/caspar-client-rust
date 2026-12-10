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
//! to fetch; the caller runs the async [`fetch`] on its runtime (Qt's 3 s
//! transfer timeout, on [`MediaInfoClient::network`]) and hands the result
//! to [`MediaInfoClient::answered`].

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use crate::host::Devices;
use caspar_common::media_info_summary;
use caspar_web::http::Method;
use qtcompat::url::QUrl;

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
    /// The request URL (`QUrl::setHost` puts an IPv6 address in brackets,
    /// and writes a zone id's `%` as `%25`, RFC 6874: Windows names
    /// link-local addresses `fe80::1%12`).
    pub fn url(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            let host = self.host.replace('%', "%25");
            format!("http://[{host}]:{}{}", self.port, self.path)
        } else {
            format!("http://{}:{}{}", self.host, self.port, self.path)
        }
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

#[derive(Default)]
/// Asks the media scanner about clips and stills, and remembers the answers.
pub struct MediaInfoClient {
    cache: HashMap<String, Entry>,
    /// `this->network`: one `QNetworkAccessManager` for every scanner
    /// request, made on first use.
    network: OnceLock<Arc<caspar_web::Client>>,
    /// See [`MediaInfoClient::forgotten`].
    forgotten: u64,
}

impl std::fmt::Debug for MediaInfoClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaInfoClient")
            .field("cache", &self.cache)
            .finish_non_exhaustive()
    }
}

impl MediaInfoClient {
    /// The HTTP client every [`fetch`] goes through, so connections to a
    /// scanner are kept and reused as Qt's are.
    pub fn network(&self) -> Arc<caspar_web::Client> {
        self.network
            .get_or_init(|| Arc::new(caspar_web::Client::new()))
            .clone()
    }

    /// A client with nothing remembered.
    pub fn new() -> Self {
        Self::default()
    }

    /// A Library refresh: a clip replaced under the same name should not keep
    /// describing the old one.
    pub fn forget(&mut self) {
        self.cache.clear();
        self.forgotten += 1;
    }

    /// How many times [`MediaInfoClient::forget`] has run. A host that holds
    /// answers before handing them to [`MediaInfoClient::answered`] drops
    /// the ones that came in before a forget, as the C++ cache (written when
    /// the answer arrives) had them cleared.
    pub fn forgotten(&self) -> u64 {
        self.forgotten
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
        self.request_with(
            devices,
            || scanner_port,
            device_name,
            media_name,
            still,
            now_ms,
        )
    }

    /// [`request`](Self::request) with the scanner's port asked for only when
    /// there is something to fetch, as `ServerConfigFile::scannerPort` is
    /// called only then: it looks the server up again, and a server that is
    /// not there is logged once per lookup.
    pub fn request_with(
        &self,
        devices: &dyn Devices,
        scanner_port: impl FnOnce() -> u16,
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
            port: scanner_port(),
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

/// `network->get(request)` with `setTransferTimeout(TIMEOUT_MS)`, on the
/// client's shared HTTP client (`caspar_web::Client`, the port of the
/// original's `QNetworkAccessManager`: the same request headers, keep-alive
/// connections and redirect policy). `Err` when no HTTP status came back,
/// which `answered` shows as "did not answer"; any status is an answer.
///
/// Async: the caller runs it on the window's runtime, so a slow or silent
/// scanner never holds up a frame. A scanner that accepts and never answers
/// ends after [`TIMEOUT`] with nothing coming in.
// `Err(())` is the one failure there is ("did not answer"), the shape
// `MediaInfoClient::answered` takes.
#[allow(clippy::result_unit_err)]
pub async fn fetch(
    network: &caspar_web::Client,
    request: &FetchRequest,
) -> Result<(u16, Vec<u8>), ()> {
    let url = QUrl::parse(&request.url());
    let reply = network
        .execute_raw(Method::Get, url, None, Some(TIMEOUT))
        .await;
    match reply.status {
        // reply->error() != NoError && status == 0
        0 => Err(()),
        status => Ok((u16::try_from(status).unwrap_or(0), reply.body)),
    }
}

#[cfg(test)]
mod tests {

    /// `QUrl::setHost("fe80::1%12")`: the URL is valid and names the
    /// same host, zone id and all (deep review on #289).
    #[test]
    fn an_ipv6_zone_id_makes_a_valid_url() {
        let request = FetchRequest {
            key: String::new(),
            host: "fe80::1%12".into(),
            port: 8000,
            path: "/cinf/AMB".into(),
            still: false,
        };
        assert_eq!(request.url(), "http://[fe80::1%2512]:8000/cinf/AMB");
        let url = QUrl::parse(&request.url());
        assert!(url.is_valid());
        assert_eq!(url.host(), "fe80::1%12");
        assert_eq!(url.port_or(80), 8000);
    }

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
}
