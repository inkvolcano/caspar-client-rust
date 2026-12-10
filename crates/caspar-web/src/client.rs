//! The network half of `QNetworkAccessManager` as `HttpRequest` uses it:
//! keep-alive connections reused per host (at most six at a time, Qt's
//! channel count), TLS with the system's root certificates, redirects under
//! Qt 6's default `NoLessSafeRedirectPolicy` (at most 50), Basic
//! authentication as Qt's channels and credential cache do it (see
//! DIFFERENCES.md), gzip/deflate decoding, and the system proxy Qt 6 uses
//! by default (`qtcompat::proxy`: plain HTTP with the full URL as target,
//! HTTPS through `CONNECT`, or SOCKS 5). A request may carry
//! `QNetworkRequest::setTransferTimeout` ([`Client::execute_raw`]).

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Notify;

use crate::http::{self, Method, ResponseParser};
use qtcompat::proxy::{Proxy, ProxyKind, Query};
use qtcompat::url::{qurl, recode, QUrl};

/// `QHttpNetworkConnectionPrivate::defaultHttpChannelCount`.
const CHANNELS_PER_HOST: usize = 6;
/// `QNetworkRequest::maximumRedirectsAllowed()` default.
const MAX_REDIRECTS: u32 = 50;
/// `QNetworkAccessCache`'s `ExpiryTime`: an unused connection, and with it
/// what its channels learned about authentication, goes after 120 s.
const CONNECTION_CACHE_EXPIRY: Duration = Duration::from_secs(120);

/// What a finished reply carries to the log: Qt's `HttpStatusCodeAttribute`
/// (0 when there was no HTTP response) and `readAll()` as UTF-8.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// Status.
    pub status: i32,
    /// Body.
    pub body: String,
}

/// A finished reply as bytes, for callers that read `readAll()` themselves
/// rather than as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawReply {
    /// `HttpStatusCodeAttribute`: 0 when no HTTP response arrived.
    pub status: i32,
    /// `readAll()`, decompressed. Empty when the request failed.
    pub body: Vec<u8>,
    /// The transfer timeout ran out (Qt's `OperationCanceledError`).
    pub timed_out: bool,
}

/// What `QNetworkReplyHttpImplPrivate`'s transfer timer watches: when data
/// last came in, and the status of the last response head seen, which a
/// reply cancelled by the timer still reports.
struct Progress {
    last: Mutex<Instant>,
    status: AtomicI32,
}

impl Progress {
    fn new() -> Self {
        Progress {
            last: Mutex::new(Instant::now()),
            status: AtomicI32::new(0),
        }
    }

    /// `setupTransferTimeout` restarts the timer when data arrives.
    fn touch(&self) {
        *self.last.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now();
    }

    fn set_status(&self, status: i32) {
        self.status.store(status, Ordering::Relaxed);
    }

    fn status(&self) -> i32 {
        self.status.load(Ordering::Relaxed)
    }

    /// Resolves once `timeout` has passed with nothing coming in.
    async fn idle_for(&self, timeout: Duration) {
        loop {
            let deadline = *self.last.lock().unwrap_or_else(|p| p.into_inner()) + timeout;
            if Instant::now() >= deadline {
                return;
            }
            tokio::time::sleep_until(deadline.into()).await;
        }
    }
}

/// A channel taken by [`Client::acquire`]. Dropping it unreleased (the
/// request was cancelled, by its transfer timeout or by dropping the future)
/// frees the channel and closes its connection, as `QNetworkReply::abort`
/// does, so a cancelled request never holds one of the host's six.
struct Lease<'a> {
    client: &'a Client,
    key: &'a PoolKey,
    channel: usize,
    released: bool,
}

impl Lease<'_> {
    fn release(mut self, conn: Option<Connection>) {
        self.released = true;
        self.client.release(self.key, self.channel, conn);
    }
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        if !self.released {
            self.client.release(self.key, self.channel, None);
        }
    }
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

