//! The HTTP/1.1 wire format `QNetworkAccessManager` uses, without any I/O:
//! the request bytes (`QHttpNetworkConnectionPrivate::prepareRequest` and
//! `QHttpNetworkRequestPrivate::header`), a response parser
//! (`QHttpProtocolHandler`/`QHttpNetworkReplyPrivate`) and the body decoder
//! (`QDecompressHelper`).

use std::io::Read;

use qtcompat::url::idna::to_ace;
use qtcompat::url::ip::is_host_address;
use qtcompat::url::QUrl;

/// What a Windows or macOS build of the client (official Qt 6.5 binaries,
/// zlib only) advertises. Linux distribution builds of Qt with brotli/zstd
/// add those too; the release builds do not, so neither does the port.
pub const ACCEPT_ENCODING: &str = "gzip, deflate";
/// User agent.
pub const USER_AGENT: &str = "Mozilla/5.0";

/// Method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// `GET`.
    Get,
    /// `POST`.
    Post,
}

impl Method {
    /// The text form.
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
        }
    }
}

/// The value of the Host header for `url`.
pub fn host_header(url: &QUrl) -> String {
    let host_name = url.host();
    let mut host = if is_host_address(&host_name) {
        if host_name.contains(':') {
            format!("[{host_name}]")
        } else {
            host_name
        }
    } else {
        to_ace(&host_name)
    };
    // Deliberate difference: QUrl::host() decodes an IPv6 zone id fully and
    // Qt copies it into the header as it is, so "[::1%25%0D%0AX:%201]" would
    // put a line break (and a header of the URL's choosing) into the request.
    // Control characters and spaces are sent percent-encoded instead. Found
    // by the `qurl` fuzz target; see DIFFERENCES.md.
    if host.chars().any(|c| c.is_control() || c == ' ') {
        host = host
            .chars()
            .map(|c| {
                if c.is_control() || c == ' ' {
                    let mut buf = [0u8; 4];
                    c.encode_utf8(&mut buf)
                        .bytes()
                        .map(|b| format!("%{b:02X}"))
                        .collect()
                } else {
                    c.to_string()
                }
            })
            .collect();
    }
    if url.port() != -1 {
        host.push(':');
        host.push_str(&url.port().to_string());
    }
    host
}

/// The bytes of one request, headers in the order Qt writes them.
pub fn encode_request(
    method: Method,
    url: &QUrl,
    body: Option<&[u8]>,
    accept_language: &str,
    authorization: Option<&str>,
) -> Vec<u8> {
    encode_request_to(
        method,
        url,
        body,
        accept_language,
        authorization,
        false,
        None,
    )
}

/// [`encode_request`], with the whole URL as the request target when
/// `absolute` (plain HTTP through an HTTP proxy, as Qt sends it:
/// `GET http://host:port/path HTTP/1.1`, the other headers unchanged), and
/// a `Proxy-Authorization` header when one is given.
pub fn encode_request_to(
    method: Method,
    url: &QUrl,
    body: Option<&[u8]>,
    accept_language: &str,
    authorization: Option<&str>,
    absolute: bool,
    proxy_authorization: Option<&str>,
) -> Vec<u8> {
    let mut head = String::new();
    head.push_str(method.as_str());
    head.push(' ');
    if absolute {
        head.push_str(url.scheme());
        head.push_str("://");
        head.push_str(&host_header(url));
    }
    head.push_str(&url.request_uri());
    head.push_str(" HTTP/1.1\r\n");
    head.push_str(&format!("Host: {}\r\n", host_header(url)));
    if method == Method::Post {
        head.push_str(&format!(
            "Content-Length: {}\r\n",
            body.map_or(0, |b| b.len())
        ));
    }
    head.push_str("Connection: Keep-Alive\r\n");
    head.push_str(&format!("Accept-Encoding: {ACCEPT_ENCODING}\r\n"));
    head.push_str(&format!("Accept-Language: {accept_language}\r\n"));
    head.push_str(&format!("User-Agent: {USER_AGENT}\r\n"));
    if let Some(auth) = authorization {
        head.push_str(&format!("Authorization: {auth}\r\n"));
    }
    if let Some(auth) = proxy_authorization {
        head.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
    }
    if method == Method::Post && (body.is_some_and(|b| !b.is_empty()) || url.has_query()) {
        head.push_str("Content-Type: application/x-www-form-urlencoded\r\n");
    }
    head.push_str("\r\n");
    let mut bytes = head.into_bytes();
    if let (Method::Post, Some(body)) = (method, body) {
        bytes.extend_from_slice(body);
    }
    bytes
}

