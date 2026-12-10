//! The proxy Qt 6 picks for a connection, as the original client got it.
//!
//! The C++ client never sets a proxy itself, so every `QNetworkAccessManager`
//! request (web items, updater, server downloads, bug report relay, sheets,
//! the scanner's media info) and every `QTcpSocket` used
//! `QNetworkProxyFactory::proxyForQuery`, which in Qt 6 asks the system
//! (`QT_USE_SYSTEM_PROXIES` is on by default):
//!
//! * **Linux** (the distribution's Qt, built with libproxy): the environment.
//!   [`EnvRules`] is libproxy 0.5's reading of it, pinned by
//!   `oracle/network_env` (`proxy_cases.txt`, golden
//!   `crates/qtcompat/tests/golden/proxy.txt`).
//! * **Windows**: the Internet Options proxy of the user
//!   (`WinHttpGetIEProxyConfigForCurrentUser`). [`WindowsRules`] reads its
//!   static part from the registry; automatic detection (WPAD) and setup
//!   scripts (PAC) are not run here.
//! * **macOS**: the network service's proxies (`SCDynamicStoreCopyProxies`).
//!   [`MacRules`] reads them from `scutil --proxy`; PAC is not run here.
//!
//! Before any of those, Qt sends anything for `localhost` or a loopback
//! address straight there ([`is_local`]).
//!
//! What the port does with the answer is up to the caller: caspar-web,
//! the updater, sheets and the media info client send HTTP through it; AMCP,
//! the repository and NDI LIST connect directly (see `docs/network-environment.md`).

use std::net::IpAddr;

use crate::ip::HostAddress;

/// What kind of proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProxyKind {
    /// `QNetworkProxy::HttpProxy`: plain HTTP is sent to it with the full URL
    /// as the request target; anything else goes through `CONNECT`.
    Http,
    /// `QNetworkProxy::Socks5Proxy`.
    Socks5,
}

/// A proxy to connect through.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Proxy {
    /// HTTP or SOCKS 5.
    pub kind: ProxyKind,
    /// Host name or address, as configured (lower case).
    pub host: String,
    /// Port; 0 when the setting named none (libproxy passes that on, and
    /// the connection then fails, as the original's did).
    pub port: u16,
    /// User name for the proxy (`QNetworkProxy::user()`), empty for none.
    /// Only the Linux environment carries one (`http://user:pw@proxy:3128`).
    pub user: String,
    /// Password for the proxy, empty for none.
    pub password: String,
}

impl Proxy {
    /// A proxy without credentials.
    pub fn new(kind: ProxyKind, host: impl Into<String>, port: u16) -> Self {
        Proxy {
            kind,
            host: host.into(),
            port,
            user: String::new(),
            password: String::new(),
        }
    }

    /// Whether a user name or password is set.
    pub fn has_credentials(&self) -> bool {
        !self.user.is_empty() || !self.password.is_empty()
    }

    /// `http://host:port` or `socks5://host:port`, with
    /// `user:password@` (percent-encoded) when the proxy has credentials,
    /// for clients that take a proxy URL (reqwest sends them as Basic
    /// `Proxy-Authorization`).
    pub fn url(&self) -> String {
        let scheme = match self.kind {
            ProxyKind::Http => "http",
            ProxyKind::Socks5 => "socks5",
        };
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let userinfo = if self.has_credentials() {
            format!(
                "{}:{}@",
                crate::percent::to_percent_encoding_str(&self.user),
                crate::percent::to_percent_encoding_str(&self.password)
            )
        } else {
            String::new()
        };
        format!("{scheme}://{userinfo}{host}:{}", self.port)
    }

    /// The `Proxy-Authorization` value for Basic authentication
    /// (`Basic base64(user:password)`, UTF-8 as Qt's QAuthenticator), or
    /// `None` without credentials.
    pub fn basic_authorization(&self) -> Option<String> {
        self.has_credentials().then(|| {
            format!(
                "Basic {}",
                base64(format!("{}:{}", self.user, self.password).as_bytes())
            )
        })
    }
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// What a connection is for, as `QNetworkProxyQuery` tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query<'a> {
    /// A URL request (`QNetworkAccessManager`). `host` as `QUrl::host()`
    /// gives it (lower case, IPv6 without brackets); `port` only when the URL
    /// names one.
    Url {
        /// `http`, `https`, `ftp`...
        scheme: &'a str,
        /// The URL's host.
        host: &'a str,
        /// The URL's explicit port.
        port: Option<u16>,
    },
    /// A TCP connection (`QTcpSocket::connectToHost`).
    Tcp {
        /// The host connected to.
        host: &'a str,
        /// Its port.
        port: u16,
    },
}

impl Query<'_> {
    fn host(&self) -> &str {
        match self {
            Query::Url { host, .. } | Query::Tcp { host, .. } => host,
        }
    }

    fn port(&self) -> Option<u16> {
        match self {
            Query::Url { port, .. } => *port,
            Query::Tcp { port, .. } => Some(*port),
        }
    }

    /// `QNetworkProxyQuery::protocolTag()`: the URL's scheme, empty for a
    /// socket.
    fn protocol_tag(&self) -> &str {
        match self {
            Query::Url { scheme, .. } => scheme,
            Query::Tcp { .. } => "",
        }
    }
}