struct Connection {
    stream: Box<dyn Stream>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct PoolKey {
    tls: bool,
    host: String,
    port: u16,
    /// The proxy the connection goes through (`QHttpNetworkConnection` is
    /// cached per host and proxy).
    proxy: Option<Proxy>,
}

impl PoolKey {
    /// Plain HTTP to an HTTP proxy: the request names the whole URL.
    fn absolute_target(&self) -> bool {
        !self.tls
            && self
                .proxy
                .as_ref()
                .is_some_and(|p| p.kind == ProxyKind::Http)
    }
}

/// Picks the proxy for a request; [`qtcompat::proxy::system_proxy`] unless a
/// test sets another.
pub type ProxyPicker = Arc<dyn Fn(Query<'_>) -> Option<Proxy> + Send + Sync>;

/// `QAbstractSocket`'s `QT_CONNECT_TIMEOUT`: a try of an address that has
/// not answered after 30 s is given up, the last one included
/// (`_q_connectToNextAddress` starts the timer for every address).
pub const QT_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long QNAM waits before it starts the second address family's
/// channel (`QHttpNetworkConnectionPrivate::startNetworkLayerStateLookup`).
pub const QNAM_SECOND_FAMILY_DELAY: Duration = Duration::from_millis(300);

/// Connects to `host:port` as a `QNetworkAccessManager` channel does.
///
/// A name with addresses of one family goes to one socket, as
/// `QTcpSocket::connectToHost`: every address, then the whole list again
/// ([`qtcompat::socket::connect_order`]), each try given up after
/// `per_address`. A name with both IPv4 and IPv6 addresses gets one socket
/// per family (`_q_hostLookupFinished`, `startNetworkLayerStateLookup`): the
/// family of the first address starts at once, the other 300 ms later, and
/// whichever connects first is used.
pub async fn connect_in_order(
    host: &str,
    port: u16,
    per_address: Duration,
) -> std::io::Result<TcpStream> {
    let addresses: Vec<_> = tokio::net::lookup_host((host, port)).await?.collect();
    let (first, second) = qnam_families(&addresses);
    if second.is_empty() {
        return connect_list(&first, per_address).await;
    }
    let first = connect_list(&first, per_address);
    let second = async {
        tokio::time::sleep(QNAM_SECOND_FAMILY_DELAY).await;
        connect_list(&second, per_address).await
    };
    tokio::pin!(first);
    tokio::pin!(second);
    let (mut first_error, mut second_error) = (None, None);
    loop {
        tokio::select! {
            result = &mut first, if first_error.is_none() => match result {
                Ok(stream) => return Ok(stream),
                Err(error) => first_error = Some(error),
            },
            result = &mut second, if second_error.is_none() => match result {
                Ok(stream) => return Ok(stream),
                Err(error) => second_error = Some(error),
            },
        }
        if let (Some(error), Some(_)) = (&first_error, &second_error) {
            return Err(std::io::Error::new(error.kind(), error.to_string()));
        }
    }
}

/// The addresses QNAM's channels try: those of the first address's family,
/// and those of the other family (empty when the name has only one).
pub fn qnam_families(
    addresses: &[std::net::SocketAddr],
) -> (Vec<std::net::SocketAddr>, Vec<std::net::SocketAddr>) {
    let Some(first) = addresses.first() else {
        return (Vec::new(), Vec::new());
    };
    addresses
        .iter()
        .copied()
        .partition(|address| address.is_ipv6() == first.is_ipv6())
}

/// One socket's attempt: the list twice, each try at most `per_address`.
async fn connect_list(
    addresses: &[std::net::SocketAddr],
    per_address: Duration,
) -> std::io::Result<TcpStream> {
    let mut last = std::io::Error::new(std::io::ErrorKind::NotFound, "host not found");
    for address in qtcompat::socket::connect_order(addresses) {
        let result = match tokio::time::timeout(per_address, TcpStream::connect(address)).await {
            Ok(result) => result,
            Err(_) => Err(std::io::ErrorKind::TimedOut.into()),
        };
        match result {
            Ok(stream) => return Ok(stream),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// `QAuthenticatorPrivate::Phase`, as far as Basic authentication uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Start,
    Done,
}

/// The parts of `QAuthenticatorPrivate` that Basic authentication reads.
#[derive(Clone, Debug)]
struct AuthData {
    user: String,
    password: String,
    /// `method == Basic` (Digest, NTLM and Negotiate are not ported).
    basic: bool,
    /// Empty when the challenge named none (Qt's null QString).
    realm: String,
    phase: Phase,
}

/// `QAuthenticator`: null until something detaches it.
#[derive(Clone, Debug, Default)]
struct Authenticator(Option<AuthData>);

impl Authenticator {
    fn user(&self) -> &str {
        self.0.as_ref().map_or("", |d| d.user.as_str())
    }

    fn password(&self) -> &str {
        self.0.as_ref().map_or("", |d| d.password.as_str())
    }

    fn realm(&self) -> &str {
        self.0.as_ref().map_or("", |d| d.realm.as_str())
    }

    fn phase(&self) -> Phase {
        self.0.as_ref().map_or(Phase::Start, |d| d.phase)
    }

    fn is_basic(&self) -> bool {
        self.0.as_ref().is_some_and(|d| d.basic)
    }

    /// `QAuthenticator::detach`.
    fn detach(&mut self) -> &mut AuthData {
        match &mut self.0 {
            Some(d) => {
                if d.phase == Phase::Done {
                    d.phase = Phase::Start;
                }
            }
            None => {
                self.0 = Some(AuthData {
                    user: String::new(),
                    password: String::new(),
                    basic: false,
                    realm: String::new(),
                    phase: Phase::Start,
                })
            }
        }
        self.0.as_mut().unwrap()
    }

    fn data(&mut self) -> &mut AuthData {
        if self.0.is_none() {
            self.detach();
        }
        self.0.as_mut().unwrap()
    }

    /// `QAuthenticator::setUser`.
    fn set_user(&mut self, user: &str) {
        if self.0.is_none() || self.user() != user {
            self.detach().user = user.to_string();
        }
    }

    /// `QAuthenticator::setPassword`.
    fn set_password(&mut self, password: &str) {
        if self.0.is_none() || self.password() != password {
            self.detach().password = password.to_string();
        }
    }
}

/// One of the six channels of a `QHttpNetworkConnection`.
#[derive(Default)]
struct Channel {
    conn: Option<Connection>,
    busy: bool,
    authenticator: Authenticator,
    authentication_credentials_sent: bool,
}

/// A `QHttpNetworkConnection` as `QNetworkAccessManager` caches it: one per
/// scheme, host and port, dropped (with its sockets and the channels'
/// authenticators) 120 s after the last request on it finished.
struct HostConnection {
    channels: Vec<Channel>,
    in_use: usize,
    released: Instant,
}

impl HostConnection {
    fn new() -> Self {
        HostConnection {
            channels: (0..CHANNELS_PER_HOST).map(|_| Channel::default()).collect(),
            in_use: 0,
            released: Instant::now(),
        }
    }

    /// `QHttpNetworkConnectionPrivate::copyCredentials`.
    fn copy_credentials(&mut self, from: Option<usize>, user: &str, password: &str) {
        for (i, channel) in self.channels.iter_mut().enumerate() {
            if Some(i) == from {
                continue;
            }
            if channel.authenticator.user() != user {
                channel.authenticator.set_user(user);
            }
            if channel.authenticator.password() != password {
                channel.authenticator.set_password(password);
            }
        }
    }
}

/// `QNetworkAccessAuthenticationManager`'s key: the URL without password,
/// path and query, the user name, and the realm in place of the fragment.
#[derive(Clone, PartialEq, Eq, Hash)]
struct CredentialKey {
    origin: String,
    user: String,
    realm: String,
}

impl CredentialKey {
    fn new(url: &QUrl, user: &str, realm: &str) -> Self {
        CredentialKey {
            origin: url.to_string_with(
                qurl::REMOVE_USER_INFO
                    | qurl::REMOVE_PATH
                    | qurl::REMOVE_QUERY
                    | qurl::REMOVE_FRAGMENT
                    | recode::FULLY_ENCODED,
            ),
            user: key_user(user),
            realm: realm.to_string(),
        }
    }
}

/// `QUrl::setUserName(user)` as the key stores it: a user name in either
/// its pretty or its fully decoded form ends up the same.
fn key_user(user: &str) -> String {
    let chars: Vec<char> = user.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        match c {
            '%' if !(chars.get(i + 1).is_some_and(|c| c.is_ascii_hexdigit())
                && chars.get(i + 2).is_some_and(|c| c.is_ascii_hexdigit())) =>
            {
                out.push_str("%25")
            }
            ':' | '@' | '/' | '?' | '#' | '[' | ']' => out.push_str(&format!("%{:02X}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

/// `QString::toLatin1()`: '?' for each UTF-16 unit outside Latin-1.
fn latin1(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for c in s.chars() {
        let u = c as u32;
        if u <= 0xFF {
            out.push(u as u8);
        } else {
            out.extend(std::iter::repeat_n(b'?', c.len_utf16()));
        }
    }
    out
}

/// `QAuthenticatorPrivate::parseDigestAuthenticationChallenge(...)["realm"]`.
fn challenge_realm(challenge: &[u8]) -> String {
    let mut options: HashMap<Vec<u8>, Vec<u8>> = HashMap::new();
    let end = challenge.len();
    let mut d = 0;
    while d < end {
        while d < end && matches!(challenge[d], b' ' | b'\n' | b'\r') {
            d += 1;
        }
        let start = d;
        while d < end && challenge[d] != b'=' {
            d += 1;
        }
        let key = challenge[start..d].to_vec();
        d += 1;
        if d >= end {
            break;
        }
        let quote = challenge[d] == b'"';
        if quote {
            d += 1;
        }
        if d >= end {
            break;
        }
        let mut value = Vec::new();
        while d < end {
            let mut backslash = false;
            if challenge[d] == b'\\' && d < end - 1 {
                d += 1;
                backslash = true;
            }
            if !backslash && ((quote && challenge[d] == b'"') || (!quote && challenge[d] == b',')) {
                break;
            }
            value.push(challenge[d]);
            d += 1;
        }
        while d < end && challenge[d] != b',' {
            d += 1;
        }
        d += 1;
        options.insert(key, value);
    }
    if let Some(qop) = options.get(b"qop".as_slice()) {
        if !qop.is_empty() && !qop.split(|&b| b == b',').any(|o| o == b"auth") {
            return String::new();
        }
    }
    options
        .get(b"realm".as_slice())
        .map(|v| v.iter().map(|&b| b as char).collect())
        .unwrap_or_default()
}

/// What a 401 led to.
enum Challenge {
    /// No method Qt (or the port) supports: the 401 is the reply.
    Unsupported,
    /// Credentials to try: send the request again.
    Resend,
    /// Authentication failed or no credentials: the 401 is the reply and
    /// the channel is closed.
    Failed,
}

/// One per `HttpRequest`, made on first use, like the original's
/// `QNetworkAccessManager`.
pub struct Client {
    hosts: Mutex<HashMap<PoolKey, HostConnection>>,
    channel_freed: Notify,
    /// `QNetworkAccessAuthenticationManager`: credentials per key, for the
    /// domain "/" (Qt's only domain).
    credentials: Mutex<HashMap<CredentialKey, (String, String)>>,
    accept_language: String,
    proxies: ProxyPicker,
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

fn tls_config() -> Arc<rustls::ClientConfig> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let mut roots = rustls::RootCertStore::empty();
            for cert in rustls_native_certs::load_native_certs().certs {
                let _ = roots.add(cert);
            }
            // aws-lc-rs, the provider reqwest (updater, sheets) builds in, so
            // the binary carries one provider; rustls deprecates ring (no
            // post-quantum key exchange).
            let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
            let config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .expect("TLS protocol versions")
                .with_root_certificates(roots)
                .with_no_client_auth();
            Arc::new(config)
        })
        .clone()
}

enum Outcome {
    Done(http::ResponseHead, Vec<u8>),
    /// No complete response: connection refused, reset, TLS failure.
    Failed,
}

impl Client {
    /// Creates a `Client` with the original's defaults.
    pub fn new() -> Self {
        Self::with_accept_language(http::system_accept_language())
    }

    /// Returns it with the accept language set.
    pub fn with_accept_language(accept_language: String) -> Self {
        Self {
            hosts: Mutex::new(HashMap::new()),
            channel_freed: Notify::new(),
            credentials: Mutex::new(HashMap::new()),
            accept_language,
            proxies: Arc::new(qtcompat::proxy::system_proxy),
        }
    }

    /// Returns it picking proxies with `proxies` instead of the system's.
    pub fn with_proxies(mut self, proxies: ProxyPicker) -> Self {
        self.proxies = proxies;
        self
    }

    /// Wait for a free channel of `key`'s connection, as
    /// `QHttpNetworkConnectionPrivate::_q_startNextRequest` picks one: the
    /// first idle connected channel, else the first idle one. Also says
    /// whether the connection was already in the cache.
    async fn acquire(&self, key: &PoolKey) -> (usize, bool) {
        loop {
            let freed = self.channel_freed.notified();
            {
                let mut hosts = self.hosts.lock().unwrap();
                let expired = hosts.get(key).is_some_and(|h| {
                    h.in_use == 0 && h.released.elapsed() >= CONNECTION_CACHE_EXPIRY
                });
                if expired {
                    hosts.remove(key);
                }
                let existed = hosts.contains_key(key);
                let host = hosts.entry(key.clone()).or_insert_with(HostConnection::new);
                let free = host
                    .channels
                    .iter()
                    .position(|c| !c.busy && c.conn.is_some())
                    .or_else(|| host.channels.iter().position(|c| !c.busy));
                if let Some(i) = free {
                    host.channels[i].busy = true;
                    host.in_use += 1;
                    return (i, existed);
                }
            }
            freed.await;
        }
    }

    fn release(&self, key: &PoolKey, channel: usize, conn: Option<Connection>) {
        {
            let mut hosts = self.hosts.lock().unwrap();
            let host = hosts.get_mut(key).expect("acquired");
            host.channels[channel].conn = conn;
            host.channels[channel].busy = false;
            host.in_use -= 1;
            host.released = Instant::now();
        }
        self.channel_freed.notify_waiters();
    }

    fn with_host<R>(&self, key: &PoolKey, f: impl FnOnce(&mut HostConnection) -> R) -> R {
        f(self.hosts.lock().unwrap().get_mut(key).expect("acquired"))
    }

    /// `QNetworkAccessAuthenticationManager::fetchCachedCredentials`.
    fn fetch_cached_credentials(&self, url: &QUrl, realm: &str) -> Option<(String, String)> {
        let (user, password) = url.credentials().unwrap_or_default();
        if !password.is_empty() {
            return None;
        }
        let key = CredentialKey::new(url, &user, realm);
        // every entry is for the domain "/", which a path must start with
        if !url.path().starts_with('/') {
            return None;
        }
        self.credentials.lock().unwrap().get(&key).cloned()
    }

    /// `QNetworkAccessAuthenticationManager::cacheCredentials`: under the
    /// authenticator's user name and under none.
    fn cache_credentials(&self, url: &QUrl, auth: &Authenticator) {
        if auth.0.is_none() {
            return;
        }
        let mut cache = self.credentials.lock().unwrap();
        let value = (auth.user().to_string(), auth.password().to_string());
        cache.insert(
            CredentialKey::new(url, auth.user(), auth.realm()),
            value.clone(),
        );
        if !auth.user().is_empty() {
            cache.insert(CredentialKey::new(url, "", auth.realm()), value);
        }
    }

    /// `QNetworkAccessManagerPrivate::authenticationRequired`, with nobody
    /// connected to the `authenticationRequired` signal.
    fn authentication_required(
        &self,
        auth: &mut Authenticator,
        url: &QUrl,
        url_for_last_authentication: &mut Option<QUrl>,
    ) {
        if url_for_last_authentication.as_ref() != Some(url) {
            let (user, password) = url.credentials().unwrap_or_default();
            if !user.is_empty()
                && !password.is_empty()
                && (user != auth.user() || password != auth.password())
            {
                auth.set_user(&user);
                auth.set_password(&password);
                *url_for_last_authentication = Some(url.clone());
                self.cache_credentials(url, auth);
                return;
            }
            if let Some((user, password)) = self.fetch_cached_credentials(url, auth.realm()) {
                if user != auth.user() || password != auth.password() {
                    auth.set_user(&user);
                    auth.set_password(&password);
                    *url_for_last_authentication = Some(url.clone());
                    return;
                }
            }
        }
        *url_for_last_authentication = Some(url.clone());
        self.cache_credentials(url, auth);
    }

    /// `QHttpNetworkConnectionPrivate::handleAuthenticateChallenge` for a 401.
    fn handle_challenge(
        &self,
        key: &PoolKey,
        channel: usize,
        head: &http::ResponseHead,
        url: &QUrl,
        url_for_last_authentication: &mut Option<QUrl>,
    ) -> Challenge {
        let values: Vec<&str> = head
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("www-authenticate"))
            .map(|(_, v)| v.as_str())
            .collect();
        let supported = values.iter().any(|v| {
            let method = v.split(' ').next().unwrap_or_default();
            ["basic", "ntlm", "digest"]
                .iter()
                .any(|m| method.eq_ignore_ascii_case(m))
        });
        if !supported {
            return Challenge::Unsupported;
        }
        // parseHttpResponse: Basic only (Digest and NTLM are not ported)
        let basic = values
            .iter()
            .find(|v| v.to_ascii_lowercase().starts_with("basic"))
            .map(|v| v.get(6..).unwrap_or_default().trim().to_string());
        let mut hosts = self.hosts.lock().unwrap();
        let host = hosts.get_mut(key).expect("acquired");
        let ch = &mut host.channels[channel];
        let auth = &mut ch.authenticator;
        let data = auth.data();
        data.basic = basic.is_some();
        let Some(challenge) = basic else {
            return Challenge::Unsupported;
        };
        let realm = challenge_realm(challenge.as_bytes());
        if realm != data.realm {
            if data.phase == Phase::Done {
                data.phase = Phase::Start;
            }
            data.realm = realm;
        }
        if data.user.is_empty() && data.password.is_empty() {
            data.phase = Phase::Done;
        }
        if auth.phase() == Phase::Done {
            if ch.authentication_credentials_sent {
                auth.detach().phase = Phase::Done;
                ch.authentication_credentials_sent = false;
            }
            self.authentication_required(auth, url, url_for_last_authentication);
            if auth.phase() != Phase::Done {
                let (user, password) = (auth.user().to_string(), auth.password().to_string());
                host.copy_credentials(Some(channel), &user, &password);
            }
        } else {
            self.cache_credentials(url, auth);
        }
        let ch = &mut host.channels[channel];
        if ch.authenticator.phase() == Phase::Done {
            // reset so the next request on the channel starts clean
            ch.authenticator = Authenticator::default();
            return Challenge::Failed;
        }
        Challenge::Resend
    }

    async fn connect(key: &PoolKey) -> std::io::Result<Connection> {
        let tcp = match &key.proxy {
            None => connect_in_order(&key.host, key.port, QT_CONNECT_TIMEOUT).await?,
            Some(proxy) => {
                let mut tcp = connect_in_order(&proxy.host, proxy.port, QT_CONNECT_TIMEOUT).await?;
                match proxy.kind {
                    ProxyKind::Http if key.tls => {
                        http_connect(&mut tcp, proxy, &key.host, key.port).await?
                    }
                    ProxyKind::Http => {}
                    ProxyKind::Socks5 => {
                        socks5_connect(&mut tcp, proxy, &key.host, key.port).await?
                    }
                }
                tcp
            }
        };
        // QHttpNetworkConnectionChannel::_q_connected: keepalive on with the
        // system's timings, LowDelayOption left off (commented out in Qt).
        socket2::SockRef::from(&tcp).set_keepalive(true).ok();
        if !key.tls {
            return Ok(Connection {
                stream: Box::new(tcp),
            });
        }
        let name = rustls::pki_types::ServerName::try_from(key.host.clone())
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        let tls = tokio_rustls::TlsConnector::from(tls_config())
            .connect(name, tcp)
            .await?;
        Ok(Connection {
            stream: Box::new(tls),
        })
    }

    async fn exchange(
        conn: &mut Connection,
        request: &[u8],
        progress: &Progress,
    ) -> Result<(http::ResponseHead, Vec<u8>, bool), bool> {
        // Err(true): nothing came back, the request may be retried
        if conn.stream.write_all(request).await.is_err() || conn.stream.flush().await.is_err() {
            return Err(true);
        }
        let mut parser = ResponseParser::new();
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            match conn.stream.read(&mut buf).await {
                Ok(0) | Err(_) => {
                    let had_data = parser.has_received_data();
                    if parser.finish_on_close() {
                        let head = parser.head().cloned().unwrap();
                        return Ok((head, parser.into_body(), false));
                    }
                    return Err(!had_data);
                }
                Ok(n) => {
                    progress.touch();
                    if parser.feed(&buf[..n]).is_err() {
                        return Err(false);
                    }
                    if let Some(head) = parser.head() {
                        progress.set_status(head.status as i32);
                    }
                    if parser.is_done() {
                        let head = parser.head().cloned().unwrap();
                        let reusable = head.keep_alive();
                        return Ok((head, parser.into_body(), reusable));
                    }
                }
            }
        }
    }

    /// The Authorization header `QHttpNetworkConnectionPrivate::prepareRequest`
    /// adds on this channel, after taking credentials from the URL as
    /// `QHttpProtocolHandler::sendRequest` does.
    fn authorization(&self, key: &PoolKey, channel: usize, url: &QUrl) -> Option<String> {
        self.with_host(key, |host| {
            // QUrl::userName() and password() are FullyDecoded in Qt 6
            if url.has_user_info_text() {
                let (user, password) = url.credentials().unwrap_or_default();
                let auth = &mut host.channels[channel].authenticator;
                if user != auth.user() || (!password.is_empty() && password != auth.password()) {
                    auth.set_user(&user);
                    auth.set_password(&password);
                    host.copy_credentials(Some(channel), &user, &password);
                }
            }
            let ch = &mut host.channels[channel];
            if !ch.authenticator.is_basic() {
                return None;
            }
            let data = ch.authenticator.data();
            data.phase = Phase::Done;
            let mut plain = latin1(&data.user);
            plain.push(b':');
            plain.extend(latin1(&data.password));
            ch.authentication_credentials_sent = true;
            Some(format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(plain)
            ))
        })
    }

    /// Send one request (and its resends for authentication) on a channel
    /// of `key`'s connection. A reused connection that the server already
    /// closed is retried on a new one, as Qt's channel reconnect does.
    async fn send_once(
        &self,
        key: &PoolKey,
        method: Method,
        url: &QUrl,
        body: Option<&[u8]>,
        url_for_last_authentication: &mut Option<QUrl>,
        progress: &Progress,
    ) -> Outcome {
        let (channel, existed) = self.acquire(key).await;
        let lease = Lease {
            client: self,
            key,
            channel,
            released: false,
        };
        if existed {
            // QHttpThreadDelegate::startRequest on a cached connection
            if let Some((user, password)) = self.fetch_cached_credentials(url, "") {
                if !user.is_empty() && !password.is_empty() {
                    self.with_host(key, |h| h.copy_credentials(None, &user, &password));
                }
            }
        }
        let mut conn = self.with_host(key, |h| h.channels[channel].conn.take());
        let mut attempts = 0;
        loop {
            attempts += 1;
            let reused = conn.is_some();
            if conn.is_none() {
                match Self::connect(key).await {
                    Ok(c) => conn = Some(c),
                    Err(_) => {
                        lease.release(None);
                        return Outcome::Failed;
                    }
                }
                // QHttpNetworkConnectionChannel::ensureConnection
                self.with_host(key, |h| {
                    let ch = &mut h.channels[channel];
                    ch.authentication_credentials_sent = false;
                    ch.authenticator.detach();
                });
            }
            let authorization = self.authorization(key, channel, url);
            let request = http::encode_request_to(
                method,
                url,
                body,
                &self.accept_language,
                authorization.as_deref(),
                key.absolute_target(),
                key.absolute_target()
                    .then(|| key.proxy.as_ref().and_then(Proxy::basic_authorization))
                    .flatten()
                    .as_deref(),
            );
            match Self::exchange(conn.as_mut().unwrap(), &request, progress).await {
                Ok((head, body_bytes, reusable)) => {
                    if !reusable {
                        conn = None;
                    }
                    if head.status == 401 {
                        match self.handle_challenge(
                            key,
                            channel,
                            &head,
                            url,
                            url_for_last_authentication,
                        ) {
                            Challenge::Resend => continue,
                            Challenge::Failed => conn = None,
                            Challenge::Unsupported => {}
                        }
                    }
                    lease.release(conn);
                    return Outcome::Done(head, body_bytes);
                }
                Err(retryable) => {
                    conn = None;
                    if reused && retryable && attempts < 3 {
                        continue;
                    }
                    lease.release(None);
                    return Outcome::Failed;
                }
            }
        }
    }

    /// Perform a GET or POST and follow it to its final reply.
    pub async fn execute(&self, method: Method, url: QUrl, body: Option<Vec<u8>>) -> Reply {
        let raw = self.execute_raw(method, url, body, None).await;
        Reply {
            status: raw.status,
            body: http::body_text(&raw.body),
        }
    }

    /// [`Client::execute`] with the body as bytes and, when given, Qt's
    /// transfer timeout (`QNetworkRequest::setTransferTimeout`): the request
    /// is abandoned once that long passes with no data coming in, counted
    /// from the start (so a host that never accepts, or accepts and never
    /// answers, ends after `timeout`). A cancelled reply keeps the status of
    /// a response head that had already arrived, with an empty body.
    pub async fn execute_raw(
        &self,
        method: Method,
        url: QUrl,
        body: Option<Vec<u8>>,
        transfer_timeout: Option<Duration>,
    ) -> RawReply {
        let progress = Progress::new();
        let work = self.follow(method, url, body, &progress);
        match transfer_timeout {
            None => work.await,
            Some(timeout) => tokio::select! {
                reply = work => reply,
                _ = progress.idle_for(timeout) => RawReply {
                    status: progress.status(),
                    body: Vec::new(),
                    timed_out: true,
                },
            },
        }
    }

    async fn follow(
        &self,
        method: Method,
        url: QUrl,
        body: Option<Vec<u8>>,
        progress: &Progress,
    ) -> RawReply {
        let mut method = method;
        let mut url = url;
        let mut body = body;
        let mut redirects_left = MAX_REDIRECTS;
        // QNetworkReplyHttpImplPrivate::urlForLastAuthentication
        let mut url_for_last_authentication: Option<QUrl> = None;
        // A reply that fails after a redirect keeps the redirect's status
        // (HttpStatusCodeAttribute is not cleared), with no body.
        let mut status = 0;
        let failed = |status: i32| RawReply {
            status,
            body: Vec::new(),
            timed_out: false,
        };
        loop {
            let scheme = url.scheme().to_string();
            if !url.is_valid() || (scheme != "http" && scheme != "https") {
                return failed(status);
            }
            let tls = scheme == "https";
            let host = url.host();
            if host.is_empty() {
                return failed(status);
            }
            let proxy = (self.proxies)(Query::Url {
                scheme: &scheme,
                host: &host,
                port: u16::try_from(url.port()).ok(),
            });
            let key = PoolKey {
                tls,
                host,
                port: url.port_or(if tls { 443 } else { 80 }),
                proxy,
            };
            let (head, raw_body) = match self
                .send_once(
                    &key,
                    method,
                    &url,
                    body.as_deref(),
                    &mut url_for_last_authentication,
                    progress,
                )
                .await
            {
                Outcome::Done(head, raw_body) => (head, raw_body),
                // A head that arrived before the connection broke still
                // counts, as `HttpStatusCodeAttribute` is set once the head
                // is read in Qt.
                Outcome::Failed => {
                    return failed(match progress.status() {
                        0 => status,
                        received => received,
                    })
                }
            };
            status = head.status as i32;

            if matches!(status, 301 | 302 | 303 | 305 | 307 | 308) {
                let Some(location) = head.header("location") else {
                    return failed(status);
                };
                let mut target = QUrl::from_encoded(location.as_bytes());
                if !target.is_valid() || redirects_left == 0 {
                    return failed(status);
                }
                if target.is_relative() {
                    target = url.resolved(&target);
                }
                if target.scheme() != "http" && target.scheme() != "https" {
                    return failed(status);
                }
                // NoLessSafeRedirectPolicy
                if url.scheme() == "https" && target.scheme() == "http" {
                    return failed(status);
                }
                redirects_left -= 1;
                if !(status == 307 || status == 308) {
                    method = Method::Get;
                    body = None;
                }
                url = target;
                continue;
            }

            let decoded = match head.header("content-encoding") {
                Some(enc) => match http::decompress(enc, &raw_body) {
                    Some(d) => d,
                    None => return failed(status),
                },
                None => raw_body,
            };
            return RawReply {
                status,
                body: decoded,
                timed_out: false,
            };
        }
    }
}

/// `QHttpSocketEngine`'s tunnel: `CONNECT host:port`, with the headers Qt
/// writes (the Host header carries no port), and a 200 to go on.
async fn http_connect(
    tcp: &mut TcpStream,
    proxy: &Proxy,
    host: &str,
    port: u16,
) -> std::io::Result<()> {
    let target = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let mut request = format!(
        "CONNECT {target}:{port} HTTP/1.1\r\nProxy-Connection: keep-alive\r\nHost: {target}\r\nUser-Agent: {}\r\n",
        http::USER_AGENT
    );
    if let Some(auth) = proxy.basic_authorization() {
        request.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
    }
    request.push_str("\r\n");
    tcp.write_all(request.as_bytes()).await?;
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if tcp.read(&mut byte).await? == 0 || head.len() > 16 * 1024 {
            return Err(std::io::ErrorKind::ConnectionAborted.into());
        }
        head.push(byte[0]);
    }
    let status = String::from_utf8_lossy(&head)
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok());
    match status {
        Some(200) => Ok(()),
        _ => Err(std::io::Error::other("proxy refused the tunnel")),
    }
}

/// SOCKS 5, the host name sent for the proxy to resolve (Qt's
/// `HostNameLookupCapability`). Like `QSocks5SocketEngine`, one method is
/// offered: user name and password (RFC 1929, Latin-1) when the proxy has
/// credentials, none otherwise; a proxy that picks "none" anyway is fine.
async fn socks5_connect(
    tcp: &mut TcpStream,
    proxy: &Proxy,
    host: &str,
    port: u16,
) -> std::io::Result<()> {
    let refused = || std::io::Error::other("SOCKS 5 proxy refused");
    let method = if proxy.has_credentials() { 2 } else { 0 };
    tcp.write_all(&[5, 1, method]).await?;
    let mut reply = [0u8; 2];
    tcp.read_exact(&mut reply).await?;
    if reply[0] != 5 {
        return Err(refused());
    }
    match reply[1] {
        0 => {}
        2 if method == 2 => {
            let latin1 = |text: &str| -> Vec<u8> {
                text.chars()
                    .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
                    .collect()
            };
            let (user, password) = (latin1(&proxy.user), latin1(&proxy.password));
            let mut auth = vec![1u8, user.len() as u8];
            auth.extend(&user);
            auth.push(password.len() as u8);
            auth.extend(&password);
            tcp.write_all(&auth).await?;
            let mut status = [0u8; 2];
            tcp.read_exact(&mut status).await?;
            if status[1] != 0 {
                return Err(refused());
            }
        }
        _ => return Err(refused()),
    }
    let mut request = vec![5, 1, 0];
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => {
            request.push(1);
            request.extend(ip.octets());
        }
        Ok(std::net::IpAddr::V6(ip)) => {
            request.push(4);
            request.extend(ip.octets());
        }
        Err(_) => {
            let name = host.as_bytes();
            let len = u8::try_from(name.len()).map_err(|_| refused())?;
            request.push(3);
            request.push(len);
            request.extend(name);
        }
    }
    request.extend(port.to_be_bytes());
    tcp.write_all(&request).await?;
    let mut head = [0u8; 4];
    tcp.read_exact(&mut head).await?;
    if head[0] != 5 || head[1] != 0 {
        return Err(refused());
    }
    let rest = match head[3] {
        1 => 4,
        4 => 16,
        3 => {
            let mut len = [0u8; 1];
            tcp.read_exact(&mut len).await?;
            usize::from(len[0])
        }
        _ => return Err(refused()),
    };
    let mut bound = vec![0u8; rest + 2];
    tcp.read_exact(&mut bound).await?;
    Ok(())
}