/// `QLocale::system().name()` turned into Qt's Accept-Language value.
pub fn accept_language_for(system_locale: &str) -> String {
    let locale = system_locale.replace('_', "-");
    if locale == "C" {
        "en,*".to_string()
    } else if locale.starts_with("en") {
        format!("{locale},*")
    } else {
        format!("{locale},en,*")
    }
}

/// A locale name split as `qt_splitLocaleName` splits it and read as
/// `QLocaleId::fromName` reads it: `None` for the C locale (no name, or a
/// language Qt has no code for), else the language code (canonical, lower
/// case) and the script and territory where they are codes Qt knows.
struct LocaleId {
    language: String,
    script: Option<&'static str>,
    territory: Option<&'static str>,
}

fn locale_id(name: &str) -> Option<LocaleId> {
    let valid = |tag: &str| !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric());
    let mut tags = name.split(['_', '-', '.', '@']);
    let language = tags
        .next()
        .filter(|t| valid(t) && (t.len() == 2 || t.len() == 3))?;
    let mut script = None;
    let mut territory = None;
    if let Some(tag) = tags.next().filter(|t| valid(t)) {
        // isScript is exact: "Latn" is a script, "latn" a (bad) territory.
        if let Some(code) = crate::qt_locales::SCRIPT_CODES.iter().find(|c| **c == tag) {
            script = Some(*code);
            territory = tags.next().filter(|t| valid(t));
        } else {
            territory = Some(tag);
        }
    }
    let language = language.to_ascii_lowercase();
    let language = crate::qt_locales::ALIASES
        .iter()
        .find(|(alias, _)| *alias == language)
        .map(|(_, code)| code.to_string())
        .unwrap_or(language);
    let territory = territory.and_then(|t| {
        let upper = t.to_ascii_uppercase();
        crate::qt_locales::TERRITORY_CODES
            .iter()
            .find(|c| **c == upper)
            .copied()
    });
    Some(LocaleId {
        language,
        script,
        territory,
    })
}

/// `QLocale(raw).name()`: "nl_NL.UTF-8" is "nl_NL", "sr@latin" "sr_RS",
/// "zh-Hant-HK" "zh_HK", "de_US" "de_DE" (Qt has no German for the US), an
/// unknown language "C". Worked out from the table of locales Qt 6.4 has
/// data for (`qt_locales.rs`); `oracle/locale_names` checks the rule against
/// every language, script and territory code Qt knows.
pub fn qlocale_name(raw: &str) -> String {
    if raw == "C" {
        return "C".to_string();
    }
    let Some(id) = locale_id(raw) else {
        return "C".to_string();
    };
    let Some((_, default)) = crate::qt_locales::DEFAULTS
        .iter()
        .find(|(l, _)| *l == id.language)
    else {
        return "C".to_string();
    };
    let l = &id.language;
    if let Some(script) = id.script {
        let key = format!("{l}_{script}");
        if let Some((_, name)) = crate::qt_locales::SCRIPTS.iter().find(|(k, _)| *k == key) {
            if let Some(t) = id.territory {
                if crate::qt_locales::LOCALES.contains(&format!("{l}_{script}_{t}").as_str()) {
                    return format!("{l}_{t}");
                }
            }
            return name.to_string();
        }
    }
    if let Some(t) = id.territory {
        let suffix = format!("_{t}");
        if crate::qt_locales::LOCALES.iter().any(|x| {
            x.starts_with(&format!("{l}_"))
                && x.ends_with(&suffix)
                && x.len() == l.len() + 5 + suffix.len()
        }) {
            return format!("{l}_{t}");
        }
    }
    default.to_string()
}