/// One entry of the list Qt's system proxy factory returns.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    /// An HTTP or SOCKS 5 proxy.
    Use(Proxy),
    /// `QNetworkProxy::FtpCachingProxy`: never used for HTTP or a socket,
    /// so skipped when picking.
    FtpCaching(Proxy),
}

/// The proxy a `QNetworkAccessManager` request or a `QTcpSocket` takes from
/// the factory's list: the first HTTP or SOCKS 5 proxy (an FTP caching proxy
/// fits neither); none when the list has nothing else. (With only an FTP
/// proxy on the list Qt fails the request with "No suitable proxy found";
/// here it goes direct.)
fn first_usable(list: Vec<Entry>) -> Option<Proxy> {
    list.into_iter().find_map(|entry| match entry {
        Entry::Use(proxy) => Some(proxy),
        Entry::FtpCaching(_) => None,
    })
}

/// `QGlobalNetworkProxy::proxyForQuery`'s first check: `localhost`,
/// `localhost.<anything>` and loopback addresses never use a proxy.
pub fn is_local(host: &str) -> bool {
    if host == "localhost" || host.starts_with("localhost.") {
        return true;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let bare = bare.split('%').next().unwrap_or(bare);
    bare.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// The system's proxy for `query`, as the original got it on this
/// operating system. `None` is a direct connection.
pub fn system_proxy(query: Query<'_>) -> Option<Proxy> {
    if is_local(query.host()) {
        return None;
    }
    #[cfg(windows)]
    {
        WindowsRules::from_registry().proxy_for(query)
    }
    #[cfg(target_os = "macos")]
    {
        MacRules::current().proxy_for(query)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        EnvRules::from_env(|name| std::env::var(name).ok()).proxy_for(query)
    }
}

/// The proxy for a URL given as text (`scheme://host[:port]/...`), for
/// callers that hold a URL string; `None` for anything that does not look
/// like one.
pub fn system_proxy_for_url(url: &str) -> Option<Proxy> {
    let (scheme, host, port) = split_url(url)?;
    system_proxy(Query::Url {
        scheme: &scheme,
        host: &host,
        port,
    })
}

/// Scheme, lower-case host and explicit port of a URL string.
pub fn split_url(url: &str) -> Option<(String, String, Option<u16>)> {
    let (scheme, host, port, _) = split_url_with_userinfo(url)?;
    Some((scheme, host, port))
}

/// [`split_url`] plus the URL's user name and password, percent-decoded
/// (`QUrl::userName(QUrl::FullyDecoded)`).
/// Scheme, host, port and (user, password) of a URL.
type UrlParts = (String, String, Option<u16>, (String, String));

fn split_url_with_userinfo(url: &str) -> Option<UrlParts> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let (userinfo, authority) = match authority.rsplit_once('@') {
        Some((userinfo, a)) => (Some(userinfo), a),
        None => (None, authority),
    };
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let (host, after) = inner.split_once(']')?;
        (host, after.strip_prefix(':'))
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    let port = match port {
        Some("") | None => None,
        Some(p) => Some(p.parse().ok()?),
    };
    let decode = |text: &str| {
        String::from_utf8_lossy(&crate::percent::from_percent_encoding(text.as_bytes()))
            .into_owned()
    };
    let credentials = match userinfo {
        Some(info) => match info.split_once(':') {
            Some((user, password)) => (decode(user), decode(password)),
            None => (decode(info), String::new()),
        },
        None => (String::new(), String::new()),
    };
    Some((
        scheme.to_ascii_lowercase(),
        host.to_lowercase(),
        port,
        credentials,
    ))
}

/// libproxy 0.5's environment configuration, as Qt on Linux uses it.
///
/// Facts from the oracle: the lower-case variable wins over the upper-case
/// one, even when it is set but empty (an empty proxy variable means no
/// proxy, an empty `no_proxy` no exceptions); `https` falls back to
/// `http_proxy` only when `https_proxy` is unset, a TCP connection uses
/// `http_proxy` only, `all_proxy` and `socks_proxy` are ignored; a proxy URL
/// must say `http://`, `socks://` or `socks5://` (a bare `host:port`,
/// `https://`, `socks4://` or `socks5h://` is no proxy) and its
/// `user:password@` is kept; `no_proxy` entries are taken exactly as written
/// (no trimming, case-sensitive names) and match the host or a domain under
/// it, `*` everything, `<local>` names without a dot, an address the same
/// address (`FD00::5` is `fd00::5`), `a.b.c.d/n` and IPv6 networks addresses
/// in them (abbreviated forms such as `10/8` match nothing), and `host:port`
/// only a URL naming that port.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvRules {
    http: Option<String>,
    https: Option<String>,
    ftp: Option<String>,
    no_proxy: Option<String>,
}

impl EnvRules {
    /// Reads the variables through `var` (`std::env::var` in the client,
    /// a map in tests). The upper-case name is read only when the
    /// lower-case one is not set at all.
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Self {
        let get = |lower: &str, upper: &str| var(lower).or_else(|| var(upper));
        EnvRules {
            http: get("http_proxy", "HTTP_PROXY"),
            https: get("https_proxy", "HTTPS_PROXY"),
            ftp: get("ftp_proxy", "FTP_PROXY"),
            no_proxy: get("no_proxy", "NO_PROXY"),
        }
    }