#[cfg(test)]
mod tls_tests {

    #[test]
    fn qnam_puts_each_address_family_on_its_own_channel_first_family_first() {
        let v4: std::net::SocketAddr = "192.0.2.1:80".parse().unwrap();
        let v4b: std::net::SocketAddr = "192.0.2.2:80".parse().unwrap();
        let v6: std::net::SocketAddr = "[2001:db8::1]:80".parse().unwrap();
        assert_eq!(
            super::qnam_families(&[v6, v4, v4b]),
            (vec![v6], vec![v4, v4b])
        );
        assert_eq!(
            super::qnam_families(&[v4, v6, v4b]),
            (vec![v4, v4b], vec![v6])
        );
        assert_eq!(super::qnam_families(&[v4, v4b]), (vec![v4, v4b], vec![]));
        assert_eq!(super::qnam_families(&[]), (vec![], vec![]));
    }

    // difference: web/http-1-1-over-tls
    #[test]
    fn tls_offers_no_alpn_so_https_stays_http_1_1() {
        // No ALPN list: the server cannot pick h2, which Qt 6 would offer.
        assert!(super::tls_config().alpn_protocols.is_empty());
    }
}

#[cfg(test)]
mod auth_tests {
    //! Unit checks added for mutation testing (docs/mutants.md): the
    //! authenticator bookkeeping that the Qt differential only reaches
    //! through whole requests.
    use super::*;