/// `contradicts()` in `qlocale_unix.cpp`: whether the first `LANGUAGE` entry
/// says more than, or something other than, what `LANG` says.
fn contradicts(maybe: &str, known: &str) -> bool {
    if maybe.is_empty() {
        return false;
    }
    let (Some(maybe), known) = (locale_id(maybe), locale_id(known)) else {
        // `maybe` is the C locale: it contradicts anything but C.
        return locale_id(known).is_some();
    };
    let Some(known) = known else {
        return true;
    };
    !(maybe.language == known.language
        && maybe.territory.is_none_or(|t| Some(t) == known.territory)
        && maybe.script.is_none_or(|s| Some(s) == known.script))
}

/// `QSystemLocale::fallbackLocale().name()` on Linux: `LC_ALL`, else
/// `LC_MESSAGES`, else `LANG`; then the first `LANGUAGE` entry if it
/// contradicts that.
pub fn linux_locale_name(var: impl Fn(&str) -> Option<String>) -> String {
    let var = |k: &str| var(k).filter(|v| !v.is_empty());
    let lang = var("LC_ALL")
        .or_else(|| var("LC_MESSAGES"))
        .or_else(|| var("LANG"))
        .unwrap_or_default();
    if lang.is_empty() || lang == "C" || lang == "POSIX" {
        return qlocale_name(&lang);
    }
    // Only the first entry is looked at, even when it is empty.
    if let Some(first) = var("LANGUAGE").and_then(|l| l.split(':').next().map(str::to_string)) {
        if contradicts(&first, &lang) {
            return qlocale_name(&first);
        }
    }
    qlocale_name(&lang)
}

/// The Accept-Language value for this machine.
pub fn system_accept_language() -> String {
    accept_language_for(&system_locale_name())
}

#[cfg(unix)]
fn system_locale_name() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Some(l) = sys_locale::get_locale() {
            return qlocale_name(&l);
        }
    }
    linux_locale_name(|k| std::env::var(k).ok())
}

#[cfg(not(unix))]
fn system_locale_name() -> String {
    sys_locale::get_locale()
        .map(|l| qlocale_name(&l))
        .unwrap_or_else(|| "C".to_string())
}

/// How the body of a response is delimited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BodyMode {
    None,
    Length(usize),
    Chunked,
    UntilClose,
}

/// One parsed response head.
#[derive(Clone, Debug, Default)]
pub struct ResponseHead {
    /// HTTP major version.
    pub major: u32,
    /// HTTP minor version.
    pub minor: u32,
    /// Status.
    pub status: u16,
    /// Header names and values, in the order received.
    pub headers: Vec<(String, String)>,
}

impl ResponseHead {
    /// Header.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// All values of a header joined the way Qt joins repeated fields.
    pub fn header_joined(&self, name: &str) -> Option<String> {
        let values: Vec<&str> = self
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect();
        if values.is_empty() {
            None
        } else {
            Some(values.join(", "))
        }
    }

    /// Whether the server keeps the connection open after this response.
    pub fn keep_alive(&self) -> bool {
        let connection = self
            .header_joined("connection")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if connection.contains("close") {
            return false;
        }
        if self.major == 1 && self.minor == 0 {
            return connection.contains("keep-alive");
        }
        true
    }
}

/// Parse error.
#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The status line is not `HTTP/x.y code reason`.
    BadStatusLine,
    /// A header line has no colon.
    BadHeader,
    /// A chunk of a chunked body is malformed.
    BadChunk,
}

/// Incremental response parser. Feed it bytes as they arrive; it yields the
/// head of the final (non-1xx) response and then the body.
pub struct ResponseParser {
    buf: Vec<u8>,
    head: Option<ResponseHead>,
    mode: BodyMode,
    body: Vec<u8>,
    chunk_remaining: Option<usize>,
    done: bool,
    in_trailers: bool,
    is_head_request: bool,
}

