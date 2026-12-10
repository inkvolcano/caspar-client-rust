//! `Widgets/SheetCacheServer.{h,cpp}`: the sheet cache, hosted by the client.
//!
//! The templates already know how to talk to a cache: they ask for a spreadsheet
//! and a sheet number and get rows back or a 404 that sends them to Google. This
//! answers exactly that, so a template pointed at this port needs no change.
//!
//! ```text
//! GET  <anything>?spreadsheetId=X&sheetNumber=N   cached rows, or 404
//! POST <anything>?spreadsheetId=X&sheetNumber=N   store rows
//! GET  /strain                                    reads in the last minute
//! GET  /strain?tick=1&spreadsheetId=X             a template reporting one read
//! POST /strain                                    another application's report
//! GET  /bypass  |  /bypass?on=1  |  /bypass?on=0  read or flip bypass
//! GET  /runsheet, /runsheet.json                  the live run sheet
//! *    /templates/...                             template push (TemplateInstaller)
//! ```
//!
//! The HTTP is a deliberately small slice, as in the original: read until the
//! headers are complete, take the body if one was announced, answer once and
//! close. [`parse_request`], [`handle`] and [`Response::to_bytes`] are pure, so
//! the bytes are compared against the original (`server.golden`).

use crate::project::file_path;
use crate::resolver::SheetDataResolver;
use crate::settings::Settings;
use crate::template_packs::TemplatePacks;
use caspar_common::qt_json::{self, Json};
use chrono::{DateTime, Utc};
use regex::Regex;
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::Instant;

/// The live run sheet as the server needs it (`LiveRunSheet`).
pub trait RunSheetPages: Send + Sync {
    /// Whether the live run sheet is on.
    fn is_enabled(&self) -> bool;
    /// The run sheet page (`/runsheet`).
    fn page(&self) -> Vec<u8>;
    /// The run sheet data (`/runsheet.json`).
    fn snapshot(&self) -> Vec<u8>;
}

/// What the server answers from.
#[derive(Clone)]
pub struct CacheContext {
    /// The settings.
    pub settings: Arc<dyn Settings>,
    /// Where sheet rows are read.
    pub resolver: SheetDataResolver,
    /// Template packs, for `/templates`.
    pub packs: Arc<dyn TemplatePacks>,
    /// The live run sheet, when there is one.
    pub run_sheet: Option<Arc<dyn RunSheetPages>>,
}

impl CacheContext {
    fn run_sheet_enabled(&self) -> bool {
        self.run_sheet.as_ref().is_some_and(|r| r.is_enabled())
    }
}

// ---- settings ----

/// Whether this client hosts the sheet cache (`SheetsHostCache`).
pub fn is_enabled(settings: &dyn Settings) -> bool {
    settings.get("SheetsHostCache") == "true"
}

/// The cache's port (`SheetsHostCachePort`), or the default when unset or invalid.
pub fn configured_port(settings: &dyn Settings) -> u16 {
    match qtcompat::to_int(&settings.get("SheetsHostCachePort")) {
        Some(p) if p > 0 && p <= 65535 => p as u16,
        _ => 3000,
    }
}

/// SheetsCacheDirectory, or `sheets_data` beside the executable.
pub fn cache_directory(settings: &dyn Settings) -> String {
    let configured = settings.get("SheetsCacheDirectory");
    if !configured.trim().is_empty() {
        return configured.trim().to_string();
    }
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned()))
        .unwrap_or_else(|| ".".into());
    format!("{dir}/sheets_data")
}

/// Whether reads go to Google directly instead of the cache (`SheetsCacheBypass`).
pub fn is_bypassing(settings: &dyn Settings) -> bool {
    settings.get("SheetsCacheBypass") == "true"
}

/// Turns the cache bypass on or off.
pub fn set_bypassing(settings: &dyn Settings, bypass: bool) {
    settings.set("SheetsCacheBypass", if bypass { "true" } else { "false" });
}

/// Whether a request may flip bypass: from this machine, or carrying the template
/// push token. An unset token never matches.
pub fn may_change_bypass(peer: IpAddr, push_token: &str, expected_token: &str) -> bool {
    if peer.is_loopback() {
        return true;
    }
    // A dual-stack listener sees localhost as ::ffff:127.0.0.1.
    if let IpAddr::V6(v6) = peer {
        if let Some(v4) = v6.to_ipv4_mapped() {
            if v4.is_loopback() {
                return true;
            }
        }
    }
    !expected_token.is_empty() && push_token == expected_token
}