    #[test]
    fn authenticator_getters_read_what_was_set() {
        let mut auth = Authenticator::default();
        assert_eq!((auth.user(), auth.password(), auth.realm()), ("", "", ""));
        auth.set_user("ops");
        auth.set_password("secret");
        auth.data().realm = "caspar".to_string();
        assert_eq!(auth.user(), "ops");
        assert_eq!(auth.password(), "secret");
        assert_eq!(auth.realm(), "caspar");
    }

    #[test]
    fn detach_starts_a_finished_exchange_again() {
        let mut auth = Authenticator::default();
        auth.data().phase = Phase::Done;
        auth.detach();
        assert_eq!(auth.phase(), Phase::Start);
        // QAuthenticator::detach leaves any other phase alone.
        let mut fresh = Authenticator::default();
        fresh.detach();
        assert_eq!(fresh.phase(), Phase::Start);
    }

    #[test]
    fn copy_credentials_fills_every_other_channel() {
        let mut host = HostConnection::new();
        host.channels[0].authenticator.set_user("first");
        host.channels[2].authenticator.set_user("ops");
        host.channels[2].authenticator.set_password("old");
        host.copy_credentials(Some(0), "ops", "secret");
        assert_eq!(
            host.channels[0].authenticator.user(),
            "first",
            "the source is skipped"
        );
        assert_eq!(host.channels[0].authenticator.password(), "");
        for channel in &host.channels[1..] {
            assert_eq!(channel.authenticator.user(), "ops");
            assert_eq!(channel.authenticator.password(), "secret");
        }
        // A channel whose phase was Done keeps it when nothing changes:
        // setUser/setPassword only detach on a real change.
        host.channels[3].authenticator.data().phase = Phase::Done;
        host.copy_credentials(None, "ops", "secret");
        assert_eq!(host.channels[3].authenticator.phase(), Phase::Done);
        assert_eq!(host.channels[0].authenticator.user(), "ops");
    }