impl ResponseParser {
    /// Creates a `ResponseParser` with the original's defaults.
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            head: None,
            mode: BodyMode::None,
            body: Vec::new(),
            chunk_remaining: None,
            done: false,
            in_trailers: false,
            is_head_request: false,
        }
    }

    /// The head.
    pub fn head(&self) -> Option<&ResponseHead> {
        self.head.as_ref()
    }

    /// Whether it is done.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Whether anything at all has arrived.
    pub fn has_received_data(&self) -> bool {
        self.head.is_some() || !self.buf.is_empty()
    }

    /// The peer closed the connection. Returns true when that completes the
    /// response (a body delimited by the close).
    pub fn finish_on_close(&mut self) -> bool {
        if self.head.is_some() && self.mode == BodyMode::UntilClose {
            self.body.append(&mut self.buf);
            self.done = true;
        }
        self.done
    }

    /// The into body.
    pub fn into_body(self) -> Vec<u8> {
        self.body
    }

    /// Feed.
    pub fn feed(&mut self, data: &[u8]) -> Result<(), ParseError> {
        self.buf.extend_from_slice(data);
        loop {
            if self.done {
                return Ok(());
            }
            if self.head.is_none() {
                let Some(end) = find_head_end(&self.buf) else {
                    return Ok(());
                };
                let (pos, sep) = end;
                let raw: Vec<u8> = self.buf.drain(..pos + sep).collect();
                let head = parse_head(&raw[..pos])?;
                if (100..200).contains(&head.status) {
                    // 1xx: an interim response; the real one follows
                    continue;
                }
                self.mode = body_mode(&head, self.is_head_request);
                self.head = Some(head);
                if self.mode == BodyMode::None {
                    self.done = true;
                }
                continue;
            }
            match self.mode {
                BodyMode::None => {
                    self.done = true;
                }
                BodyMode::Length(n) => {
                    let take = (n - self.body.len()).min(self.buf.len());
                    self.body.extend(self.buf.drain(..take));
                    if self.body.len() == n {
                        self.done = true;
                    } else {
                        return Ok(());
                    }
                }
                BodyMode::UntilClose => {
                    self.body.append(&mut self.buf);
                    return Ok(());
                }
                BodyMode::Chunked => {
                    if !self.feed_chunked()? {
                        return Ok(());
                    }
                }
            }
        }
    }

    /// Returns true when progress was made and the loop should continue.
    fn feed_chunked(&mut self) -> Result<bool, ParseError> {
        if self.in_trailers {
            let Some(pos) = find(&self.buf, b"\r\n") else {
                return Ok(false);
            };
            let line: Vec<u8> = self.buf.drain(..pos + 2).collect();
            if line.len() == 2 {
                self.done = true;
            }
            return Ok(true);
        }
        match self.chunk_remaining {
            None => {
                let Some(pos) = find(&self.buf, b"\r\n") else {
                    return Ok(false);
                };
                let line: Vec<u8> = self.buf.drain(..pos + 2).collect();
                let text = String::from_utf8_lossy(&line[..pos]);
                let size_text = text.split(';').next().unwrap_or("").trim();
                let size =
                    usize::from_str_radix(size_text, 16).map_err(|_| ParseError::BadChunk)?;
                if size == 0 {
                    self.in_trailers = true;
                } else {
                    self.chunk_remaining = Some(size);
                }
                Ok(true)
            }
            Some(0) => {
                if self.buf.len() < 2 {
                    return Ok(false);
                }
                self.buf.drain(..2);
                self.chunk_remaining = None;
                Ok(true)
            }
            Some(n) => {
                if self.buf.is_empty() {
                    return Ok(false);
                }
                let take = n.min(self.buf.len());
                self.body.extend(self.buf.drain(..take));
                self.chunk_remaining = Some(n - take);
                Ok(true)
            }
        }
    }
}

