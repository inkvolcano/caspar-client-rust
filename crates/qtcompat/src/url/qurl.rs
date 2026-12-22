//! Port of the parts of Qt 6.5 `QUrl` that `HttpRequest` and
//! `QNetworkAccessManager` use: tolerant-mode parsing, `setQuery(QUrlQuery)`,
//! `toString()`, `toEncoded()`, the request-line form, `resolved()` and the
//! accessors the HTTP layer reads.

use super::idna::{ace_do, AceLeadingDot, AceOperation};
use super::ip;
use super::query::UrlQuery;
use super::recode::{self, decode, encode, Modification};

// Section bits (QUrlPrivate::Section)
const SCHEME: u8 = 0x01;
const USER_NAME: u8 = 0x02;
const PASSWORD: u8 = 0x04;
const USER_INFO: u8 = USER_NAME | PASSWORD;
const HOST: u8 = 0x08;
const PORT: u8 = 0x10;
const AUTHORITY: u8 = USER_INFO | HOST | PORT;
const QUERY: u8 = 0x40;
const FRAGMENT: u8 = 0x80;

// QUrl::UrlFormattingOption
/// `QUrl::RemoveScheme`.
pub const REMOVE_SCHEME: u32 = 0x1;
/// `QUrl::RemovePassword`.
pub const REMOVE_PASSWORD: u32 = 0x2;
/// `QUrl::RemoveUserInfo`.
pub const REMOVE_USER_INFO: u32 = REMOVE_PASSWORD | 0x4;
/// `QUrl::RemovePort`.
pub const REMOVE_PORT: u32 = 0x8;
/// `QUrl::RemoveAuthority`.
pub const REMOVE_AUTHORITY: u32 = REMOVE_USER_INFO | REMOVE_PORT | 0x10;
/// `QUrl::RemovePath`.
pub const REMOVE_PATH: u32 = 0x20;
/// `QUrl::RemoveQuery`.
pub const REMOVE_QUERY: u32 = 0x40;
/// `QUrl::RemoveFragment`.
pub const REMOVE_FRAGMENT: u32 = 0x80;
/// `QUrl::NormalizePathSegments`.
pub const NORMALIZE_PATH_SEGMENTS: u32 = 0x1000;

const USER_NAME_IN_ISOLATION: &[Modification] = &[
    decode(':'),
    decode('@'),
    decode(']'),
    decode('['),
    decode('/'),
    decode('?'),
    decode('#'),
    decode('"'),
    decode('<'),
    decode('>'),
    decode('^'),
    decode('\\'),
    decode('|'),
    decode('{'),
    decode('}'),
];
const PASSWORD_IN_ISOLATION: &[Modification] = USER_NAME_IN_ISOLATION.split_at(1).1;
const PATH_IN_ISOLATION: &[Modification] = USER_NAME_IN_ISOLATION.split_at(5).1;
const QUERY_IN_ISOLATION: &[Modification] = USER_NAME_IN_ISOLATION.split_at(6).1;
const FRAGMENT_IN_ISOLATION: &[Modification] = USER_NAME_IN_ISOLATION.split_at(7).1;

const USER_NAME_IN_URL: &[Modification] = &[
    encode(':'),
    encode('@'),
    encode(']'),
    encode('['),
    encode('/'),
    encode('?'),
    encode('#'),
];
const PASSWORD_IN_URL: &[Modification] = USER_NAME_IN_URL.split_at(1).1;
const PATH_IN_URL: &[Modification] = USER_NAME_IN_URL.split_at(5).1;
const QUERY_IN_URL: &[Modification] = USER_NAME_IN_URL.split_at(6).1;
const FRAGMENT_IN_URL: &[Modification] = USER_NAME_IN_URL.split_at(6).1;

/// A URL held the way `QUrl` holds it: each component in its PrettyDecoded
/// form, plus which sections are present and whether parsing hit an error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QUrl {
    scheme: String,
    user_name: String,
    password: String,
    host: String,
    path: String,
    query: String,
    fragment: String,
    port: i32,
    present: u8,
    error: bool,
    local_file: bool,
}