/// `"<spreadsheetId>_<sheet>.json"`, every unsafe character an underscore: the
/// names the PHP service uses, so the two can share a folder.
pub fn cache_file_path(
    settings: &dyn Settings,
    spreadsheet_id: &str,
    sheet_number: &str,
) -> String {
    static UNSAFE: OnceLock<Regex> = OnceLock::new();
    let unsafe_chars = UNSAFE.get_or_init(|| Regex::new(r"[^A-Za-z0-9._-]").unwrap());
    // Qt replaces per UTF-16 unit; a character outside the BMP is two of them.
    let replace = |text: &str| -> String {
        text.chars()
            .map(|c| {
                if unsafe_chars.is_match(c.encode_utf8(&mut [0; 4])) {
                    "_".repeat(c.len_utf16())
                } else {
                    c.to_string()
                }
            })
            .collect()
    };
    format!(
        "{}/{}_{}.json",
        cache_directory(settings),
        replace(spreadsheet_id),
        replace(sheet_number)
    )
}

/// Cache files are "*_*.json" and nothing else in the folder is ours. Hidden files
/// are not listed, as `QDir::entryList` does not list them.
fn cached_sheet_files(settings: &dyn Settings) -> Vec<std::path::PathBuf> {
    let dir = cache_directory(settings);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .filter(|n| {
            let lower = n.to_lowercase();
            lower.ends_with(".json") && lower[..lower.len() - 5].contains('_')
        })
        .collect();
    names.sort_by(|a, b| qtcompat::compare_case_insensitive(a, b));
    names.into_iter().map(|n| Path::new(&dir).join(n)).collect()
}

/// How many sheets the cache holds, and their total size.
pub fn cached_sheet_count(settings: &dyn Settings) -> (usize, u64) {
    let files = cached_sheet_files(settings);
    let bytes = files
        .iter()
        .map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .sum();
    (files.len(), bytes)
}