    /// The proxy for `query`, loopback included (the caller checks
    /// [`is_local`] first, as [`system_proxy`] does).
    pub fn proxy_for(&self, query: Query<'_>) -> Option<Proxy> {
        let setting = match query {
            Query::Url {
                scheme: "https", ..
            } => self.https.as_ref().or(self.http.as_ref()),
            Query::Url { scheme: "ftp", .. } => self.ftp.as_ref().or(self.http.as_ref()),
            _ => self.http.as_ref(),
        }?;
        if let Some(list) = &self.no_proxy {
            if list
                .split(',')
                .any(|entry| no_proxy_matches(entry, query.host(), query.port()))
            {
                return None;
            }
        }
        parse_env_proxy(setting)
    }
}

fn parse_env_proxy(setting: &str) -> Option<Proxy> {
    let (scheme, host, port, (user, password)) = split_url_with_userinfo(setting)?;
    let kind = match scheme.as_str() {
        "http" => ProxyKind::Http,
        "socks" | "socks5" => ProxyKind::Socks5,
        _ => return None,
    };
    if host.is_empty() {
        return None;
    }
    Some(Proxy {
        kind,
        host,
        port: port.unwrap_or(0),
        user,
        password,
    })
}

/// One `no_proxy` entry against a host (and the URL's explicit port).
fn no_proxy_matches(entry: &str, host: &str, port: Option<u16>) -> bool {
    if entry.is_empty() {
        return false;
    }
    if entry == "*" {
        return true;
    }
    if entry == "<local>" {
        return !host.contains('.') && !host.contains(':');
    }
    if let Some((network, bits)) = entry.split_once('/') {
        return in_network(host, network, bits);
    }
    if let Ok(address) = entry.parse::<IpAddr>() {
        return host.parse::<IpAddr>() == Ok(address);
    }
    // host:port
    let (name, wanted_port) = match entry.rsplit_once(':') {
        Some((name, p)) => match p.parse::<u16>() {
            Ok(p) => (name, Some(p)),
            Err(_) => (entry, None),
        },
        None => (entry, None),
    };
    if wanted_port.is_some_and(|p| Some(p) != port) {
        return false;
    }
    let name = name.strip_prefix('*').unwrap_or(name);
    match name.strip_prefix('.') {
        Some(domain) => host == domain || host.ends_with(name),
        None => host == name || host.ends_with(&format!(".{name}")),
    }
}

/// libproxy's `a.b.c.d/n`: both sides full addresses.
fn in_network(host: &str, network: &str, bits: &str) -> bool {
    let (Ok(host), Ok(network), Ok(bits)) = (
        host.parse::<IpAddr>(),
        network.parse::<IpAddr>(),
        bits.parse::<u32>(),
    ) else {
        return false;
    };
    let limit = if network.is_ipv4() { 32 } else { 128 };
    bits <= limit && is_in_subnet(host, network, bits)
}

/// `QHostAddress::isInSubnet`: same protocol and the first `bits` bits
/// equal (more bits than the address has count as all of them).
fn is_in_subnet(address: IpAddr, subnet: IpAddr, bits: u32) -> bool {
    match (address, subnet) {
        (IpAddr::V4(a), IpAddr::V4(n)) => {
            let bits = bits.min(32);
            let mask = u32::MAX.checked_shl(32 - bits).unwrap_or(0);
            u32::from(a) & mask == u32::from(n) & mask
        }
        (IpAddr::V6(a), IpAddr::V6(n)) => {
            let bits = bits.min(128);
            let mask = u128::MAX.checked_shl(128 - bits).unwrap_or(0);
            u128::from(a) & mask == u128::from(n) & mask
        }
        _ => false,
    }
}

/// `QString::toUInt(&ok)` in base 10 (surrounding C whitespace and a `+`
/// allowed).
fn to_uint(text: &str) -> Option<u32> {
    crate::to_long_long(text).and_then(|v| u32::try_from(v).ok())
}

/// `QHostAddress::parseSubnet`: `a.b.c.d/n`, the shortened IPv4 forms
/// (`169.254/16`, `10/8`, `192.168`, `10.`: the prefix is 8 bits per part
/// when not given), an IPv4 netmask (`10.0.0.0/255.0.0.0`) and
/// `<ipv6>/n`. `None` where Qt's answer is invalid.
pub fn parse_subnet(subnet: &str) -> Option<(IpAddr, u32)> {
    if subnet.is_empty() {
        return None;
    }
    let (net, mask_text) = match subnet.find('/') {
        Some(slash) => (&subnet[..slash], Some(&subnet[slash + 1..])),
        None => (subnet, None),
    };
    let is_ipv6 = net.contains(':');
    let mut netmask: Option<u32> = None;
    if let Some(mask_text) = mask_text {
        if !is_ipv6 && mask_text.contains('.') {
            let IpAddr::V4(mask) = HostAddress::parse(mask_text)?.ip() else {
                return None;
            };
            let mask = u32::from(mask);
            let ones = mask.leading_ones();
            if mask.checked_shl(ones).unwrap_or(0) != 0 {
                return None;
            }
            netmask = Some(ones);
        } else {
            netmask = Some(to_uint(mask_text)?);
        }
    }
    if is_ipv6 {
        let bits = netmask.unwrap_or(128);
        if bits > 128 {
            return None;
        }
        let address = HostAddress::parse(net)?.ip();
        let IpAddr::V6(v6) = address else {
            return Some((address, bits));
        };
        let mask = u128::MAX.checked_shl(128 - bits).unwrap_or(0);
        return Some((IpAddr::V6((u128::from(v6) & mask).into()), bits));
    }
    if netmask.is_some_and(|bits| bits > 32) {
        return None;
    }
    let mut parts: Vec<&str> = net.split('.').collect();
    if parts.len() > 4 {
        return None;
    }
    if parts.last() == Some(&"") {
        parts.pop();
    }
    let mut address: u32 = 0;
    for part in &parts {
        let byte = to_uint(part).filter(|b| *b <= 255)?;
        address = (address << 8) + byte;
    }
    address = address
        .checked_shl(8 * (4 - parts.len() as u32))
        .unwrap_or(address);
    let bits = match netmask {
        None => 8 * parts.len() as u32,
        Some(0) => {
            address = 0;
            0
        }
        Some(bits) => {
            address &= u32::MAX.checked_shl(32 - bits).unwrap_or(0);
            bits
        }
    };
    Some((IpAddr::V4(address.into()), bits))
}