fn slice(chars: &[char], from: usize, to: usize) -> String {
    chars[from..to].iter().collect()
}

fn recode_from_user(chars: &[char], from: usize, to: usize, actions: &[Modification]) -> String {
    recode::recoded(&slice(chars, from, to), recode::PRETTY_DECODED, actions)
}

impl QUrl {
    /// `QUrl(url)` in TolerantMode.
    pub fn parse(url: &str) -> QUrl {
        let mut u = QUrl {
            port: -1,
            ..QUrl::default()
        };
        u.parse_into(url);
        u
    }

    /// `QUrl::fromEncoded`: the bytes are read with `QString::fromUtf8`, which
    /// writes one U+FFFD for each byte of a bad sequence (`from_utf8_lossy`
    /// writes one per sequence).
    pub fn from_encoded(bytes: &[u8]) -> QUrl {
        QUrl::parse(&crate::utf8::from_utf8(bytes))
    }

    fn parse_into(&mut self, url: &str) {
        let data: Vec<char> = url.chars().collect();
        let len = data.len();
        let mut colon: Option<usize> = None;
        let mut question: Option<usize> = None;
        let mut hash: Option<usize> = None;
        for (i, &uc) in data.iter().enumerate() {
            if uc == '#' && hash.is_none() {
                hash = Some(i);
                break;
            }
            if question.is_none() {
                if uc == ':' && colon.is_none() {
                    colon = Some(i);
                } else if uc == '?' {
                    question = Some(i);
                }
            }
        }

        let hier_start = match colon {
            Some(c) if self.set_scheme(&data, c) => c + 1,
            _ => {
                self.scheme.clear();
                self.present = 0;
                0
            }
        };

        let hier_end = question
            .unwrap_or(usize::MAX)
            .min(hash.unwrap_or(usize::MAX))
            .min(len);
        if hier_end >= hier_start + 2 && data[hier_start] == '/' && data[hier_start + 1] == '/' {
            let mut authority_end = hier_end;
            for (i, &c) in data
                .iter()
                .enumerate()
                .take(authority_end)
                .skip(hier_start + 2)
            {
                if c == '/' {
                    authority_end = i;
                    break;
                }
            }
            self.set_authority(&data, hier_start + 2, authority_end);
            self.path = recode_from_user(&data, authority_end, hier_end, PATH_IN_ISOLATION);
        } else {
            self.user_name.clear();
            self.password.clear();
            self.host.clear();
            self.port = -1;
            if hier_start < hier_end {
                self.path = recode_from_user(&data, hier_start, hier_end, PATH_IN_ISOLATION);
            } else {
                self.path.clear();
            }
        }

        if let Some(q) = question {
            if q < hash.unwrap_or(usize::MAX) {
                self.present |= QUERY;
                self.query = recode_from_user(
                    &data,
                    q + 1,
                    hash.unwrap_or(len).min(len),
                    QUERY_IN_ISOLATION,
                );
            }
        }
        if let Some(h) = hash {
            self.present |= FRAGMENT;
            self.fragment = recode_from_user(&data, h + 1, len, FRAGMENT_IN_ISOLATION);
        }
    }

    fn set_scheme(&mut self, data: &[char], len: usize) -> bool {
        self.scheme.clear();
        if len == 0 {
            return false;
        }
        self.present |= SCHEME;
        for (i, &c) in data[..len].iter().enumerate() {
            if c.is_ascii_alphabetic() {
                continue;
            }
            if i > 0 && (c.is_ascii_digit() || c == '+' || c == '-' || c == '.') {
                continue;
            }
            return false;
        }
        self.scheme = slice(data, 0, len).to_ascii_lowercase();
        self.local_file = self.scheme == "file";
        true
    }