/// Remove every cache file. How many went, or why some would not.
pub fn clear_cache(settings: &dyn Settings) -> Result<usize, String> {
    let mut removed = 0;
    let mut stubborn = Vec::new();
    for path in cached_sheet_files(settings) {
        if std::fs::remove_file(&path).is_ok() {
            removed += 1;
        } else {
            stubborn.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    if !stubborn.is_empty() {
        return Err(format!(
            "Could not remove {} of {} file(s): {}",
            stubborn.len(),
            removed + stubborn.len(),
            stubborn
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok(removed)
}

// ---- HTTP ----

/// One parsed request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    /// The HTTP method.
    pub method: String,
    /// The request target (path and query).
    pub target: String,
    /// The body.
    pub body: Vec<u8>,
    /// The `X-Push-Token` header.
    pub push_token: String,
    /// The `X-Content-SHA1` header.
    pub content_sha1: String,
    /// The `Origin` header, which browsers add to script requests. Empty
    /// when the request came from anything else (a typed URL, curl, a tool).
    pub origin: String,
    /// The `Sec-Fetch-Site` header, which current browsers add to every
    /// request (`none` for a typed URL or a bookmark). Empty from tools.
    pub sec_fetch_site: String,
}

/// What a buffer holds so far.
#[derive(Clone, Debug, PartialEq)]
pub enum Parsed {
    /// Wait for more bytes.
    Incomplete,
    /// Over 64 KB without the end of the headers: not a request we will understand.
    Abort,
    /// Answer 400.
    Malformed,
    /// A whole request.
    Complete(Request),
}

fn trimmed(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |e| e + 1);
    &bytes[start..end.max(start)]
}

fn after_colon(line: &[u8]) -> &[u8] {
    let colon = line.iter().position(|b| *b == b':').unwrap_or(line.len());
    trimmed(&line[(colon + 1).min(line.len())..])
}

/// The largest body a request may announce (the original had no limit; see
/// DIFFERENCES.md). Larger requests are dropped without an answer, as an
/// oversized header block is.
pub const MAX_BODY: i64 = 256 * 1024 * 1024;
/// How long a connection may send nothing before it is dropped.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// `readFromSocket`: headers to the blank line, then the body the length announced.
///
/// This reads `buffer` as one piece. The server reads a connection with
/// [`RequestReader`], which answers what this answers on the first prefix
/// that is not [`Parsed::Incomplete`] (the original ran `readFromSocket` on
/// every `readyRead`, so that is what it did too).
pub fn parse_request(buffer: &[u8]) -> Parsed {
    let Some(header_end) = find_header_end(buffer, 0) else {
        return if buffer.len() > MAX_HEADER {
            Parsed::Abort
        } else {
            Parsed::Incomplete
        };
    };
    match parse_head(&buffer[..header_end]) {
        Head::Malformed => Parsed::Malformed,
        Head::TooLarge => Parsed::Abort,
        Head::Ready(request, content_length) => {
            take_body(request, &buffer[header_end + 4..], content_length)
        }
    }
}

/// The largest header block, without its blank line, that is waited for.
pub const MAX_HEADER: usize = 64 * 1024;

fn find_header_end(buffer: &[u8], from: usize) -> Option<usize> {
    buffer[from..]
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|at| at + from)
}

enum Head {
    Malformed,
    TooLarge,
    Ready(Request, usize),
}

/// The request line and headers (the bytes before the blank line).
fn parse_head(head: &[u8]) -> Head {
    let lines: Vec<&[u8]> = head.split(|b| *b == b'\n').collect();
    let request_line: Vec<&[u8]> = trimmed(lines[0]).split(|b| *b == b' ').collect();
    if request_line.len() < 2 {
        return Head::Malformed;
    }

    let latin1 = |b: &[u8]| -> String { b.iter().map(|c| *c as char).collect() };
    let mut request = Request {
        method: latin1(request_line[0]).to_uppercase(),
        target: latin1(request_line[1]),
        ..Default::default()
    };

    let mut content_length: i64 = 0;
    for line in &lines[1..] {
        let line = trimmed(line);
        let lower = line.to_ascii_lowercase();
        if lower.starts_with(b"content-length:") {
            content_length = qtcompat::to_long_long(&latin1(after_colon(line))).unwrap_or(0);
        } else if lower.starts_with(b"x-template-token:") {
            request.push_token = String::from_utf8_lossy(after_colon(line)).into_owned();
        } else if lower.starts_with(b"x-content-sha1:") {
            request.content_sha1 = String::from_utf8_lossy(after_colon(line)).into_owned();
        } else if lower.starts_with(b"origin:") {
            request.origin = String::from_utf8_lossy(after_colon(line)).into_owned();
        } else if lower.starts_with(b"sec-fetch-site:") {
            request.sec_fetch_site = String::from_utf8_lossy(after_colon(line))
                .trim()
                .to_ascii_lowercase();
        }
    }

    if content_length > MAX_BODY {
        return Head::TooLarge;
    }
    Head::Ready(request, content_length.max(0) as usize)
}

fn take_body(mut request: Request, body: &[u8], content_length: usize) -> Parsed {
    if body.len() < content_length {
        return Parsed::Incomplete;
    }
    request.body = body[..content_length].to_vec();
    Parsed::Complete(request)
}

/// One connection's request, read as it arrives.
///
/// [`parse_request`] on the whole buffer after every read looks for the end
/// of the headers from the start each time, and a large body sent in small
/// pieces then costs time in the square of its size. This looks only at the
/// new bytes, and once the headers are read only counts the body.
#[derive(Debug, Default)]
pub struct RequestReader {
    buffer: Vec<u8>,
    /// Where the next search for the blank line starts.
    scanned: usize,
    /// The request and the whole length it needs, once the headers are read.
    head: Option<(Request, usize, usize)>,
}

impl RequestReader {
    /// A reader that has seen nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many bytes it holds.
    pub fn buffered(&self) -> usize {
        self.buffer.len()
    }

    /// How much memory its buffer takes, which can be up to twice what it
    /// holds while it grows.
    pub fn allocated(&self) -> usize {
        self.buffer.capacity()
    }

    /// Whether the header block has been read.
    pub fn has_head(&self) -> bool {
        self.head.is_some()
    }

    /// The bytes the request still needs, once the headers are read.
    pub fn body_remaining(&self) -> Option<usize> {
        self.head
            .as_ref()
            .map(|(_, _, total)| total.saturating_sub(self.buffer.len()))
    }

    /// Takes in what one read returned. The answer is final once it is not
    /// [`Parsed::Incomplete`].
    pub fn push(&mut self, bytes: &[u8]) -> Parsed {
        self.buffer.extend_from_slice(bytes);
        if self.head.is_none() {
            let from = self.scanned.saturating_sub(3);
            let Some(header_end) = find_header_end(&self.buffer, from) else {
                self.scanned = self.buffer.len();
                return if self.buffer.len() > MAX_HEADER {
                    Parsed::Abort
                } else {
                    Parsed::Incomplete
                };
            };
            match parse_head(&self.buffer[..header_end]) {
                Head::Malformed => return Parsed::Malformed,
                Head::TooLarge => return Parsed::Abort,
                Head::Ready(request, content_length) => {
                    self.head = Some((request, header_end + 4, header_end + 4 + content_length));
                }
            }
        }
        match self.head.take() {
            Some((mut request, body_start, total)) if self.buffer.len() >= total => {
                // The body takes the buffer over rather than being copied out
                // of it, so a large upload is never held twice.
                let mut body = std::mem::take(&mut self.buffer);
                body.truncate(total);
                body.drain(..body_start);
                request.body = body;
                Parsed::Complete(request)
            }
            head => {
                self.head = head;
                Parsed::Incomplete
            }
        }
    }
}

/// An answer, written the way the original writes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    /// The HTTP status.
    pub status: u16,
    /// The body.
    pub body: Vec<u8>,
    /// When the data was cached, for the `X-Cached-At` header.
    pub cached_at: Option<DateTime<Utc>>,
    /// The `Content-Type`.
    pub content_type: String,
}

impl Response {
    /// A JSON response with `status`.
    pub fn json(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            body: body.into(),
            cached_at: None,
            content_type: "application/json".into(),
        }
    }

    fn html(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            body: body.into(),
            cached_at: None,
            content_type: "text/html; charset=utf-8".into(),
        }
    }

    /// `respond`. An unlisted status says "OK", as the original's does (422 OK).
    pub fn to_bytes(&self) -> Vec<u8> {
        let reason = match self.status {
            204 => "No Content",
            400 => "Bad Request",
            404 => "Not Found",
            401 => "Unauthorized",
            403 => "Forbidden",
            405 => "Method Not Allowed",
            409 => "Conflict",
            429 => "Too Many Requests",
            500 => "Internal Server Error",
            _ => "OK",
        };
        let mut out = format!("HTTP/1.1 {} {reason}\r\n", self.status).into_bytes();
        out.extend_from_slice(format!("Content-Type: {}\r\n", self.content_type).as_bytes());
        out.extend_from_slice(b"Access-Control-Allow-Origin: *\r\n");
        out.extend_from_slice(b"Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n");
        out.extend_from_slice(
            // X-Template-Token added: a page that pushes templates must be
            // allowed to send it after the preflight (DIFFERENCES.md).
            b"Access-Control-Allow-Headers: X-Requested-With, Content-Type, Accept, Origin, X-Template-Token\r\n",
        );
        out.extend_from_slice(b"Cache-Control: no-store\r\n");
        if let Some(at) = self.cached_at {
            out.extend_from_slice(
                format!(
                    "Last-Modified: {}\r\n",
                    at.format("%a, %d %b %Y %H:%M:%S GMT")
                )
                .as_bytes(),
            );
            out.extend_from_slice(
                format!("X-Sheet-Cached-At: {}\r\n", at.format("%Y-%m-%dT%H:%M:%SZ")).as_bytes(),
            );
        }
        out.extend_from_slice(format!("Content-Length: {}\r\n", self.body.len()).as_bytes());
        out.extend_from_slice(b"Connection: close\r\n\r\n");
        out.extend_from_slice(&self.body);
        out
    }
}