impl Default for ResponseParser {
    fn default() -> Self {
        Self::new()
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Where the head ends: the first empty line, as `QHttpNetworkReplyPrivate::
/// readHeader` finds it. Qt reads lines ended by `\n` and stops at the first
/// `\n\n` or `\n\r\n` (so CRLFCRLF, CRLFLF, LFCRLF and LFLF all end it).
/// Returns the position of that `\n` (the head is the bytes before it, a
/// trailing `\r` included) and how many bytes the terminator takes.
///
/// The earliest terminator must win: looking for CRLFCRLF anywhere first and
/// only then for LFLF made the head depend on how the response was split
/// into reads (found by the `http_response` fuzz target).
fn find_head_end(buf: &[u8]) -> Option<(usize, usize)> {
    buf.iter().enumerate().find_map(|(i, &b)| {
        if b != b'\n' {
            return None;
        }
        match buf.get(i + 1..) {
            Some([b'\n', ..]) => Some((i, 2)),
            Some([b'\r', b'\n', ..]) => Some((i, 3)),
            _ => None,
        }
    })
}

fn parse_head(raw: &[u8]) -> Result<ResponseHead, ParseError> {
    let text = String::from_utf8_lossy(raw);
    let mut lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    let status_line = lines.next().ok_or(ParseError::BadStatusLine)?;
    // "HTTP/1.1 200 OK"
    let rest = status_line
        .strip_prefix("HTTP/")
        .ok_or(ParseError::BadStatusLine)?;
    let mut parts = rest.splitn(3, ' ');
    let version = parts.next().ok_or(ParseError::BadStatusLine)?;
    let (major, minor) = version.split_once('.').ok_or(ParseError::BadStatusLine)?;
    let major: u32 = major.parse().map_err(|_| ParseError::BadStatusLine)?;
    let minor: u32 = minor.parse().map_err(|_| ParseError::BadStatusLine)?;
    let status: u16 = parts
        .next()
        .and_then(|s| s.get(..3))
        .and_then(|s| s.parse().ok())
        .ok_or(ParseError::BadStatusLine)?;
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            // obsolete line folding: continues the previous value
            if let Some(last) = headers.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
                continue;
            }
            return Err(ParseError::BadHeader);
        }
        let (name, value) = line.split_once(':').ok_or(ParseError::BadHeader)?;
        headers.push((name.trim().to_string(), value.trim().to_string()));
    }
    Ok(ResponseHead {
        major,
        minor,
        status,
        headers,
    })
}

fn body_mode(head: &ResponseHead, is_head_request: bool) -> BodyMode {
    if is_head_request || head.status == 204 || head.status == 304 {
        return BodyMode::None;
    }
    if head
        .header_joined("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        return BodyMode::Chunked;
    }
    if let Some(len) = head
        .header("content-length")
        .and_then(|v| v.trim().parse::<usize>().ok())
    {
        return if len == 0 {
            BodyMode::None
        } else {
            BodyMode::Length(len)
        };
    }
    BodyMode::UntilClose
}

/// `QDecompressHelper` for "gzip" and "deflate": zlib is opened with
/// automatic zlib/gzip header detection, raw deflate is tried when that
/// fails on the first block, and concatenated streams are all decoded.
/// Returns `None` when the data does not decompress.
pub fn decompress(encoding: &str, data: &[u8]) -> Option<Vec<u8>> {
    let encoding = encoding.trim().to_ascii_lowercase();
    if encoding != "gzip" && encoding != "deflate" {
        return Some(data.to_vec());
    }
    let mut out = Vec::new();
    let mut rest = data;
    let mut first = true;
    while !rest.is_empty() {
        let consumed = if rest.len() >= 2 && rest[0] == 0x1f && rest[1] == 0x8b {
            let mut decoder = flate2::bufread::GzDecoder::new(rest);
            decoder.read_to_end(&mut out).ok()?;
            rest.len() - decoder.into_inner().len()
        } else if rest.len() >= 2
            && (rest[0] & 0x0f) == 8
            && ((rest[0] as u16) << 8 | rest[1] as u16).is_multiple_of(31)
        {
            let mut decoder = flate2::bufread::ZlibDecoder::new(rest);
            decoder.read_to_end(&mut out).ok()?;
            rest.len() - decoder.into_inner().len()
        } else if first {
            let mut decoder = flate2::bufread::DeflateDecoder::new(rest);
            decoder.read_to_end(&mut out).ok()?;
            return Some(out);
        } else {
            return None;
        };
        if consumed == 0 {
            break;
        }
        rest = &rest[consumed..];
        first = false;
    }
    Some(out)
}