/// Qt's wildcard bypass match (`QRegularExpression::fromWildcard`,
/// case-insensitive) as qnetworkproxy_win.cpp and qnetworkproxy_mac.cpp use
/// it: `*` any run of characters, `?` one, the whole host.
fn wildcard_matches(pattern: &str, host: &str) -> bool {
    fn go(p: &[char], h: &[char]) -> bool {
        match p.split_first() {
            None => h.is_empty(),
            Some(('*', rest)) => (0..=h.len()).any(|i| go(rest, &h[i..])),
            Some(('?', rest)) => !h.is_empty() && go(rest, &h[1..]),
            Some((c, rest)) => {
                h.first()
                    .is_some_and(|x| x.to_lowercase().eq(c.to_lowercase()))
                    && go(rest, &h[1..])
            }
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let h: Vec<char> = host.chars().collect();
    go(&p, &h)
}

/// One bypass entry of Windows or macOS against a host: for an address host,
/// in the entry's subnet ([`parse_subnet`]); otherwise (and when it is not
/// in it) the wildcard match on the host text.
fn bypassed_by(entry: &str, host: &str, address: Option<IpAddr>) -> bool {
    if let Some(address) = address {
        if parse_subnet(entry).is_some_and(|(net, bits)| is_in_subnet(address, net, bits)) {
            return true;
        }
    }
    wildcard_matches(entry, host)
}

/// The host as `QHostAddress::setAddress` reads it, if it is an address.
fn host_address(host: &str) -> Option<IpAddr> {
    HostAddress::parse(host).map(|a| a.ip())
}

/// The addresses and prefix lengths of this machine's network interfaces
/// (`QNetworkInterface::allInterfaces()`), for `<local>` on Windows.
#[cfg(windows)]
fn local_subnets() -> Vec<(IpAddr, u32)> {
    let Ok(interfaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    interfaces
        .into_iter()
        .map(|interface| match interface.addr {
            if_addrs::IfAddr::V4(v4) => (IpAddr::V4(v4.ip), u32::from(v4.netmask).leading_ones()),
            if_addrs::IfAddr::V6(v6) => (IpAddr::V6(v6.ip), u128::from(v6.netmask).leading_ones()),
        })
        .collect()
}

/// The user's static Internet Options proxy on Windows: `ProxyEnable`,
/// `ProxyServer` and `ProxyOverride` under
/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings`, read
/// as qnetworkproxy_win.cpp reads WinHTTP's copy of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowsRules {
    /// `ProxyEnable` is 1.
    pub enabled: bool,
    /// `ProxyServer`: `host:port`, or `http=host:port;https=host:port;socks=host:port`.
    pub server: String,
    /// `ProxyOverride`: entries separated by `;` (or white space).
    pub bypass: String,
}

impl WindowsRules {
    /// The current user's settings, or none when they cannot be read.
    #[cfg(windows)]
    pub fn from_registry() -> Self {
        use winreg::enums::HKEY_CURRENT_USER;
        let Ok(key) = winreg::RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings")
        else {
            return Self::default();
        };
        WindowsRules {
            enabled: key.get_value::<u32, _>("ProxyEnable").unwrap_or(0) != 0,
            server: key.get_value("ProxyServer").unwrap_or_default(),
            bypass: key.get_value("ProxyOverride").unwrap_or_default(),
        }
    }

    /// The proxy for `query` (loopback is the caller's, see [`system_proxy`]).
    /// `<local>` takes this machine's interfaces on Windows, none elsewhere.
    pub fn proxy_for(&self, query: Query<'_>) -> Option<Proxy> {
        #[cfg(windows)]
        let interfaces = local_subnets;
        #[cfg(not(windows))]
        let interfaces = Vec::new;
        self.proxy_for_with(query, interfaces)
    }

    /// [`Self::proxy_for`] with the interfaces' addresses and prefix lengths
    /// given (read only when a `<local>` entry meets an address host).
    pub fn proxy_for_with(
        &self,
        query: Query<'_>,
        interfaces: impl FnOnce() -> Vec<(IpAddr, u32)>,
    ) -> Option<Proxy> {
        if !self.enabled || self.server.trim().is_empty() {
            return None;
        }
        if self.is_bypassed(query.host(), interfaces) {
            return None;
        }
        first_usable(parse_server_list(query, &self.server))
    }

    /// qnetworkproxy_win.cpp `isBypassed`.
    fn is_bypassed(&self, host: &str, interfaces: impl FnOnce() -> Vec<(IpAddr, u32)>) -> bool {
        if host.is_empty() {
            return false;
        }
        let simple = !host.contains('.') && !host.contains(':');
        let address = host_address(host);
        if address.is_some_and(|a| a.is_loopback()) {
            return true;
        }
        let mut interfaces = Some(interfaces);
        let mut subnets: Vec<(IpAddr, u32)> = Vec::new();
        for entry in split_space_semicolon(&self.bypass) {
            if entry == "<local>" {
                if simple {
                    return true;
                }
                if let Some(address) = address {
                    if let Some(read) = interfaces.take() {
                        subnets = read();
                    }
                    if subnets
                        .iter()
                        .any(|(net, bits)| is_in_subnet(address, *net, *bits))
                    {
                        return true;
                    }
                }
            }
            if bypassed_by(entry, host, address) {
                return true;
            }
        }
        false
    }
}

/// qnetworkproxy_win.cpp `splitSpaceSemicolon`.
fn split_space_semicolon(text: &str) -> impl Iterator<Item = &str> {
    text.split([';', ' ']).filter(|e| !e.is_empty())
}

/// qnetworkproxy_win.cpp `parseServerList`: every entry in order
/// (`[tag=][scheme://]host[:port]`; a scheme it does not know drops the
/// entry, so does a bad port), except that a URL request whose scheme has a
/// tagged entry gets only that one. A socket keeps only proxies that can
/// tunnel; duplicates (same host and port) are dropped, an HTTP proxy
/// winning over an FTP one.
fn parse_server_list(query: Query<'_>, server: &str) -> Vec<Entry> {
    let required_tag = query.protocol_tag();
    let mut result: Vec<Entry> = Vec::new();
    let mut tagged: Vec<(String, Entry)> = Vec::new();
    for entry in split_space_semicolon(server) {
        let mut start = 0;
        let mut scheme = "";
        let mut tag = "";
        if let Some(eq) = entry.find('=') {
            scheme = &entry[..eq];
            tag = scheme;
            start = eq + 1;
        }
        if let Some(pos) = entry[start..].find("://") {
            scheme = &entry[start..start + pos];
            start += pos + 3;
        }
        let (mut kind, mut port, mut ftp) = (ProxyKind::Http, 8080u16, false);
        match scheme {
            "" | "http" | "https" => {}
            "socks" | "socks5" => (kind, port) = (ProxyKind::Socks5, 1080),
            "ftp" => (ftp, port) = (true, 2121),
            _ => continue,
        }
        let end = match entry[start..].find(':') {
            Some(pos) => {
                let Some(value) = to_uint(&entry[start + pos + 1..]).filter(|v| *v <= 65535) else {
                    continue;
                };
                port = value as u16;
                start + pos
            }
            None => entry.len(),
        };
        let host = entry[start..end].to_lowercase();
        if host.is_empty() {
            continue;
        }
        let proxy = Proxy::new(kind, host, port);
        let item = if ftp {
            Entry::FtpCaching(proxy)
        } else {
            Entry::Use(proxy)
        };
        result.push(item.clone());
        if !tag.is_empty() {
            tagged.retain(|(t, _)| t != tag);
            tagged.push((tag.to_string(), item));
        }
    }
    if !required_tag.is_empty() {
        if let Some((_, item)) = tagged.into_iter().find(|(t, _)| t == required_tag) {
            return vec![item];
        }
    }
    if matches!(query, Query::Tcp { .. }) {
        result.retain(|e| matches!(e, Entry::Use(_)));
    }
    let mut unique: Vec<Entry> = Vec::new();
    for item in result {
        let (Entry::Use(p) | Entry::FtpCaching(p)) = &item;
        let same = unique.iter_mut().find(|u| {
            let (Entry::Use(q) | Entry::FtpCaching(q)) = &**u;
            q.host == p.host && q.port == p.port
        });
        match same {
            Some(existing) => {
                if matches!(&item, Entry::Use(p) if p.kind == ProxyKind::Http) {
                    *existing = item;
                }
            }
            None => unique.push(item),
        }
    }
    unique
}

/// The network service's proxies on macOS, as `scutil --proxy` prints the
/// dictionary `SCDynamicStoreCopyProxies` returns. Only the root
/// dictionary's keys count (the per-interface copies under `__SCOPED__` are
/// not what Qt reads).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MacRules {
    http: Option<Proxy>,
    https: Option<Proxy>,
    socks: Option<Proxy>,
    exceptions: Vec<String>,
    exclude_simple: bool,
}

/// How long [`MacRules::current`] keeps an answer before reading again.
#[cfg(target_os = "macos")]
const MAC_RULES_FRESH: std::time::Duration = std::time::Duration::from_secs(5);

impl MacRules {
    /// The settings now, read at most every five seconds: a request never
    /// waits for `scutil` except the first one, and that one at most two
    /// seconds. When the copy is older, it is still used while a background
    /// thread reads a new one.
    #[cfg(target_os = "macos")]
    pub fn current() -> Self {
        use std::sync::{Mutex, OnceLock};
        use std::time::Instant;
        struct Cache {
            rules: Option<(Instant, MacRules)>,
            refreshing: bool,
        }
        static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| {
            Mutex::new(Cache {
                rules: None,
                refreshing: false,
            })
        });
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        match &guard.rules {
            Some((at, rules)) => {
                let rules = rules.clone();
                if at.elapsed() >= MAC_RULES_FRESH && !guard.refreshing {
                    guard.refreshing = true;
                    let spawned = std::thread::Builder::new()
                        .name("scutil-proxy".into())
                        .spawn(move || {
                            let fresh = MacRules::from_scutil();
                            let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
                            guard.rules = Some((Instant::now(), fresh));
                            guard.refreshing = false;
                        });
                    if spawned.is_err() {
                        guard.refreshing = false;
                    }
                }
                rules
            }
            None => {
                drop(guard);
                let fresh = MacRules::from_scutil();
                let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
                guard.rules = Some((Instant::now(), fresh.clone()));
                fresh
            }
        }
    }

    /// Runs `scutil --proxy` (killed after two seconds); no proxy when it
    /// cannot be run.
    #[cfg(target_os = "macos")]
    pub fn from_scutil() -> Self {
        use std::io::Read;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};
        let Ok(mut child) = Command::new("/usr/sbin/scutil")
            .arg("--proxy")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .spawn()
        else {
            return Self::default();
        };
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if started.elapsed() < Duration::from_secs(2) => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Self::default();
                }
            }
        }
        let mut text = String::new();
        if let Some(mut out) = child.stdout.take() {
            let _ = out.read_to_string(&mut text);
        }
        Self::parse(&text)
    }

    /// Reads `scutil --proxy` output: the root dictionary's keys and its
    /// `ExceptionsList` array.
    pub fn parse(text: &str) -> Self {
        let mut values = std::collections::HashMap::new();
        let mut exceptions = Vec::new();
        // Nesting: 1 inside the root dictionary.
        let mut depth = 0usize;
        let mut in_exceptions = false;
        for line in text.lines() {
            let line = line.trim();
            if line == "}" {
                depth = depth.saturating_sub(1);
                if depth < 2 {
                    in_exceptions = false;
                }
                continue;
            }
            let opens = line.ends_with('{');
            if let Some((key, value)) = line.split_once(" : ") {
                let key = key.trim();
                if depth == 1 && !opens {
                    values.insert(key.to_string(), value.trim().to_string());
                } else if depth == 2 && in_exceptions && !opens {
                    exceptions.push(value.trim().to_string());
                }
                if depth == 1 && opens && key == "ExceptionsList" {
                    in_exceptions = true;
                }
            }
            if opens {
                depth += 1;
            }
        }
        // proxyFromDictionary: Enable, Proxy and Port all present, Enable
        // not 0.
        let proxy = |prefix: &str, kind: ProxyKind| {
            let enabled = values.get(&format!("{prefix}Enable"))?;
            let host = values.get(&format!("{prefix}Proxy"))?.to_lowercase();
            let port = values.get(&format!("{prefix}Port"))?;
            if enabled.parse::<i64>().map_or(true, |v| v == 0) {
                return None;
            }
            let port = port.parse::<i64>().map_or(0, |p| p as u16);
            Some(Proxy::new(kind, host, port))
        };
        MacRules {
            http: proxy("HTTP", ProxyKind::Http),
            https: proxy("HTTPS", ProxyKind::Http),
            socks: proxy("SOCKS", ProxyKind::Socks5),
            exceptions,
            exclude_simple: values
                .get("ExcludeSimpleHostnames")
                .and_then(|v| v.parse::<i64>().ok())
                .is_some_and(|v| v != 0),
        }
    }

    /// The proxy for `query` (loopback is the caller's, see [`system_proxy`]):
    /// qnetworkproxy_mac.cpp's list (the scheme's own proxy, then SOCKS, then
    /// the HTTPS proxy for anything but `https`), first entry.
    pub fn proxy_for(&self, query: Query<'_>) -> Option<Proxy> {
        let host = query.host();
        if host.is_empty() {
            return None;
        }
        if self.exclude_simple && !host.contains('.') && !host.contains(':') {
            return None;
        }
        let address = host_address(host);
        if self
            .exceptions
            .iter()
            .any(|e| bypassed_by(e, host, address))
        {
            return None;
        }
        let tag = query.protocol_tag().to_lowercase();
        let specific = match tag.as_str() {
            "http" => self.http.clone(),
            "https" => self.https.clone(),
            _ => None,
        };
        let mut list: Vec<Proxy> = specific.iter().cloned().collect();
        list.extend(self.socks.clone());
        if tag != "https" {
            if let Some(https) = &self.https {
                if Some(https) != specific.as_ref() {
                    list.push(https.clone());
                }
            }
        }
        list.into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url<'a>(scheme: &'a str, host: &'a str) -> Query<'a> {
        Query::Url {
            scheme,
            host,
            port: None,
        }
    }

    #[test]
    fn loopback_never_uses_a_proxy() {
        for host in [
            "localhost",
            "localhost.localdomain",
            "127.0.0.1",
            "127.9.9.9",
            "::1",
            "[::1]",
        ] {
            assert!(is_local(host), "{host}");
        }
        for host in ["localhostx", "10.0.0.1", "caspar"] {
            assert!(!is_local(host), "{host}");
        }
    }

    #[test]
    fn windows_server_lists() {
        let rules = WindowsRules {
            enabled: true,
            server: "http=web:3128;https=secure:3129;socks=sock".into(),
            bypass: "*.venue.lan;10.0.0.0/8;<local>".into(),
        };
        let p = |q| rules.proxy_for(q).map(|p| p.url());
        assert_eq!(
            p(url("http", "example.com")),
            Some("http://web:3128".into())
        );
        assert_eq!(
            p(url("https", "example.com")),
            Some("http://secure:3129".into())
        );
        // No ftp entry: Qt's whole list, whose first entry is web:3128.
        assert_eq!(p(url("ftp", "example.com")), Some("http://web:3128".into()));
        assert_eq!(p(url("http", "Graphics.Venue.LAN")), None);
        assert_eq!(p(url("http", "10.1.2.3")), None);
        assert_eq!(p(url("http", "caspar-server")), None);
        let single = WindowsRules {
            enabled: true,
            server: "proxy.corp".into(),
            bypass: String::new(),
        };
        assert_eq!(
            single
                .proxy_for(url("https", "github.com"))
                .map(|p| p.url()),
            Some("http://proxy.corp:8080".into())
        );
        let off = WindowsRules {
            enabled: false,
            ..single
        };
        assert_eq!(off.proxy_for(url("https", "github.com")), None);
    }

    #[test]
    fn mac_scutil_output() {
        let rules = MacRules::parse(
            "<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n    1 : 169.254/16\n    2 : 192.168.0.0/16\n  }\n  ExcludeSimpleHostnames : 1\n  FTPPassive : 1\n  HTTPEnable : 1\n  HTTPPort : 3128\n  HTTPProxy : Proxy.Lan\n  HTTPSEnable : 0\n  HTTPSPort : 3129\n  HTTPSProxy : secure.lan\n}\n",
        );
        let p = |q| rules.proxy_for(q).map(|p| p.url());
        assert_eq!(
            p(url("http", "example.com")),
            Some("http://proxy.lan:3128".into())
        );
        assert_eq!(p(url("https", "example.com")), None);
        assert_eq!(p(url("http", "studio.local")), None);
        assert_eq!(p(url("http", "192.168.4.4")), None);
        assert_eq!(p(url("http", "caspar")), None);
    }

    // Review of PR 297: Qt's own rules for the Windows and macOS lists.
    #[test]
    fn windows_server_list_keeps_every_entry_like_qt() {
        let only_http = WindowsRules {
            enabled: true,
            server: "http=proxy.corp:8080".into(),
            bypass: String::new(),
        };
        let none = Vec::new;
        // https has no tagged entry: the whole list, so CONNECT through
        // the http one.
        assert_eq!(
            only_http
                .proxy_for_with(url("https", "github.com"), none)
                .map(|p| p.url()),
            Some("http://proxy.corp:8080".into())
        );
        // A socket takes the first entry that can tunnel.
        let mixed = WindowsRules {
            enabled: true,
            server: "ftp=f:21 socks=s https://h".into(),
            bypass: String::new(),
        };
        assert_eq!(
            mixed
                .proxy_for_with(
                    Query::Tcp {
                        host: "srv",
                        port: 5250
                    },
                    none
                )
                .map(|p| p.url()),
            Some("socks5://s:1080".into())
        );
        // A URL whose tag is ftp gets only the ftp proxy, which no HTTP
        // request can use.
        assert_eq!(mixed.proxy_for_with(url("ftp", "x.org"), none), None);
        // Unknown schemes and bad ports drop the entry.
        let odd = WindowsRules {
            enabled: true,
            server: "gopher=g:70;http=p:99999;q.corp:3128".into(),
            bypass: String::new(),
        };
        assert_eq!(
            odd.proxy_for_with(url("http", "x.org"), none)
                .map(|p| p.url()),
            Some("http://q.corp:3128".into())
        );
    }

    #[test]
    fn windows_local_bypasses_addresses_on_this_machine_s_subnets() {
        let rules = WindowsRules {
            enabled: true,
            server: "proxy.corp:8080".into(),
            bypass: "<local>".into(),
        };
        let interfaces = || {
            vec![
                ("192.168.10.7".parse().unwrap(), 24),
                ("fd00::7".parse().unwrap(), 64),
            ]
        };
        assert_eq!(
            rules.proxy_for_with(url("http", "192.168.10.20"), interfaces),
            None
        );
        assert_eq!(
            rules.proxy_for_with(url("http", "fd00::20"), interfaces),
            None
        );
        assert_eq!(
            rules.proxy_for_with(url("http", "caspar"), interfaces),
            None
        );
        assert!(rules
            .proxy_for_with(url("http", "192.168.11.20"), interfaces)
            .is_some());
        assert!(rules
            .proxy_for_with(url("http", "studio.lan"), interfaces)
            .is_some());
        // Exactly "<local>", as Qt compares it.
        let upper = WindowsRules {
            bypass: "<LOCAL>".into(),
            ..rules
        };
        assert!(upper
            .proxy_for_with(url("http", "caspar"), interfaces)
            .is_some());
    }

    #[test]
    fn abbreviated_subnets_parse_like_qhostaddress() {
        let net = |text: &str| parse_subnet(text).map(|(a, b)| format!("{a}/{b}"));
        assert_eq!(net("169.254/16").as_deref(), Some("169.254.0.0/16"));
        assert_eq!(net("10/8").as_deref(), Some("10.0.0.0/8"));
        assert_eq!(net("192.168").as_deref(), Some("192.168.0.0/16"));
        assert_eq!(net("192.168.").as_deref(), Some("192.168.0.0/16"));
        assert_eq!(net("10.0.0.0/255.0.0.0").as_deref(), Some("10.0.0.0/8"));
        assert_eq!(net("10.1.2.3/255.0.255.0"), None);
        assert_eq!(net("10.1.2.3/33"), None);
        assert_eq!(net("10.1.2.3/0").as_deref(), Some("0.0.0.0/0"));
        assert_eq!(net("fd00::1/8").as_deref(), Some("fd00::/8"));
        assert_eq!(net("fd00::1").as_deref(), Some("fd00::1/128"));
        assert_eq!(net("*.local"), None);
        assert_eq!(net("1.2.3.4.5"), None);
        let windows = WindowsRules {
            enabled: true,
            server: "p:1".into(),
            bypass: "10/8 192.168".into(),
        };
        assert_eq!(
            windows.proxy_for_with(url("http", "10.9.8.7"), Vec::new),
            None
        );
        assert_eq!(
            windows.proxy_for_with(url("http", "192.168.4.4"), Vec::new),
            None
        );
        assert!(windows
            .proxy_for_with(url("http", "11.0.0.1"), Vec::new)
            .is_some());
    }

    #[test]
    fn mac_reads_only_the_root_dictionary_and_qt_s_list_order() {
        let text = "<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n    1 : 169.254/16\n  }\n  HTTPEnable : 1\n  HTTPPort : 3128\n  HTTPProxy : proxy.corp\n  HTTPSEnable : 1\n  HTTPSPort : 3129\n  HTTPSProxy : secure.corp\n  __SCOPED__ : <dictionary> {\n    en0 : <dictionary> {\n      ExceptionsList : <array> {\n        0 : *.corp\n      }\n      HTTPEnable : 1\n      HTTPPort : 3128\n      HTTPProxy : proxy.corp\n    }\n    en7 : <dictionary> {\n      HTTPEnable : 0\n      HTTPSEnable : 0\n    }\n  }\n}\n";
        let rules = MacRules::parse(text);
        let p = |q| rules.proxy_for(q).map(|p| p.url());
        assert_eq!(
            p(url("http", "example.com")),
            Some("http://proxy.corp:3128".into())
        );
        assert_eq!(
            p(url("https", "example.com")),
            Some("http://secure.corp:3129".into())
        );
        // en0's *.corp is not the root's list.
        assert_eq!(
            p(url("http", "web.corp")),
            Some("http://proxy.corp:3128".into())
        );
        // Link-local through the default 169.254/16.
        assert_eq!(p(url("http", "169.254.12.5")), None);
        // A socket: SOCKS first (none here), then the HTTPS proxy.
        assert_eq!(
            p(Query::Tcp {
                host: "srv",
                port: 5250
            }),
            Some("http://secure.corp:3129".into())
        );
        // An http URL without an HTTP proxy falls back to the HTTPS one.
        let https_only = MacRules::parse(
            "<dictionary> {\n  HTTPSEnable : 1\n  HTTPSPort : 3129\n  HTTPSProxy : secure.corp\n}\n",
        );
        assert_eq!(
            https_only
                .proxy_for(url("http", "example.com"))
                .map(|p| p.url()),
            Some("http://secure.corp:3129".into())
        );
        // No port key: Qt's proxyFromDictionary takes the proxy as off.
        let no_port = MacRules::parse("<dictionary> {\n  HTTPEnable : 1\n  HTTPProxy : p\n}\n");
        assert_eq!(no_port.proxy_for(url("http", "example.com")), None);
    }

    #[test]
    fn proxy_urls_carry_credentials() {
        let mut proxy = Proxy::new(ProxyKind::Http, "squid.corp", 3128);
        assert_eq!(proxy.url(), "http://squid.corp:3128");
        assert_eq!(proxy.basic_authorization(), None);
        proxy.user = "al@ice".into();
        proxy.password = "s:cret".into();
        assert_eq!(proxy.url(), "http://al%40ice:s%3Acret@squid.corp:3128");
        assert_eq!(
            proxy.basic_authorization().as_deref(),
            Some("Basic YWxAaWNlOnM6Y3JldA==")
        );
    }

    #[test]
    fn split_url_reads_scheme_host_and_port() {
        assert_eq!(
            split_url("HTTP://User:pw@Example.COM:8080/x?y#z"),
            Some(("http".into(), "example.com".into(), Some(8080)))
        );
        assert_eq!(
            split_url("http://[2001:DB8::1]:81/"),
            Some(("http".into(), "2001:db8::1".into(), Some(81)))
        );
        assert_eq!(
            split_url("https://h/"),
            Some(("https".into(), "h".into(), None))
        );
        assert_eq!(split_url("no url"), None);
    }
}