/// `QUrl(target)` split into a decoded path and decoded query items, in order.
fn split_target(target: &str) -> (String, Vec<(String, String)>) {
    let without_fragment = target.split('#').next().unwrap_or("");
    let (path, query) = match without_fragment.split_once('?') {
        Some((p, q)) => (p, q),
        None => (without_fragment, ""),
    };
    let decode = |s: &str| {
        percent_encoding::percent_decode_str(s)
            .decode_utf8_lossy()
            .into_owned()
    };
    let items = query
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|item| match item.split_once('=') {
            Some((k, v)) => (decode(k), decode(v)),
            None => (decode(item), String::new()),
        })
        .collect();
    (decode(path), items)
}

struct Query(Vec<(String, String)>);

impl Query {
    fn has(&self, key: &str) -> bool {
        self.0.iter().any(|(k, _)| k == key)
    }
    fn value(&self, key: &str) -> String {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    }
}

/// Whether a web page started the request (script, `<img>`, prefetch, link):
/// an `Origin` header, or `Sec-Fetch-Site` other than absent (a tool) or
/// `none` (a typed URL or a bookmark).
fn started_by_a_page(request: &Request) -> bool {
    !request.origin.is_empty() || !matches!(request.sec_fetch_site.as_str(), "" | "none")
}

/// Who wrong tokens are counted against. A page in this machine's browser
/// arrives from the same address as the operator's Push tool, so pages are
/// counted apart: a page's guesses lock out pages, never the tool
/// (DIFFERENCES.md).
fn lockout_key(peer: IpAddr, request: &Request) -> String {
    if started_by_a_page(request) {
        format!("{peer} (web page)")
    } else {
        peer.to_string()
    }
}