/// `QString::fromUtf8` on the body: a byte-order mark at the start is
/// dropped, and every byte of a broken sequence becomes its own U+FFFD (Rust's
/// lossy decoding gives one U+FFFD per broken sequence). Checked against Qt by
/// oracle/open_from_url.
pub fn body_text(body: &[u8]) -> String {
    qtcompat::from_utf8(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: web/accept-encoding-gzip-deflate
    #[test]
    fn get_request_bytes_match_qt() {
        // captured from the C++ client (Qt 6) by the oracle server
        let mut url = QUrl::parse("http://127.0.0.1:18080/a b/ä");
        let mut q = qtcompat::url::query::UrlQuery::new();
        q.add_query_item("name", "Hello World");
        q.add_query_item("ü", "x+y");
        url.set_url_query(&q);
        let bytes = encode_request(Method::Get, &url, None, "en,*", None);
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            "GET /a%20b/%C3%A4?name=Hello%20World&%C3%BC=x+y HTTP/1.1\r\nHost: 127.0.0.1:18080\r\n\
             Connection: Keep-Alive\r\nAccept-Encoding: gzip, deflate\r\nAccept-Language: en,*\r\n\
             User-Agent: Mozilla/5.0\r\n\r\n"
        );
    }

    #[test]
    fn accept_language_follows_qt() {
        assert_eq!(accept_language_for(&qlocale_name("C.UTF-8")), "en,*");
        assert_eq!(accept_language_for(&qlocale_name("en_GB.UTF-8")), "en-GB,*");
        assert_eq!(accept_language_for(&qlocale_name("nl")), "nl-NL,en,*");
        assert_eq!(accept_language_for(&qlocale_name("pt")), "pt-BR,en,*");
        assert_eq!(accept_language_for(&qlocale_name("no")), "nb-NO,en,*");
        assert_eq!(accept_language_for(&qlocale_name("sr@latin")), "sr-RS,en,*");
        assert_eq!(accept_language_for(&qlocale_name("xx_YY")), "en,*");
        assert_eq!(
            accept_language_for(&qlocale_name("zh-Hans-CN")),
            "zh-CN,en,*"
        );
    }

    /// `QLocale(name).name()` from the Qt oracle (oracle/web/locale_oracle.cpp):
    /// every language in likely_territory plus territory, script and
    /// encoding spellings.
    #[test]
    fn qlocale_names_match_qt() {
        let golden = include_str!("../tests/data/locale_golden.txt");
        let mut n = 0;
        for line in golden.lines() {
            let (input, qt) = line.split_once('\t').unwrap();
            assert_eq!(qlocale_name(input), qt, "QLocale({input:?}).name()");
            n += 1;
        }
        assert!(n >= 50);
        assert_eq!(qlocale_name(""), "C");
    }

    #[test]
    fn keep_alive_follows_the_connection_header_and_version() {
        let head = |text: &[u8]| {
            let mut p = ResponseParser::new();
            p.feed(text).unwrap();
            p.head().unwrap().keep_alive()
        };
        assert!(head(b"HTTP/1.1 200 OK\r\n\r\n"));
        assert!(!head(b"HTTP/1.1 200 OK\r\nConnection: Close\r\n\r\n"));
        assert!(!head(b"HTTP/1.0 200 OK\r\n\r\n"));
        assert!(head(b"HTTP/1.0 200 OK\r\nConnection: Keep-Alive\r\n\r\n"));
        assert!(!head(
            b"HTTP/1.0 200 OK\r\nConnection: keep-alive, close\r\n\r\n"
        ));
        // only 1.0 needs the keep-alive token
        assert!(head(b"HTTP/2.0 200 OK\r\n\r\n"));
        assert!(head(b"HTTP/1.2 200 OK\r\n\r\n"));
        assert!(head(b"HTTP/0.0 200 OK\r\n\r\n"));
    }

    #[test]
    fn has_received_data_counts_partial_heads() {
        let mut p = ResponseParser::new();
        assert!(!p.has_received_data());
        p.feed(b"HTTP/1.1 2").unwrap();
        assert!(p.has_received_data());
        let mut whole = ResponseParser::new();
        whole.feed(b"HTTP/1.1 204 No Content\r\n\r\n").unwrap();
        assert!(whole.has_received_data());
    }

    #[test]
    fn host_header_escapes_only_controls_and_spaces() {
        let url = QUrl::parse("http://[fe80::1%25a%20b%09c]:81/");
        assert_eq!(host_header(&url), "[fe80::1%a%20b%09c]:81");
        assert_eq!(host_header(&QUrl::parse("http://[::1]/")), "[::1]");
        assert_eq!(
            host_header(&QUrl::parse("http://Bücher.example:8080/")),
            "xn--bcher-kva.example:8080"
        );
    }

    #[test]
    fn body_split_over_reads_stops_at_the_length() {
        let mut p = ResponseParser::new();
        p.feed(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nab")
            .unwrap();
        assert!(!p.is_done());
        p.feed(b"cdef").unwrap();
        assert!(p.is_done());
        assert_eq!(p.into_body(), b"abc");
    }

    #[test]
    fn a_close_completes_only_close_delimited_bodies() {
        let mut short = ResponseParser::new();
        short
            .feed(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nab")
            .unwrap();
        assert!(!short.finish_on_close());
        let mut open = ResponseParser::new();
        open.feed(b"HTTP/1.1 200 OK\r\n\r\nab").unwrap();
        open.feed(b"cd").unwrap();
        assert!(open.finish_on_close());
        assert_eq!(open.into_body(), b"abcd");
        let mut nothing = ResponseParser::new();
        assert!(!nothing.finish_on_close());
    }

    #[test]
    fn chunk_end_split_between_reads() {
        let mut p = ResponseParser::new();
        p.feed(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r")
            .unwrap();
        assert!(!p.is_done());
        p.feed(b"\n2\r\nde\r\n0\r\n\r\n").unwrap();
        assert!(p.is_done());
        assert_eq!(p.into_body(), b"abcde");
    }

    #[test]
    fn folded_header_lines_join_the_previous_value() {
        for fold in [&b" "[..], b"\t"] {
            let mut text = b"HTTP/1.1 200 OK\r\nX-A: one\r\n".to_vec();
            text.extend_from_slice(fold);
            text.extend_from_slice(b"two\r\nContent-Length: 0\r\n\r\n");
            let mut p = ResponseParser::new();
            p.feed(&text).unwrap();
            assert_eq!(
                p.head().unwrap().header_joined("x-a").as_deref(),
                Some("one two")
            );
        }
    }

    #[test]
    fn concatenated_streams_all_decode() {
        use flate2::write::{GzEncoder, ZlibEncoder};
        use flate2::Compression;
        use std::io::Write;
        let gz = |t: &[u8]| {
            let mut e = GzEncoder::new(Vec::new(), Compression::default());
            e.write_all(t).unwrap();
            e.finish().unwrap()
        };
        let zl = |t: &[u8]| {
            let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
            e.write_all(t).unwrap();
            e.finish().unwrap()
        };
        assert_eq!(
            decompress("gzip", &[gz(b"one"), gz(b"two")].concat()).unwrap(),
            b"onetwo"
        );
        assert_eq!(
            decompress("deflate", &[zl(b"one"), zl(b"two")].concat()).unwrap(),
            b"onetwo"
        );
        assert_eq!(
            decompress(" GZIP ", &[zl(b"a"), gz(b"b")].concat()).unwrap(),
            b"ab"
        );
        // something else after a first stream does not decode
        assert_eq!(
            decompress("gzip", &[gz(b"one"), b"junk".to_vec()].concat()),
            None
        );
        assert_eq!(decompress("br", b"as is").unwrap(), b"as is");
        // Raw deflate that starts like neither gzip nor zlib on its own
        // terms: a non-final stored block of 139 bytes (padding bits 00001,
        // so the first byte is 0x08 like a zlib method byte; 0x088b fails
        // the zlib header check; the second byte is gzip's 0x8b), then an
        // empty final fixed block.
        let mut raw = vec![0x08, 0x8b, 0x00, 0x74, 0xff];
        raw.extend(std::iter::repeat_n(b'r', 139));
        raw.extend([0x03, 0x00]);
        assert_eq!(decompress("deflate", &raw).unwrap(), vec![b'r'; 139]);
    }

    #[test]
    fn parses_chunked_and_interim_responses() {
        let mut p = ResponseParser::new();
        p.feed(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n")
            .unwrap();
        assert!(p.is_done());
        assert_eq!(p.head().unwrap().status, 200);
        assert_eq!(p.into_body(), b"abcde");
    }

    #[test]
    fn decompresses_gzip_zlib_and_raw_deflate() {
        use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
        use flate2::Compression;
        use std::io::Write;
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(b"zipped").unwrap();
        assert_eq!(
            decompress("gzip", &gz.finish().unwrap()).unwrap(),
            b"zipped"
        );
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(b"zlib").unwrap();
        assert_eq!(
            decompress("deflate", &z.finish().unwrap()).unwrap(),
            b"zlib"
        );
        let mut d = DeflateEncoder::new(Vec::new(), Compression::default());
        d.write_all(b"raw").unwrap();
        assert_eq!(decompress("deflate", &d.finish().unwrap()).unwrap(), b"raw");
    }

    /// Fuzz finding (http_response): a bare LF LF before a CRLF CRLF ends
    /// the head, however the bytes arrive.
    #[test]
    fn head_ends_at_the_first_empty_line_whatever_the_reads() {
        let response = b"HTTP/1.1 200 OK\r\nX-A: 1\n\nbody\r\nX-B: 2\r\n\r\nrest";
        let mut whole = ResponseParser::new();
        whole.feed(response).unwrap();
        whole.finish_on_close();
        let mut bytewise = ResponseParser::new();
        for b in response.iter() {
            bytewise.feed(std::slice::from_ref(b)).unwrap();
        }
        bytewise.finish_on_close();
        for parser in [whole, bytewise] {
            assert_eq!(
                parser.head().unwrap().headers,
                vec![("X-A".to_string(), "1".to_string())]
            );
            assert_eq!(parser.into_body(), b"body\r\nX-B: 2\r\n\r\nrest");
        }
    }

    #[test]
    fn head_terminators_qt_accepts() {
        for response in [
            &b"HTTP/1.1 200 OK\r\nA: 1\r\n\r\nx"[..],
            b"HTTP/1.1 200 OK\r\nA: 1\r\n\nx",
            b"HTTP/1.1 200 OK\nA: 1\n\r\nx",
            b"HTTP/1.1 200 OK\nA: 1\n\nx",
        ] {
            let mut parser = ResponseParser::new();
            parser.feed(response).unwrap();
            parser.finish_on_close();
            assert_eq!(parser.head().unwrap().header("a"), Some("1"));
            assert_eq!(parser.into_body(), b"x");
        }
        let mut parser = ResponseParser::new();
        parser.feed(b"HTTP/1.1 204 No Content\r\n\r\n").unwrap();
        assert!(parser.is_done());
        assert!(parser.head().unwrap().headers.is_empty());
    }

    // difference: web/control-characters-host-header-percent-encoded
    /// Fuzz finding (qurl): an IPv6 zone id cannot break the Host header.
    #[test]
    fn zone_id_cannot_inject_headers() {
        let url = QUrl::parse("http://[fe80::1%25eth0%0D%0AX-Evil:%201]:8080/x");
        let request = encode_request(Method::Get, &url, None, "en,*", None);
        let text = String::from_utf8(request).unwrap();
        assert!(!text.contains("\r\nX-Evil"), "{text}");
        let host = text.lines().nth(1).unwrap();
        assert!(
            host.starts_with("Host: [fe80::1%eth0%0D%0AX-Evil:%201]:8080"),
            "{host}"
        );
        // An ordinary zone id is sent as Qt sends it.
        let url = QUrl::parse("http://[fe80::1%25eth0]/");
        assert_eq!(host_header(&url), "[fe80::1%eth0]");
    }
}