    #[test]
    fn key_user_encodes_like_qurl_set_user_name() {
        assert_eq!(key_user(""), "");
        assert_eq!(key_user("ops"), "ops");
        assert_eq!(key_user("a:b@c/d?e#f[g]"), "a%3Ab%40c%2Fd%3Fe%23f%5Bg%5D");
        // A valid escape stays; a broken one gets its % encoded.
        assert_eq!(key_user("a%41"), "a%41");
        assert_eq!(key_user("a%4"), "a%254");
        assert_eq!(key_user("a%4g"), "a%254g");
        assert_eq!(key_user("a%g4"), "a%25g4");
        assert_eq!(key_user("%"), "%25");
        assert_eq!(key_user("x%%41"), "x%25%41");
    }
    #[test]
    fn challenge_realm_reads_like_qt() {
        let realm = |s: &[u8]| challenge_realm(s);
        assert_eq!(realm(b""), "");
        assert_eq!(realm(br#"realm="caspar""#), "caspar");
        assert_eq!(realm(b" \r\n realm=\"caspar\""), "caspar");
        assert_eq!(realm(b"realm=caspar, charset=UTF-8"), "caspar");
        assert_eq!(realm(b"realm=caspar"), "caspar");
        assert_eq!(realm(br#"charset="UTF-8", realm="a\"b""#), "a\"b");
        assert_eq!(realm(br#"realm=a\,b,x=1"#), "a,b");
        // A backslash as the very last byte is kept.
        assert_eq!(realm(br#"realm="ab\"#), "ab\\");
        assert_eq!(realm(b"realm="), "");
        assert_eq!(realm(b"realm=\""), "");
        assert_eq!(realm(br#"realm="x" junk, nonce=1"#), "x");
        assert_eq!(realm(br#"realm="x",realm="y""#), "y");
        assert_eq!(realm(br#"nonce="1",realm="x""#), "x");
        assert_eq!(realm(b"realm=\"\xe9t\xe9\""), "\u{e9}t\u{e9}");
        // qop without "auth" means Qt will not answer the challenge.
        assert_eq!(realm(br#"realm="x", qop="auth-int""#), "");
        assert_eq!(realm(br#"realm="x", qop="auth-int,auth""#), "x");
        assert_eq!(realm(br#"realm="x", qop="auth""#), "x");
        assert_eq!(realm(br#"realm="x", qop="""#), "x");
        assert_eq!(realm(br#"realm="x", qop=auth"#), "x");
        // Trailing blanks, or a last name with no '=', end the options.
        assert_eq!(realm(b"realm=x, "), "x");
        assert_eq!(realm(b"realm=x,\r\n"), "x");
        assert_eq!(realm(b"realm=x, stale"), "x");
    }
}

#[cfg(test)]
mod pool_tests {
    //! Added by mutation testing (item 364): which channel a request takes.
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::net::TcpListener;

    /// A keep-alive server that answers every request after `delay` and
    /// counts the connections it accepted.
    async fn slow_server(delay: Duration) -> (u16, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicUsize::new(0));
        let count = accepted.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                count.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(async move {
                    let mut pending = Vec::new();
                    let mut buf = [0u8; 4096];
                    loop {
                        while let Some(end) = pending.windows(4).position(|w| w == b"\r\n\r\n") {
                            let close = pending.starts_with(b"GET /close ");
                            // answers as if it kept the connection, then drops it
                            let drop_after = pending.starts_with(b"GET /drop ");
                            pending.drain(..end + 4);
                            tokio::time::sleep(delay).await;
                            let reply: &[u8] = if close {
                                b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2\r\n\r\nok"
                            } else {
                                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok"
                            };
                            if socket.write_all(reply).await.is_err() || close || drop_after {
                                return;
                            }
                        }
                        match socket.read(&mut buf).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => pending.extend_from_slice(&buf[..n]),
                        }
                    }
                });
            }
        });
        (port, accepted)
    }

    /// Two requests at once take two channels; the next two reuse both
    /// connections, as QHttpNetworkConnection prefers an idle connected channel.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn parallel_requests_use_and_keep_one_connection_each() {
        let (port, accepted) = slow_server(Duration::from_millis(300)).await;
        let client = Arc::new(Client::with_accept_language("en".into()));
        let url = QUrl::parse(&format!("http://127.0.0.1:{port}/x"));
        for _ in 0..2 {
            let (a, b) = tokio::join!(
                client.execute(Method::Get, url.clone(), None),
                client.execute(Method::Get, url.clone(), None)
            );
            assert_eq!((a.status, b.status), (200, 200));
        }
        assert_eq!(accepted.load(Ordering::SeqCst), 2);
        let reply = client.execute(Method::Get, url, None).await;
        assert_eq!(reply.body, "ok");
        assert_eq!(
            accepted.load(Ordering::SeqCst),
            2,
            "a sequential request reuses one"
        );
    }

    /// A request takes an idle channel that is still connected before an
    /// idle one whose connection was closed.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_idle_connected_channel_comes_first() {
        let (port, accepted) = slow_server(Duration::from_millis(300)).await;
        let client = Arc::new(Client::with_accept_language("en".into()));
        let url = |path: &str| QUrl::parse(&format!("http://127.0.0.1:{port}{path}"));
        let (a, b) = tokio::join!(
            client.execute(Method::Get, url("/close"), None),
            client.execute(Method::Get, url("/x"), None)
        );
        assert_eq!((a.status, b.status), (200, 200));
        assert_eq!(accepted.load(Ordering::SeqCst), 2);
        client.execute(Method::Get, url("/x"), None).await;
        assert_eq!(
            accepted.load(Ordering::SeqCst),
            2,
            "the kept connection is reused"
        );
    }

    /// A kept connection the server has since dropped is retried once on a
    /// new one, as Qt's channel reconnect does; the caller sees no error.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_dropped_kept_connection_is_retried_on_a_new_one() {
        let (port, accepted) = slow_server(Duration::ZERO).await;
        let client = Client::with_accept_language("en".into());
        let url = |path: &str| QUrl::parse(&format!("http://127.0.0.1:{port}{path}"));
        assert_eq!(
            client.execute(Method::Get, url("/drop"), None).await.status,
            200
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
        let reply = client.execute(Method::Get, url("/x"), None).await;
        assert_eq!((reply.status, reply.body.as_str()), (200, "ok"));
        assert_eq!(accepted.load(Ordering::SeqCst), 2);
    }

    /// Only http and https are fetched (Qt 6 has no ftp); nothing is sent.
    #[tokio::test]
    async fn other_schemes_fail_without_connecting() {
        let (port, accepted) = slow_server(Duration::ZERO).await;
        let client = Client::with_accept_language("en".into());
        for scheme in ["ftp", "file", "ws"] {
            let url = QUrl::parse(&format!("{scheme}://127.0.0.1:{port}/x"));
            let reply = client.execute(Method::Get, url, None).await;
            assert_eq!((reply.status, reply.body.as_str()), (0, ""), "{scheme}");
        }
        assert_eq!(accepted.load(Ordering::SeqCst), 0);
    }

    /// `HttpRequest::with_client` really uses the client it is given: its
    /// Accept-Language goes on the wire.
    #[tokio::test]
    async fn a_given_client_s_accept_language_is_sent() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = socket.read(&mut buf).await.unwrap();
                request.extend_from_slice(&buf[..n]);
            }
            let _ = socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                .await;
            String::from_utf8_lossy(&request).into_owned()
        });
        let request = crate::HttpRequest::with_client(Client::with_accept_language("zz-QQ".into()));
        let reply = request
            .send_get(
                &format!("http://127.0.0.1:{port}/x"),
                &crate::UrlQuery::new(),
            )
            .await
            .unwrap();
        assert_eq!(reply.status, 200);
        assert!(seen
            .await
            .unwrap()
            .contains("\r\nAccept-Language: zz-QQ\r\n"));
    }
}
