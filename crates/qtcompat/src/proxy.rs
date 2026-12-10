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
}

impl Proxy {
    /// `http://host:port` or `socks5://host:port`, for clients that take a
    /// proxy URL (reqwest).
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
        format!("{scheme}://{host}:{}", self.port)
    }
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
        MacRules::from_scutil().proxy_for(query)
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
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map_or(authority, |(_, a)| a);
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
    Some((scheme.to_ascii_lowercase(), host.to_lowercase(), port))
}

/// libproxy 0.5's environment configuration, as Qt on Linux uses it.
///
/// Facts from the oracle: the lower-case variable wins over the upper-case
/// one; `https` falls back to `http_proxy`, a TCP connection uses
/// `http_proxy` only, `all_proxy` and `socks_proxy` are ignored; a proxy URL
/// must say `http://` or `socks5://` (a bare `host:port`, `https://` or
/// `socks5h://` is no proxy); `no_proxy` entries are taken exactly as
/// written (no trimming, case-sensitive) and match the host or a domain
/// under it, `*` everything, `<local>` names without a dot, `a.b.c.d/n` and
/// IPv6 networks addresses in them, and `host:port` only a URL naming that
/// port.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvRules {
    http: Option<String>,
    https: Option<String>,
    ftp: Option<String>,
    no_proxy: Option<String>,
}