    fn set_authority(&mut self, auth: &[char], mut from: usize, end: usize) {
        self.present &= !AUTHORITY;
        self.present |= HOST;
        self.port = -1;

        if from != end {
            if let Some(at) = auth[from..]
                .iter()
                .position(|&c| c == '@')
                .map(|p| p + from)
            {
                if at < end {
                    self.set_user_info(auth, from, at);
                    from = at + 1;
                }
            }

            let mut colon = auth[..end].iter().rposition(|&c| c == ':');
            if matches!(colon, Some(c) if c < from) {
                colon = None;
            }
            if let Some(c) = colon {
                if c < end && auth.get(from) == Some(&'[') {
                    let closing = auth[from..]
                        .iter()
                        .position(|&x| x == ']')
                        .map(|p| p + from);
                    if closing.is_none_or(|b| b > c) {
                        colon = None;
                    }
                }
            }
            if let Some(c) = colon {
                if c + 1 < end {
                    let mut x: u64 = 0;
                    let mut ok = true;
                    for &d in &auth[c + 1..end] {
                        if d.is_ascii_digit() {
                            x = x * 10 + (d as u64 - '0' as u64);
                            if x > u16::MAX as u64 {
                                ok = false;
                                break;
                            }
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        self.port = x as i32;
                    } else {
                        self.error = true;
                    }
                }
            }
            let host_end = colon.map_or(end, |c| c.min(end));
            let value: String = slice(auth, from, host_end);
            if !self.set_host(&value, true) {
                self.error = true;
            }
            return;
        }
        // reached only for an empty authority; Qt's loop body does not run
        // and it falls through to clearing everything except the host
        self.present &= !AUTHORITY | HOST;
        self.user_name.clear();
        self.password.clear();
        self.host.clear();
        self.port = -1;
    }

    fn set_user_info(&mut self, data: &[char], from: usize, end: usize) {
        let delim = data[from..]
            .iter()
            .position(|&c| c == ':')
            .map(|p| p + from);
        let name_end = delim.map_or(end, |d| d.min(end));
        self.present |= USER_NAME;
        self.user_name = recode_from_user(data, from, name_end, USER_NAME_IN_ISOLATION);
        match delim {
            Some(d) if d < end => {
                self.present |= PASSWORD;
                self.password = recode_from_user(data, d + 1, end, PASSWORD_IN_ISOLATION);
            }
            _ => {
                self.password.clear();
                self.present &= !PASSWORD;
            }
        }
    }

    /// `QUrlPrivate::setHost`. `tolerant` is false for the StrictMode
    /// recursion after percent-decoding.
    fn set_host(&mut self, value: &str, tolerant: bool) -> bool {
        self.host.clear();
        self.present |= HOST;
        if value.is_empty() {
            return true;
        }
        let chars: Vec<char> = value.chars().collect();
        if chars[0] == '[' {
            if *chars.last().unwrap() != ']' {
                return false;
            }
            if chars.len() > 5 && chars[1] == 'v' {
                return self.parse_ip_future(&chars, tolerant);
            }
            let inner: String = chars[1..chars.len() - 1].iter().collect();
            return self.parse_ip6_host(&inner, tolerant);
        }
        if let Some(a) = ip::parse_ip4(value) {
            self.host = ip::ip4_to_string(a);
            return true;
        }
        if tolerant {
            if let Some(s) = recode::url_recode(value, recode::PRETTY_DECODED, &[]) {
                if s.contains('%') {
                    return false;
                }
                return self.set_host(&s, false);
            }
        }
        let s = ace_do(
            value,
            AceOperation::NormalizeAce,
            AceLeadingDot::ForbidLeadingDot,
        );
        if s.is_empty() {
            return false;
        }
        self.host = match ip::parse_ip4(&s) {
            Some(a) => ip::ip4_to_string(a),
            None => s,
        };
        true
    }

    /// `parseIp6` (QUrl's wrapper with the zone id), WITHOUT the brackets.
    fn parse_ip6_host(&mut self, inner: &str, tolerant: bool) -> bool {
        let mut decoded = inner.to_string();
        if tolerant {
            if let Some(d) = recode::url_recode(inner, recode::PRETTY_DECODED, &[decode(':')]) {
                decoded = d;
            }
        }
        let mut zone_id = String::new();
        if let Some(p) = decoded.find("%25") {
            if decoded.rfind("%25") == Some(p) {
                zone_id = decoded[p + 3..].to_string();
                decoded.truncate(p);
                if zone_id.is_empty() {
                    return false;
                }
            }
        }
        if decoded.is_empty() {
            return false;
        }
        let Some(address) = ip::parse_ip6(&decoded) else {
            return false;
        };
        let mut host = String::from("[");
        host.push_str(&ip::ip6_to_string(&address));
        if !zone_id.is_empty() {
            host.push_str("%25");
            host.push_str(&zone_id);
        }
        host.push(']');
        self.host = host;
        true
    }

    /// `parseIpFuture`: "[vH.xxx]".
    fn parse_ip_future(&mut self, chars: &[char], tolerant: bool) -> bool {
        const ACCEPTABLE: &str = "!$&'()*+,;=:-._~";
        if chars[3] != '.' || !chars[2].is_ascii_hexdigit() {
            return false;
        }
        let mut host: String = chars[..4].iter().collect();
        if chars[2] >= 'a' {
            let upper = chars[2].to_ascii_uppercase();
            host.replace_range(2..3, &upper.to_string());
        }
        let body: String = chars[4..chars.len() - 1].iter().collect();
        let body = if tolerant {
            recode::url_recode(&body, recode::FULLY_DECODED, &[]).unwrap_or(body)
        } else {
            body
        };
        for c in body.chars() {
            if c.is_ascii_alphanumeric() || (c.is_ascii() && ACCEPTABLE.contains(c)) {
                host.push(c);
            } else {
                // Qt builds the host in place and leaves what it had so far:
                // host() of "https://[v1.a\u{e9}]" is "v1." (the last
                // character chopped as if it were the ']').
                self.host = host;
                return false;
            }
        }
        host.push(']');
        self.host = host;
        true
    }

    // --- state -----------------------------------------------------------

    fn has_scheme(&self) -> bool {
        self.present & SCHEME != 0
    }
    fn has_authority(&self) -> bool {
        self.present & AUTHORITY != 0
    }
    fn has_user_info(&self) -> bool {
        self.present & USER_INFO != 0
    }
    fn has_user_name(&self) -> bool {
        self.present & USER_NAME != 0
    }
    fn has_password(&self) -> bool {
        self.present & PASSWORD != 0
    }
    /// `QUrl::hasQuery()`.
    pub fn has_query(&self) -> bool {
        self.present & QUERY != 0
    }
    fn has_fragment(&self) -> bool {
        self.present & FRAGMENT != 0
    }

    /// `QUrl::isEmpty`.
    pub fn is_empty(&self) -> bool {
        self.present == 0 && self.port == -1 && self.path.is_empty()
    }

    /// `QUrl::isValid`.
    pub fn is_valid(&self) -> bool {
        if self.is_empty() || self.error {
            return false;
        }
        let path: Vec<char> = self.path.chars().collect();
        if path.is_empty() {
            return true;
        }
        if path[0] == '/' {
            return self.has_authority() || path.len() == 1 || path[1] != '/';
        }
        if self.present & HOST != 0 {
            return false;
        }
        if self.has_scheme() {
            return true;
        }
        for c in path {
            if c == '/' {
                return true;
            }
            if c == ':' {
                return false;
            }
        }
        true
    }

    /// `QUrl::isRelative`.
    pub fn is_relative(&self) -> bool {
        !self.has_scheme()
    }

    /// `QUrl::scheme()`.
    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    /// `QUrl::port()`: -1 when absent.
    pub fn port(&self) -> i32 {
        self.port
    }

    /// `QUrl::port(defaultPort)`.
    pub fn port_or(&self, default: u16) -> u16 {
        if self.port == -1 {
            default
        } else {
            self.port as u16
        }
    }

    /// `QUrl::host()`, whose default is FullyDecoded (an IPv6 zone id comes
    /// back with "%25" decoded); IPv6 without brackets.
    pub fn host(&self) -> String {
        let mut s = String::new();
        self.append_host(&mut s, recode::FULLY_DECODED);
        strip_brackets(&s)
    }

    /// `QUrl::host(QUrl::FullyEncoded)`.
    pub fn host_encoded(&self) -> String {
        let mut s = String::new();
        self.append_host(&mut s, recode::FULLY_ENCODED);
        strip_brackets(&s)
    }

    /// `QUrl::userName(QUrl::FullyDecoded)` and `password(FullyDecoded)`.
    pub fn credentials(&self) -> Option<(String, String)> {
        if !self.has_user_name() && !self.has_password() {
            return None;
        }
        let user = recode::recoded(&self.user_name, recode::FULLY_DECODED, &[]);
        let password = recode::recoded(&self.password, recode::FULLY_DECODED, &[]);
        Some((user, password))
    }

    /// `!QUrl::userInfo().isEmpty()`.
    pub fn has_user_info_text(&self) -> bool {
        !self.user_name.is_empty() || self.has_password()
    }

    /// `QUrl::setQuery(const QUrlQuery&)`.
    pub fn set_url_query(&mut self, query: &UrlQuery) {
        self.error = false;
        self.query = query.to_string_pretty();
        if query.is_empty() {
            self.present &= !QUERY;
        } else {
            self.present |= QUERY;
        }
    }

    /// `QUrl::setPath(path)` with an already-decoded ASCII path such as "/".
    pub fn set_path_simple(&mut self, path: &str) {
        self.error = false;
        self.path = recode::recoded(path, recode::PRETTY_DECODED, PATH_IN_ISOLATION);
    }

    /// The path as stored (pretty-decoded, as `QUrl` keeps it).
    pub fn path(&self) -> &str {
        &self.path
    }

    // --- output ----------------------------------------------------------

    fn append_host(&self, out: &mut String, options: u32) {
        if self.host.is_empty() {
            return;
        }
        if self.host.starts_with('[') {
            if options != 0 {
                if let Some(s) = recode::url_recode(&self.host, options, &[]) {
                    out.push_str(&s);
                    return;
                }
            }
            out.push_str(&self.host);
        } else if options & recode::ENCODE_UNICODE != 0 && options & 0x400_0000 == 0 {
            out.push_str(&ace_do(
                &self.host,
                AceOperation::ToAceOnly,
                AceLeadingDot::AllowLeadingDot,
            ));
        } else {
            out.push_str(&self.host);
        }
    }

    fn append_component(out: &mut String, value: &str, options: u32, actions: &[Modification]) {
        if options & 0xFFFF_0000 == 0 {
            out.push_str(value);
        } else {
            out.push_str(&recode::recoded(value, options & 0xFFFF_0000, actions));
        }
    }

    /// `QUrl::toString(options)`.
    pub fn to_string_with(&self, options: u32) -> String {
        let mut url = String::new();
        if !self.is_valid() {
            return url;
        }
        let options = options | recode::ENCODE_RESERVED;
        let component = options & 0xFFFF_0000;

        if options & REMOVE_SCHEME == 0 && self.has_scheme() {
            url.push_str(&self.scheme);
            url.push(':');
        }
        let path_is_absolute = self.path.starts_with('/');
        if options & REMOVE_AUTHORITY != REMOVE_AUTHORITY && self.has_authority() {
            url.push_str("//");
            // appendAuthority / appendUserInfo (FullUrl tables)
            if options & REMOVE_USER_INFO != REMOVE_USER_INFO {
                if self.has_user_info() {
                    url.push_str(&recode::recoded(
                        &self.user_name,
                        component,
                        USER_NAME_IN_URL,
                    ));
                    if options & REMOVE_PASSWORD == 0 && self.has_password() {
                        url.push(':');
                        url.push_str(&recode::recoded(&self.password, component, PASSWORD_IN_URL));
                    }
                }
                if self.has_user_name() || (self.has_password() && options & REMOVE_PASSWORD == 0) {
                    url.push('@');
                }
            }
            self.append_host(&mut url, component);
            if options & REMOVE_PORT == 0 && self.port != -1 {
                url.push(':');
                url.push_str(&self.port.to_string());
            }
        } else if self.local_file && path_is_absolute {
            url.push_str("//");
        }

        if options & REMOVE_PATH == 0 {
            let path = if options & NORMALIZE_PATH_SEGMENTS != 0 {
                normalize_path_segments_remote(&self.path)
            } else {
                self.path.clone()
            };
            Self::append_component(&mut url, &path, options, PATH_IN_URL);
        }
        if options & REMOVE_QUERY == 0 && self.has_query() {
            url.push('?');
            Self::append_component(&mut url, &self.query, options, QUERY_IN_URL);
        }
        if options & REMOVE_FRAGMENT == 0 && self.has_fragment() {
            url.push('#');
            let actions = if options & recode::ENCODE_DELIMITERS != 0 {
                FRAGMENT_IN_URL
            } else {
                &[]
            };
            Self::append_component(&mut url, &self.fragment, options, actions);
        }
        url
    }

    /// `QUrl::toString()`.
    pub fn to_qstring(&self) -> String {
        self.to_string_with(recode::PRETTY_DECODED)
    }

    /// `QUrl::toEncoded()`.
    pub fn to_encoded(&self) -> String {
        self.to_string_with(recode::FULLY_ENCODED)
    }

    /// `QUrl::query(QUrl::FullyEncoded)`.
    pub fn query_encoded(&self) -> String {
        if !self.has_query() {
            return String::new();
        }
        recode::recoded(&self.query, recode::FULLY_ENCODED, QUERY_IN_URL)
    }

    /// `QHttpNetworkRequestPrivate::uri(false)`: the request-target sent on
    /// the request line.
    pub fn request_uri(&self) -> String {
        let mut copy = self.clone();
        let mut format = REMOVE_FRAGMENT
            | REMOVE_USER_INFO
            | recode::FULLY_ENCODED
            | REMOVE_SCHEME
            | REMOVE_AUTHORITY;
        if copy.path.is_empty() {
            copy.set_path_simple("/");
        } else {
            format |= NORMALIZE_PATH_SEGMENTS;
        }
        copy.to_string_with(format)
    }

    /// `QUrl::resolved`.
    pub fn resolved(&self, relative: &QUrl) -> QUrl {
        let mut t;
        if !relative.scheme.is_empty() || relative.has_authority() {
            t = relative.clone();
            if relative.scheme.is_empty() {
                t.scheme = self.scheme.clone();
                if self.has_scheme() {
                    t.present |= SCHEME;
                } else {
                    t.present &= !SCHEME;
                }
                t.local_file = self.local_file;
            }
        } else {
            t = QUrl {
                port: self.port,
                user_name: self.user_name.clone(),
                password: self.password.clone(),
                host: self.host.clone(),
                present: self.present & AUTHORITY,
                ..QUrl::default()
            };
            if relative.path.is_empty() {
                t.path = self.path.clone();
                if relative.has_query() {
                    t.query = relative.query.clone();
                    t.present |= QUERY;
                } else if self.has_query() {
                    t.query = self.query.clone();
                    t.present |= QUERY;
                }
            } else {
                t.path = if relative.path.starts_with('/') {
                    relative.path.clone()
                } else {
                    self.merge_paths(&relative.path)
                };
                if relative.has_query() {
                    t.query = relative.query.clone();
                    t.present |= QUERY;
                }
            }
            t.scheme = self.scheme.clone();
            if self.has_scheme() {
                t.present |= SCHEME;
            } else {
                t.present &= !SCHEME;
            }
            t.local_file = self.local_file;
        }
        t.fragment = relative.fragment.clone();
        if relative.has_fragment() {
            t.present |= FRAGMENT;
        } else {
            t.present &= !FRAGMENT;
        }
        t.path = remove_dots_from_path(&t.path);
        t
    }

    fn merge_paths(&self, relative: &str) -> String {
        if !self.host.is_empty() && self.path.is_empty() {
            return format!("/{relative}");
        }
        match self.path.rfind('/') {
            None => relative.to_string(),
            Some(p) => format!("{}{}", &self.path[..=p], relative),
        }
    }
}

fn strip_brackets(host: &str) -> String {
    if host.starts_with('[') && host.len() >= 2 {
        host[1..host.len() - 1].to_string()
    } else {
        host.to_string()
    }
}

/// `removeDotsFromPath` (RFC 3986 5.2.4 as Qt writes it), done in place on
/// one buffer exactly as Qt does, because Qt reads that buffer's first
/// character when deciding how to remove a leading "/..".
fn remove_dots_from_path(path: &str) -> String {
    let mut buf: Vec<char> = path.chars().collect();
    let size = buf.len();
    let end = size;
    let mut out = 0usize;
    let mut inp = 0usize;
    let at = |buf: &[char], k: usize| -> char { buf.get(k).copied().unwrap_or('\0') };
    if size == 1 && buf[0] == '.' {
        inp += 1;
    } else if size == 2 && buf[0] == '.' && buf[1] == '.' {
        inp += 2;
    }
    while inp < end {
        if size >= 2 && at(&buf, inp) == '.' && at(&buf, inp + 1) == '/' {
            inp += 2;
        } else if size >= 3
            && at(&buf, inp) == '.'
            && at(&buf, inp + 1) == '.'
            && at(&buf, inp + 2) == '/'
        {
            inp += 3;
        }
        if inp + 3 <= end
            && at(&buf, inp) == '/'
            && at(&buf, inp + 1) == '.'
            && at(&buf, inp + 2) == '/'
        {
            inp += 2;
            continue;
        } else if inp + 2 == end && at(&buf, inp) == '/' && at(&buf, inp + 1) == '.' {
            buf[out] = '/';
            out += 1;
            break;
        }
        if inp + 4 <= end
            && at(&buf, inp) == '/'
            && at(&buf, inp + 1) == '.'
            && at(&buf, inp + 2) == '.'
            && at(&buf, inp + 3) == '/'
        {
            while out > 0 {
                out -= 1;
                if buf[out] == '/' {
                    break;
                }
            }
            if out == 0 && buf[0] != '/' {
                inp += 1;
            }
            inp += 3;
            continue;
        } else if inp + 3 == end
            && at(&buf, inp) == '/'
            && at(&buf, inp + 1) == '.'
            && at(&buf, inp + 2) == '.'
        {
            while out > 0 {
                out -= 1;
                if buf[out] == '/' {
                    break;
                }
            }
            if buf[out] == '/' {
                out += 1;
            }
            break;
        }
        // Qt copies one character unconditionally here; when the "./"
        // prefix skip above reached the end it copies the string's NUL
        // terminator. The port stops instead.
        if inp < end {
            buf[out] = buf[inp];
            out += 1;
            inp += 1;
        }
        while inp < end && buf[inp] != '/' {
            buf[out] = buf[inp];
            out += 1;
            inp += 1;
        }
    }
    buf.truncate(out);
    buf.into_iter().collect()
}

/// `qt_normalizePathSegments(path, QDirPrivate::RemotePath)`.
pub fn normalize_path_segments_remote(name: &str) -> String {
    // On UTF-16 code units, as Qt does: a character outside the BMP is two
    // units, and the backward scan's offsets count them ("/.\u{1f600}/" is a
    // segment Qt keeps; on chars it looked like "/./").
    let p: Vec<u16> = name.encode_utf16().collect();
    let len = p.len() as isize;
    const SLASH: u16 = b'/' as u16;
    const DOT: u16 = b'.' as u16;
    if len == 0 {
        return name.to_string();
    }
    let prefix_length: isize = if p[0] == SLASH { 1 } else { 0 };
    let q = &p[prefix_length as usize..];
    let mut i: isize = len - 1 - prefix_length;
    let mut out: Vec<u16> = vec![0; len as usize];
    let mut used = len;
    let mut up = 0isize;
    let at = |k: isize| -> u16 {
        if k < 0 {
            0
        } else {
            q[k as usize]
        }
    };
    let is_dot = |k: isize| k > 1 && at(k - 1) == DOT && at(k - 2) == SLASH;
    let is_dot_dot = |k: isize| k > 2 && at(k - 1) == DOT && at(k - 2) == DOT && at(k - 3) == SLASH;

    while i >= 0 {
        if at(i) == SLASH {
            if up == 0 {
                if is_dot(i) {
                    i -= 2;
                    continue;
                }
                used -= 1;
                out[used as usize] = at(i);
            }
            i -= 1;
            continue;
        }
        if at(i) == DOT && (i == 0 || at(i - 1) == SLASH) {
            i -= 1;
            continue;
        }
        if i >= 1 && at(i) == DOT && at(i - 1) == DOT && (i < 2 || at(i - 2) == SLASH) {
            up += 1;
            i -= if i >= 2 { 3 } else { 2 };
            while i > 0 && up > 0 && at(i) == SLASH {
                up -= 1;
                i -= 1;
            }
            continue;
        }
        if up == 0 && used != len && out[used as usize] != SLASH {
            used -= 1;
            out[used as usize] = SLASH;
        }
        while i >= 0 {
            if at(i) == SLASH {
                if up == 0 {
                    while i > 0 && at(i) == SLASH && !is_dot_dot(i) {
                        if is_dot(i) {
                            i -= 2;
                            continue;
                        }
                        used -= 1;
                        out[used as usize] = at(i);
                        i -= 1;
                    }
                    if is_dot(i) {
                        i -= 2;
                    }
                    break;
                }
                i -= 1;
                break;
            }
            if up == 0 {
                used -= 1;
                out[used as usize] = at(i);
            }
            i -= 1;
        }
        if up > 0 {
            up -= 1;
        }
    }

    let is_empty = used == len;
    if prefix_length > 0 {
        if !is_empty && out[used as usize] == SLASH {
            used += 1;
        }
        used -= 1;
        out[used as usize] = p[0];
    } else if is_empty || out[used as usize] == SLASH {
        // "foo/.." resolves to nothing and "./" to a bare slash: Qt answers "."
        // or "./" respectively
        used -= 1;
        out[used as usize] = DOT;
    }
    if used == 0 {
        return name.to_string();
    }
    String::from_utf16_lossy(&out[used as usize..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_keeps_qt_pretty_form() {
        let u = QUrl::parse("HTTP://Example.COM:80/a b/c?x=1#frag");
        assert_eq!(u.to_qstring(), "http://example.com:80/a b/c?x=1#frag");
        assert_eq!(u.to_encoded(), "http://example.com:80/a%20b/c?x=1#frag");
    }

    #[test]
    fn request_uri_normalizes_dot_segments() {
        assert_eq!(QUrl::parse("http://h/a/../b").request_uri(), "/b");
        assert_eq!(QUrl::parse("http://h").request_uri(), "/");
        assert_eq!(QUrl::parse("http://h/a/./b/").request_uri(), "/a/b/");
    }

    #[test]
    fn resolved_follows_rfc3986() {
        let base = QUrl::parse("http://a/b/c/d;p?q");
        let r = |s: &str| base.resolved(&QUrl::parse(s)).to_qstring();
        assert_eq!(r("g"), "http://a/b/c/g");
        assert_eq!(r("/g"), "http://a/g");
        assert_eq!(r("../g"), "http://a/b/g");
        assert_eq!(r("?y"), "http://a/b/c/d;p?y");
        assert_eq!(r("//g"), "http://g");
    }

    /// Seen with Qt 6.4.2: a zone id holding ']' keeps a "%3A" after it
    /// decoded, so the shown URL has a ':' Qt reads back as a bad port.
    #[test]
    fn a_zone_id_with_a_bracket_does_not_round_trip_as_in_qt() {
        let u = QUrl::parse("ep://[::1%25a]%3A9]");
        assert!(u.is_valid());
        assert_eq!(u.to_qstring(), "ep://[::1%25a]:9]");
        assert_eq!(QUrl::parse("ep://[::1%25a]:9]").to_qstring(), "");
        // With the bracket encoded it does.
        let u = QUrl::parse("ep://[::1%25a%5Db%3Ac]");
        assert_eq!(u.to_qstring(), "ep://[::1%25a%5Db:c]");
        assert_eq!(QUrl::parse(&u.to_qstring()).to_qstring(), u.to_qstring());
    }
}