/// Answer one request. `peer` is who sent it.
pub fn handle(ctx: &CacheContext, request: &Request, peer: IpAddr) -> Response {
    let settings = &*ctx.settings;
    let (path, items) = split_target(&request.target);
    let query = Query(items);
    let method = request.method.as_str();

    if method == "OPTIONS" {
        return Response::json(204, Vec::new());
    }

    // ---- live run sheet: read-only, open to the network ----
    if path == "/runsheet" || path == "/runsheet/" || path == "/runsheet.json" {
        if !ctx.run_sheet_enabled() {
            return Response::json(
                404,
                r#"{"error":"The live run sheet is off (Settings > General)"}"#,
            );
        }
        if method != "GET" {
            return Response::json(405, r#"{"error":"Read-only"}"#);
        }
        let token = settings.get("LiveRunSheetToken").trim().to_string();
        if !token.is_empty() && query.value("token") != token {
            if path == "/runsheet.json" {
                return Response::json(
                    403,
                    r#"{"error":"This run sheet needs its link with the token"}"#,
                );
            }
            return Response::html(
                403,
                "<!doctype html><meta name=viewport content=\"width=device-width\"><body style=\"font:16px sans-serif;\
                 background:#101214;color:#e8eaed;padding:24px\">This run sheet needs its link with the token. \
                 Ask the operator for it.</body>",
            );
        }
        let pages = ctx.run_sheet.as_ref().unwrap();
        if path == "/runsheet.json" {
            return Response::json(200, pages.snapshot());
        }
        return Response::html(200, pages.page());
    }

    // ---- strain ----
    if path.ends_with("/strain") || path == "/strain" {
        if method == "POST" {
            let document = match qt_json::document(&request.body) {
                Some(Json::Object(o)) => o,
                _ => return Response::json(400, r#"{"error":"Expected a JSON object"}"#),
            };
            return match ctx.resolver.accept_external_report(&document) {
                Ok(()) => Response::json(200, r#"{"ok":true}"#),
                Err(reason) => Response::json(
                    400,
                    qt_json::to_compact(&Json::from(
                        caspar_common::json_object! { "error" => reason },
                    )),
                ),
            };
        }
        if query.has("tick") {
            let spreadsheet_id = query.value("spreadsheetId");
            if spreadsheet_id.is_empty() {
                return Response::json(400, r#"{"error":"Missing spreadsheetId"}"#);
            }
            let count = if query.has("count") {
                qtcompat::to_int(&query.value("count")).unwrap_or(0)
            } else {
                1
            };
            for _ in 0..count.clamp(1, 1000) {
                ctx.resolver.note_template_read(&spreadsheet_id);
            }
            return Response::json(200, r#"{"ok":true}"#);
        }
        return Response::json(200, qt_json::to_indented(&ctx.resolver.strain_report()));
    }

    // ---- bypass ----
    if path.ends_with("/bypass") || path == "/bypass" {
        if query.has("on") {
            // A web page open in this machine's browser also reaches us from
            // loopback, by script, <img>, prefetch or navigation. Only a
            // request no page started counts as this machine: no Origin, and
            // Sec-Fetch-Site absent (a tool) or "none" (a typed URL or a
            // bookmark). Anything else needs the token (DIFFERENCES.md).
            let from = lockout_key(peer, request);
            let peer = if started_by_a_page(request) {
                IpAddr::from([0, 0, 0, 0])
            } else {
                peer
            };
            // This machine itself needs no token, so neither the lockout nor
            // a token it happens to send applies: a page that guessed wrong
            // five times from loopback must not lock the operator out.
            let this_machine = may_change_bypass(peer, "", "");
            if !this_machine && ctx.packs.is_throttled(&from) {
                return Response::json(
                    429,
                    r#"{"error":"Too many wrong tokens from this address; try later"}"#,
                );
            }
            let expected = ctx.packs.token();
            if !this_machine && !may_change_bypass(peer, &request.push_token, &expected) {
                // Guesses count towards the template push lockout, so this
                // route is no quicker way to try tokens than /templates.
                if !request.push_token.is_empty() {
                    ctx.packs.note_bad_token(&from);
                }
                return Response::json(
                    403,
                    "{\"error\":\"Bypass can only be changed from this machine, or with the template push token\"}",
                );
            }
            if !this_machine {
                // The right token clears the count, as on /templates.
                ctx.packs.note_good_token(&from);
            }
            let value = query.value("on").to_lowercase();
            set_bypassing(settings, value == "1" || value == "true" || value == "yes");
        }
        let state = Json::from(
            caspar_common::json_object! { "bypass" => is_bypassing(settings), "cacheDirectory" => cache_directory(settings) },
        );
        return Response::json(200, qt_json::to_compact(&state));
    }

    // ---- template push ----
    if path == "/templates" || path.starts_with("/templates/") {
        return templates(ctx, method, &path, request, peer);
    }

    // ---- the cache itself, matched on its parameters rather than its path ----
    if query.has("spreadsheetId") && query.has("sheetNumber") {
        let spreadsheet_id = query.value("spreadsheetId");
        let file = cache_file_path(settings, &spreadsheet_id, &query.value("sheetNumber"));

        if method == "POST" {
            // Writes always land. Bypass is about not serving, not going cold.
            let _ = std::fs::create_dir_all(cache_directory(settings));
            if std::fs::write(&file, &request.body).is_err() {
                return Response::json(500, r#"{"error":"Cannot write cache file"}"#);
            }
            // Somebody paid Google for this, unless it was us.
            if query.value("via") != "client" {
                ctx.resolver.note_template_read(&spreadsheet_id);
            }
            return Response::json(200, r#"{"success":"Sheet updated"}"#);
        }
        if method != "GET" {
            return Response::json(405, r#"{"error":"Method not allowed"}"#);
        }
        if is_bypassing(settings) {
            return Response::json(404, r#"{"error":"Sheet not found","reason":"bypass"}"#);
        }
        let Ok(cached) = std::fs::read(&file) else {
            return Response::json(404, r#"{"error":"Sheet not found"}"#);
        };
        let mut response = Response::json(200, cached);
        response.cached_at = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()
            .map(DateTime::<Utc>::from);
        return response;
    }

    Response::json(404, r#"{"error":"No such route"}"#)
}

fn templates(
    ctx: &CacheContext,
    method: &str,
    path: &str,
    request: &Request,
    peer: IpAddr,
) -> Response {
    let packs = &*ctx.packs;
    if !packs.is_enabled() {
        return Response::json(
            403,
            r#"{"error":"Template push is switched off on this client"}"#,
        );
    }
    let peer = lockout_key(peer, request);
    if packs.is_throttled(&peer) {
        return Response::json(
            429,
            r#"{"error":"Too many wrong tokens from this address; try later"}"#,
        );
    }
    let expected = packs.token();
    if expected.is_empty() || request.push_token != expected {
        packs.note_bad_token(&peer);
        return Response::json(401, r#"{"error":"Missing or wrong X-Template-Token"}"#);
    }
    packs.note_good_token(&peer);

    let mut remainder = &path["/templates".len()..];
    if let Some(rest) = remainder.strip_prefix('/') {
        remainder = rest;
    }

    if remainder == "info" {
        return Response::json(200, qt_json::to_indented(&packs.identify()));
    }
    if remainder.is_empty() {
        if method != "GET" {
            return Response::json(405, r#"{"error":"Method not allowed"}"#);
        }
        return Response::json(200, qt_json::to_indented(&packs.list_packs()));
    }

    let (pack, relative) = match remainder.find('/') {
        Some(slash) => (&remainder[..slash], &remainder[slash + 1..]),
        None => (remainder, ""),
    };

    if relative.is_empty() {
        if method != "GET" {
            return Response::json(405, r#"{"error":"Method not allowed"}"#);
        }
        let (described, found) = packs.describe_pack(pack);
        return Response::json(
            if found { 200 } else { 404 },
            qt_json::to_indented(&described),
        );
    }

    if method != "PUT" {
        return Response::json(405, r#"{"error":"Method not allowed"}"#);
    }

    let (status, reason) = packs.install_file(pack, relative, &request.body, &request.content_sha1);
    if status == 200 {
        let ok = Json::from(
            caspar_common::json_object! { "ok" => true, "pack" => pack, "path" => relative, "bytes" => request.body.len() },
        );
        return Response::json(200, qt_json::to_compact(&ok));
    }
    let failure = Json::from(
        caspar_common::json_object! { "error" => reason, "pack" => pack, "path" => relative },
    );
    Response::json(status, qt_json::to_compact(&failure))
}

/// What clients may hold of the server, one at a time and all together.
///
/// The original had none of these: a client could hold a connection open
/// for ever by sending a byte now and then, any number of clients could, and
/// each could make it buffer whatever it announced (DIFFERENCES.md). A
/// request that breaks a limit is dropped without an answer, as an oversized
/// header block always was.
#[derive(Clone, Debug, PartialEq)]
pub struct ServerLimits {
    /// The request line and headers must all arrive within this.
    pub header_timeout: Duration,
    /// A connection that sends nothing for this long is dropped.
    pub idle_timeout: Duration,
    /// Once the headers are in, the body may take this long...
    pub body_grace: Duration,
    /// ...plus one second for every this many bytes it announced.
    pub min_body_rate: u64,
    /// Connections served at once; more are closed as they arrive.
    pub max_connections: usize,
    /// Connections served at once from one address.
    pub max_connections_per_peer: usize,
    /// Memory the requests of all connections may take together.
    pub max_buffered: usize,
    /// An answer must be taken by the client within this.
    pub write_timeout: Duration,
}

impl Default for ServerLimits {
    fn default() -> Self {
        Self {
            header_timeout: Duration::from_secs(30),
            idle_timeout: IDLE_TIMEOUT,
            body_grace: Duration::from_secs(60),
            min_body_rate: 16 * 1024,
            max_connections: 512,
            max_connections_per_peer: 64,
            max_buffered: 1024 * 1024 * 1024,
            write_timeout: IDLE_TIMEOUT,
        }
    }
}

/// How long the accept loop waits after the system refused a connection
/// (out of file handles, say) before it tries again, rather than spinning.
pub const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// The connections being served, and the request bytes they hold.
#[derive(Debug, Default)]
struct Occupancy {
    peers: Mutex<HashMap<IpAddr, usize>>,
    buffered: AtomicUsize,
}

/// One admitted connection; gives its place back when dropped.
struct Slot {
    occupancy: Arc<Occupancy>,
    peer: IpAddr,
    held: usize,
}

/// localhost seen through a dual-stack socket is still localhost.
fn canonical(peer: IpAddr) -> IpAddr {
    match peer {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(peer, IpAddr::V4),
        v4 => v4,
    }
}

impl Occupancy {
    fn admit(self: &Arc<Self>, peer: IpAddr, limits: &ServerLimits) -> Option<Slot> {
        let peer = canonical(peer);
        let mut peers = self.peers.lock().unwrap_or_else(|e| e.into_inner());
        let total: usize = peers.values().sum();
        let from_peer = peers.get(&peer).copied().unwrap_or(0);
        if total >= limits.max_connections || from_peer >= limits.max_connections_per_peer {
            return None;
        }
        *peers.entry(peer).or_default() += 1;
        Some(Slot {
            occupancy: self.clone(),
            peer,
            held: 0,
        })
    }
}

impl Slot {
    /// Counts `bytes` more against every connection's total; false when
    /// that would pass `limit`.
    fn hold(&mut self, bytes: usize, limit: usize) -> bool {
        let before = self.occupancy.buffered.fetch_add(bytes, Ordering::SeqCst);
        if before.saturating_add(bytes) > limit {
            self.occupancy.buffered.fetch_sub(bytes, Ordering::SeqCst);
            return false;
        }
        self.held += bytes;
        true
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.occupancy
            .buffered
            .fetch_sub(self.held, Ordering::SeqCst);
        let mut peers = self
            .occupancy
            .peers
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(count) = peers.get_mut(&self.peer) {
            *count -= 1;
            if *count == 0 {
                peers.remove(&self.peer);
            }
        }
    }
}

/// The server: started when any of the cache, template push or the live run
/// sheet is on, since all three ride on this one socket.
pub struct SheetCacheServer {
    port: Mutex<u16>,
    task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl Default for SheetCacheServer {
    fn default() -> Self {
        Self::new()
    }
}

impl SheetCacheServer {
    /// A server that is not listening.
    pub fn new() -> Self {
        Self {
            port: Mutex::new(0),
            task: Mutex::new(None),
        }
    }

    /// Whether it is listening.
    pub fn is_running(&self) -> bool {
        self.task
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|t| !t.is_finished())
    }

    /// The port it listens on; 0 when it is not.
    pub fn listening_port(&self) -> u16 {
        if self.is_running() {
            *self.port.lock().unwrap()
        } else {
            0
        }
    }

    /// Starts when wanted; safe to call again. Listens on Settings > Web server
    /// listens on (WebServerAddress), every network when that is empty.
    pub async fn start(&self, ctx: CacheContext) -> std::io::Result<()> {
        self.start_with_limits(ctx, ServerLimits::default()).await
    }

    /// [`start`](Self::start) with other limits (tests use short ones).
    pub async fn start_with_limits(
        &self,
        ctx: CacheContext,
        limits: ServerLimits,
    ) -> std::io::Result<()> {
        if self.is_running() {
            return Ok(());
        }
        if !is_enabled(&*ctx.settings) && !ctx.packs.is_enabled() && !ctx.run_sheet_enabled() {
            return Ok(());
        }
        let _ = std::fs::create_dir_all(cache_directory(&*ctx.settings));

        let port = configured_port(&*ctx.settings);
        let bind = ctx.settings.get("WebServerAddress").trim().to_string();
        // QHostAddress(bind): 127.1, padded and scoped (fe80::1%eth0) forms
        // included; anything it rejects means every network.
        let address = qtcompat::ip::HostAddress::parse(&bind);
        let listener = match qtcompat::net::listen(address.as_ref(), port) {
            Ok(listener) => {
                log::debug!(
                    "Hosting the sheet cache on port {port}, files in {}",
                    cache_directory(&*ctx.settings)
                );
                listener
            }
            Err(error) => {
                log::warn!("Unable to host the sheet cache on port {port}: {error}");
                return Err(error);
            }
        };
        *self.port.lock().unwrap() = listener.local_addr()?.port();

        let limits = Arc::new(limits);
        let occupancy = Arc::new(Occupancy::default());
        let task = tokio::spawn(async move {
            let mut refused_since_last_log = false;
            loop {
                let (socket, peer) = match listener.accept().await {
                    Ok(accepted) => accepted,
                    // EMFILE and the like come back at once: without a
                    // pause this loop would spin a core until a handle frees.
                    Err(error) => {
                        log::warn!("Sheet cache server cannot accept a connection: {error}");
                        tokio::time::sleep(ACCEPT_BACKOFF).await;
                        continue;
                    }
                };
                let Some(slot) = occupancy.admit(peer.ip(), &limits) else {
                    if !refused_since_last_log {
                        log::warn!(
                            "Sheet cache server is full; closing new connections from {}",
                            peer.ip()
                        );
                        refused_since_last_log = true;
                    }
                    drop(socket);
                    continue;
                };
                refused_since_last_log = false;
                let ctx = ctx.clone();
                let limits = limits.clone();
                tokio::spawn(async move { serve(socket, peer.ip(), ctx, &limits, slot).await });
            }
        });
        *self.task.lock().unwrap() = Some(task);
        Ok(())
    }

    /// Stops listening.
    pub fn stop(&self) {
        if let Some(task) = self.task.lock().unwrap().take() {
            task.abort();
        }
    }
}

async fn serve(
    mut socket: TcpStream,
    peer: IpAddr,
    ctx: CacheContext,
    limits: &ServerLimits,
    mut slot: Slot,
) {
    let mut reader = RequestReader::new();
    let mut chunk = [0u8; 16 * 1024];
    let mut deadline = Instant::now() + limits.header_timeout;
    let response = loop {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let wait = limits.idle_timeout.min(deadline - now);
        let n = match tokio::time::timeout(wait, socket.read(&mut chunk)).await {
            Ok(Ok(0)) | Ok(Err(_)) | Err(_) => return,
            Ok(Ok(n)) => n,
        };
        let had_head = reader.has_head();
        let before = reader.allocated();
        let parsed = reader.push(&chunk[..n]);
        // Count what the buffer takes, not just what it holds: a growing Vec
        // can take twice its length.
        let grown = reader.allocated().saturating_sub(before);
        if !slot.hold(grown, limits.max_buffered) {
            log::warn!("Sheet cache server dropped a request from {peer}: too much buffered");
            return;
        }
        match parsed {
            Parsed::Incomplete => {
                if !had_head && reader.has_head() {
                    let remaining = reader.body_remaining().unwrap_or(0) as u64;
                    deadline = Instant::now()
                        + limits.body_grace
                        + Duration::from_secs(remaining / limits.min_body_rate.max(1));
                }
            }
            Parsed::Abort => return,
            Parsed::Malformed => break Response::json(400, r#"{"error":"Malformed request"}"#),
            Parsed::Complete(request) => {
                let ctx = ctx.clone();
                // File and lock work: off the reactor.
                break tokio::task::spawn_blocking(move || handle(&ctx, &request, peer))
                    .await
                    .unwrap_or_else(|_| Response::json(500, r#"{"error":"Internal error"}"#));
            }
        }
    };
    drop(reader);
    let _ = tokio::time::timeout(limits.write_timeout, async {
        let _ = socket.write_all(&response.to_bytes()).await;
        let _ = socket.flush().await;
        let _ = socket.shutdown().await;
    })
    .await;
}

/// `QDir(base).filePath(name)` for callers outside this module.
pub fn join(base: &str, name: &str) -> String {
    file_path(base, name)
}

#[cfg(test)]
mod bind_tests {
    use super::*;

    // difference: sheets/listening-every-network
    #[tokio::test]
    async fn every_network_takes_ipv4_too() {
        let listener = qtcompat::net::listen_any(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let accept =
            tokio::spawn(async move { listener.accept().await.map(|(_, peer)| peer.ip()) });
        TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let peer = accept.await.unwrap().unwrap();
        // Local either way, as the bypass check sees it.
        assert!(may_change_bypass(peer, "", ""));
    }
}