impl EnvRules {
    /// Reads the variables through `var` (`std::env::var` in the client,
    /// a map in tests). An empty variable counts as unset.
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Self {
        let get = |lower: &str, upper: &str| {
            var(lower)
                .filter(|v| !v.is_empty())
                .or_else(|| var(upper).filter(|v| !v.is_empty()))
        };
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
    let (scheme, host, port) = split_url(setting)?;
    let kind = match scheme.as_str() {
        "http" => ProxyKind::Http,
        "socks5" => ProxyKind::Socks5,
        _ => return None,
    };
    if host.is_empty() {
        return None;
    }
    Some(Proxy {
        kind,
        host,
        port: port.unwrap_or(0),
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
    if entry.parse::<IpAddr>().is_ok() {
        return entry == host;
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

fn in_network(host: &str, network: &str, bits: &str) -> bool {
    let (Ok(host), Ok(network), Ok(bits)) = (
        host.parse::<IpAddr>(),
        network.parse::<IpAddr>(),
        bits.parse::<u32>(),
    ) else {
        return false;
    };
    match (host, network) {
        (IpAddr::V4(h), IpAddr::V4(n)) if bits <= 32 => {
            let mask = if bits == 0 {
                0
            } else {
                u32::MAX << (32 - bits)
            };
            u32::from(h) & mask == u32::from(n) & mask
        }
        (IpAddr::V6(h), IpAddr::V6(n)) if bits <= 128 => {
            let mask = if bits == 0 {
                0
            } else {
                u128::MAX << (128 - bits)
            };
            u128::from(h) & mask == u128::from(n) & mask
        }
        _ => false,
    }
}

/// Qt's wildcard bypass match (`QRegularExpression::wildcardToRegularExpression`,
/// case-insensitive) as qnetworkproxy_win.cpp and qnetworkproxy_darwin.mm use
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

/// A bypass entry of Windows or macOS: an address network (`a.b.c.d/n`),
/// else a wildcard on the host name.
fn bypassed_by(entry: &str, host: &str) -> bool {
    if let Some((network, bits)) = entry.split_once('/') {
        if network.parse::<IpAddr>().is_ok() {
            return in_network(host, network, bits);
        }
    }
    wildcard_matches(entry, host)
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
    pub fn proxy_for(&self, query: Query<'_>) -> Option<Proxy> {
        if !self.enabled || self.server.trim().is_empty() {
            return None;
        }
        let host = query.host();
        let bypassed = self
            .bypass
            .split([';', ' ', '\t', '\r', '\n'])
            .filter(|e| !e.is_empty())
            .any(|entry| {
                if entry.eq_ignore_ascii_case("<local>") {
                    !host.contains('.') && !host.contains(':')
                } else {
                    bypassed_by(entry, host)
                }
            });
        if bypassed {
            return None;
        }
        // qnetworkproxy_win.cpp parseServerList: "tag=host:port" entries
        // for one scheme, an untagged entry for every scheme.
        let wanted = match query {
            Query::Url { scheme, .. } => scheme,
            Query::Tcp { .. } => "",
        };
        let mut untagged = None;
        let mut tagged = None;
        let mut socks = None;
        for entry in self.server.split([';', ' ']).filter(|e| !e.is_empty()) {
            match entry.split_once('=') {
                Some((tag, server)) => {
                    let tag = tag.to_ascii_lowercase();
                    if tag == "socks" {
                        socks = socks.or_else(|| windows_server(server, ProxyKind::Socks5));
                    } else if !wanted.is_empty() && tag == wanted {
                        tagged = tagged.or_else(|| windows_server(server, ProxyKind::Http));
                    }
                }
                None => untagged = untagged.or_else(|| windows_server(entry, ProxyKind::Http)),
            }
        }
        tagged.or(untagged).or(socks)
    }
}

fn windows_server(server: &str, kind: ProxyKind) -> Option<Proxy> {
    let server = server.split_once("://").map_or(server, |(_, s)| s);
    let (host, port) = match server.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && !h.ends_with(':') => (h, p.parse().ok()?),
        _ => (
            server,
            match kind {
                ProxyKind::Http => 8080,
                ProxyKind::Socks5 => 1080,
            },
        ),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() {
        return None;
    }
    Some(Proxy {
        kind,
        host: host.to_lowercase(),
        port,
    })
}

/// The network service's proxies on macOS, as `scutil --proxy` prints the
/// dictionary `SCDynamicStoreCopyProxies` returns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MacRules {
    http: Option<Proxy>,
    https: Option<Proxy>,
    socks: Option<Proxy>,
    exceptions: Vec<String>,
    exclude_simple: bool,
}

impl MacRules {
    /// Runs `scutil --proxy`; no proxy when it cannot be run.
    #[cfg(target_os = "macos")]
    pub fn from_scutil() -> Self {
        std::process::Command::new("/usr/sbin/scutil")
            .arg("--proxy")
            .output()
            .ok()
            .map(|out| Self::parse(&String::from_utf8_lossy(&out.stdout)))
            .unwrap_or_default()
    }

    /// Reads `scutil --proxy` output.
    pub fn parse(text: &str) -> Self {
        let mut values = std::collections::HashMap::new();
        let mut exceptions = Vec::new();
        let mut in_exceptions = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with("ExceptionsList") {
                in_exceptions = true;
                continue;
            }
            if in_exceptions {
                if line == "}" {
                    in_exceptions = false;
                } else if let Some((_, value)) = line.split_once(" : ") {
                    exceptions.push(value.trim().to_string());
                }
                continue;
            }
            if let Some((key, value)) = line.split_once(" : ") {
                values.insert(key.trim().to_string(), value.trim().to_string());
            }
        }
        let proxy = |prefix: &str, kind: ProxyKind| {
            if values.get(&format!("{prefix}Enable")).map(String::as_str) != Some("1") {
                return None;
            }
            let host = values.get(&format!("{prefix}Proxy"))?.to_lowercase();
            let port = values
                .get(&format!("{prefix}Port"))
                .and_then(|p| p.parse().ok())
                .unwrap_or(0);
            (!host.is_empty()).then_some(Proxy { kind, host, port })
        };
        MacRules {
            http: proxy("HTTP", ProxyKind::Http),
            https: proxy("HTTPS", ProxyKind::Http),
            socks: proxy("SOCKS", ProxyKind::Socks5),
            exceptions,
            exclude_simple: values.get("ExcludeSimpleHostnames").map(String::as_str) == Some("1"),
        }
    }

    /// The proxy for `query` (loopback is the caller's, see [`system_proxy`]).
    pub fn proxy_for(&self, query: Query<'_>) -> Option<Proxy> {
        let host = query.host();
        if self.exclude_simple && !host.contains('.') && !host.contains(':') {
            return None;
        }
        if self.exceptions.iter().any(|e| bypassed_by(e, host)) {
            return None;
        }
        let first = match query {
            Query::Url { scheme: "http", .. } => self.http.clone(),
            Query::Url {
                scheme: "https", ..
            } => self.https.clone(),
            _ => None,
        };
        first.or_else(|| self.socks.clone())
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
        assert_eq!(
            p(url("ftp", "example.com")),
            Some("socks5://sock:1080".into())
        );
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
