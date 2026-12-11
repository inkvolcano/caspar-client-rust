//! The little of QNetworkAccessManager this crate relies on, behind a trait so
//! the logic can be driven by a scripted server in tests.
//!
//! What is kept from Qt:
//! - redirects are followed and only the final body is delivered;
//! - an HTTP status of 400 or more is an error, with Qt's wording
//!   (`"Error transferring <url> - server replied: <reason>"`);
//! - a transfer timeout is an inactivity limit, not a total one, and ends the
//!   request as "Operation canceled" the way Qt's does;
//! - certificates are checked against what the system trusts, and redirects
//!   follow Qt 6's `NoLessSafeRedirectPolicy` (50 at most, never `https` to
//!   `http`); transport failures read as `QNetworkReply::errorString()` does
//!   (`qtcompat::network`).

use std::time::Duration;

use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use futures_util::StreamExt;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// An HTTP request.
pub struct Request {
    /// The method.
    pub method: String,
    /// The URL.
    pub url: String,
    /// In the order the original sets them.
    pub headers: Vec<(String, String)>,
    /// The body; empty for none.
    pub body: Vec<u8>,
    /// `QNetworkRequest::setTransferTimeout`, in Qt's sense: no data for this
    /// long ends the request.
    pub transfer_timeout: Option<Duration>,
}

impl Request {
    /// A `GET` of `url`.
    pub fn get(url: impl Into<String>) -> Self {
        Request {
            method: "GET".into(),
            url: url.into(),
            ..Request::default()
        }
    }

    /// Adds a header.
    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    /// The value of header `name`, matched without case.
    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// A response body as it arrives.
pub type Body = BoxStream<'static, Result<Vec<u8>, String>>;

/// A response, before the body is read.
pub struct Response {
    /// The HTTP status.
    pub status: u16,
    /// The reason phrase.
    pub reason: String,
    /// The `Content-Length`, when given.
    pub content_length: Option<u64>,
    /// The URL that answered, after redirects; `None` for the one requested.
    pub url: Option<String>,
    /// The body.
    pub body: Body,
}

/// Sends a request. Err is a transport failure (no response at all), with the
/// text Qt's errorString() would give as near as can be told.
pub trait Http: Send + Sync {
    /// Sends `request`; Err is a transport failure.
    fn send(&self, request: Request) -> BoxFuture<'static, Result<Response, String>>;
}

/// A finished reply, read whole: what the original's `finished` handlers see.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    /// `HttpStatusCodeAttribute`: 0 when there was no response.
    pub status: u16,
    /// The body.
    pub body: Vec<u8>,
    /// `reply->error() != NoError`, with `errorString()`.
    pub error: Option<String>,
}

/// Qt's error text for an HTTP error reply.
pub fn qt_http_error(url: &str, reason: &str) -> String {
    format!("Error transferring {url} - server replied: {reason}")
}

/// Qt's error text for a cancelled request.
pub const OPERATION_CANCELED: &str = qtcompat::network::OPERATION_CANCELED;

/// Waits for the next chunk within the inactivity limit.
pub async fn next_chunk(
    body: &mut Body,
    timeout: Option<Duration>,
) -> Result<Option<Vec<u8>>, String> {
    let next = match timeout {
        Some(limit) => match tokio::time::timeout(limit, body.next()).await {
            Ok(next) => next,
            Err(_) => return Err(OPERATION_CANCELED.to_string()),
        },
        None => body.next().await,
    };
    match next {
        None => Ok(None),
        Some(Ok(chunk)) => Ok(Some(chunk)),
        Some(Err(e)) => Err(e),
    }
}

/// Sends and reads the whole body, the way a `finished` handler reads
/// `readAll()`.
pub async fn fetch(http: &dyn Http, request: Request) -> Reply {
    let url = request.url.clone();
    let timeout = request.transfer_timeout;
    let sent = match timeout {
        Some(limit) => match tokio::time::timeout(limit, http.send(request)).await {
            Ok(sent) => sent,
            Err(_) => Err(OPERATION_CANCELED.to_string()),
        },
        None => http.send(request).await,
    };
    let mut response = match sent {
        Ok(response) => response,
        Err(error) => {
            return Reply {
                status: 0,
                body: Vec::new(),
                error: Some(error),
            }
        }
    };

    let mut body = Vec::new();
    loop {
        match next_chunk(&mut response.body, timeout).await {
            Ok(Some(chunk)) => body.extend_from_slice(&chunk),
            Ok(None) => break,
            Err(error) => {
                return Reply {
                    status: response.status,
                    body,
                    error: Some(error),
                }
            }
        }
    }

    // Qt names the request that failed, after any redirects.
    let url = response.url.take().unwrap_or(url);
    let error = (response.status >= 400).then(|| qt_http_error(&url, &response.reason));
    Reply {
        status: response.status,
        body,
        error,
    }
}

/// Qt 6's system proxy for each request (`qtcompat::proxy`), in place of
/// reqwest's own reading of the environment: the original's
/// `QNetworkAccessManager` asked the system, and on Linux libproxy reads the
/// variables differently from reqwest (an `https` URL falls back to
/// `http_proxy`, `no_proxy` entries are not trimmed). SOCKS proxies are
/// not used here (reqwest is built without SOCKS).
pub fn qt_system_proxy() -> reqwest::Proxy {
    reqwest::Proxy::custom(|url| {
        qtcompat::proxy::system_proxy_for_url(url.as_str())
            .filter(|p| p.kind == qtcompat::proxy::ProxyKind::Http)
            .map(|p| p.url())
    })
}

/// The real network, through reqwest.
#[derive(Clone)]
pub struct ReqwestHttp {
    client: reqwest::Client,
}

impl Default for ReqwestHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl ReqwestHttp {
    /// A client using the system's proxy settings and trusted certificates.
    pub fn new() -> Self {
        // A machine without a certificate store still starts, as Qt does;
        // only an https request then fails, naming the certificate.
        Self::with_tls(qtcompat::network::client_config_or_untrusting().0)
    }

    /// [`ReqwestHttp::new`] with its own TLS configuration (tests trust a test CA).
    pub fn with_tls(tls: qtcompat::network::ClientConfig) -> Self {
        ReqwestHttp {
            // reqwest sets no User-Agent of its own; every request here names one.
            client: build_client("Updates", || {
                qnam_sockets(reqwest::Client::builder())
                    .proxy(qt_system_proxy())
                    .tls_backend_preconfigured(tls.clone())
                    .redirect(reqwest::redirect::Policy::custom(|attempt| {
                        // previous() holds the first URL and every redirect so far.
                        let followed = attempt.previous().len() - 1;
                        let from = attempt.previous().last().map(|u| u.scheme().to_string());
                        // parseRedirectResponse: only an http or https target is followed.
                        if !matches!(attempt.url().scheme(), "http" | "https") {
                            return attempt.error(RedirectRefused(
                                qtcompat::network::UNKNOWN_PROTOCOL_SPECIFIED,
                            ));
                        }
                        match qtcompat::network::redirect_refused(
                            followed,
                            from.as_deref().unwrap_or(""),
                            attempt.url().scheme(),
                        ) {
                            Some(text) => attempt.error(RedirectRefused(text)),
                            None => attempt.follow(),
                        }
                    }))
            }),
        }
    }
}

/// A redirect Qt would not follow, worded as Qt words it.
#[derive(Debug)]
struct RedirectRefused(&'static str);

impl std::fmt::Display for RedirectRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for RedirectRefused {}

impl Http for ReqwestHttp {
    fn send(&self, request: Request) -> BoxFuture<'static, Result<Response, String>> {
        let client = self.client.clone();
        Box::pin(async move {
            let method = reqwest::Method::from_bytes(request.method.as_bytes())
                .map_err(|e| e.to_string())?;
            let mut builder = client.request(method, &request.url);
            for (name, value) in &request.headers {
                builder = builder.header(name, value);
            }
            if !request.body.is_empty() || request.method != "GET" {
                builder = builder.body(request.body);
            }
            let response = builder.send().await.map_err(describe_error)?;
            let status = response.status();
            // A redirect that comes back unfollowed had no Location reqwest
            // could resolve: Qt fails it rather than handing the 3xx back.
            // (reqwest never follows 305; Qt does, so that one is left.)
            if qtcompat::network::is_redirect_status(status.as_u16()) && status.as_u16() != 305 {
                return Err(qtcompat::network::UNKNOWN_PROTOCOL_SPECIFIED.to_string());
            }
            Ok(Response {
                status: status.as_u16(),
                reason: status.canonical_reason().unwrap_or("").to_string(),
                content_length: response.content_length(),
                url: Some(response.url().as_str().to_string()),
                body: response
                    .bytes_stream()
                    .map(|chunk| chunk.map(|b| b.to_vec()).map_err(describe_error))
                    .boxed(),
            })
        })
    }
}

/// The client `make` describes, without panicking where the system's CA
/// certificates can't be loaded (no ca-certificates package, an unreadable
/// store): then the same client trusting no certificate authority, so plain
/// HTTP still works and every HTTPS server fails its certificate check, as it
/// does in the original's `QNetworkAccessManager` without CA certificates.
/// `what` names the user in the warning.
pub fn build_client(what: &str, make: impl Fn() -> reqwest::ClientBuilder) -> reqwest::Client {
    match make().build() {
        Ok(client) => client,
        Err(error) => {
            log::warn!("{what}: no CA certificates ({error}); HTTPS servers cannot be verified");
            make().tls_certs_only([]).build().unwrap_or_else(|error| {
                log::warn!("{what}: HTTP client settings refused ({error}); using the defaults");
                // Reads no system state (no certificate store, no proxy), so
                // it can't fail the way the two above did.
                reqwest::Client::builder()
                    .tls_certs_only([])
                    .build()
                    .expect("an HTTP client trusting no certificate authority")
            })
        }
    }
}

/// The socket options `QNetworkAccessManager` gives its connections, in
/// place of reqwest's own: `QHttpNetworkConnectionChannel::_q_connected`
/// switches keepalive on with the system's timings (first probe after two
/// hours on Linux, macOS and Windows) and leaves Nagle on (its
/// `LowDelayOption` line is commented out). reqwest sets `TCP_NODELAY`,
/// probes after 15 s and drops the connection after 30 s unacknowledged.
pub fn qnam_sockets(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    let builder = builder
        .tcp_nodelay(false)
        .tcp_keepalive(Duration::from_secs(QNAM_KEEPALIVE_IDLE_SECS))
        .tcp_keepalive_interval(None)
        .tcp_keepalive_retries(None);
    // reqwest has (and sets) the user timeout only on these systems.
    #[cfg(any(target_os = "android", target_os = "fuchsia", target_os = "linux"))]
    let builder = builder.tcp_user_timeout(None);
    builder
}

/// The keepalive idle time the systems Qt runs on start with (two hours).
/// reqwest cannot switch keepalive on without naming one.
pub const QNAM_KEEPALIVE_IDLE_SECS: u64 = 7200;

/// Qt's wording for the transport failures an operator actually meets.
fn describe_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        return OPERATION_CANCELED.to_string();
    }
    let mut next: Option<&(dyn std::error::Error + 'static)> = Some(&error);
    while let Some(current) = next {
        if let Some(RedirectRefused(text)) = current.downcast_ref() {
            return text.to_string();
        }
        next = current.source();
    }
    if let Some(text) = qtcompat::network::error_string(&error) {
        return text;
    }
    if error.is_connect() {
        let text = format!("{error:?}");
        if text.contains("dns") || text.contains("resolve") || text.contains("lookup") {
            let host = error
                .url()
                .and_then(|u| u.host_str().map(str::to_string))
                .unwrap_or_default();
            return qtcompat::network::host_not_found(&host);
        }
        return qtcompat::network::CONNECTION_REFUSED.to_string();
    }
    if error.is_builder() {
        if let Some(url) = error.url() {
            if !matches!(url.scheme(), "http" | "https") {
                return qtcompat::network::protocol_unknown(url.scheme());
            }
        }
    }
    // An answer that is not HTTP, or a body cut short.
    if error.is_request() || error.is_body() || error.is_decode() {
        return qtcompat::network::CONNECTION_CLOSED.to_string();
    }
    error.to_string()
}

/// A server that answers from a script, for tests and the example: each
/// request is recorded, and answered by the first route whose method and URL
/// prefix match.
pub mod scripted {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    /// One scripted answer.
    pub struct Route {
        /// The method it answers.
        pub method: String,
        /// The URL prefix it answers.
        pub url_prefix: String,
        /// The status it answers with.
        pub status: u16,
        /// The body it answers with.
        pub body: Vec<u8>,
        /// Served in chunks of this size, to exercise streaming.
        pub chunk: usize,
    }

    #[derive(Clone, Default)]
    /// An [`Http`] that answers from routes and records requests.
    pub struct ScriptedHttp {
        /// The routes, first match wins.
        pub routes: Arc<Mutex<Vec<Route>>>,
        /// Every request sent, in order.
        pub requests: Arc<Mutex<Vec<Request>>>,
    }

    impl ScriptedHttp {
        /// One with no routes.
        pub fn new() -> Self {
            Self::default()
        }

        /// Adds a route answering `method` requests to URLs starting with `url_prefix`.
        pub fn route(&self, method: &str, url_prefix: &str, status: u16, body: impl Into<Vec<u8>>) {
            self.routes.lock().unwrap().push(Route {
                method: method.into(),
                url_prefix: url_prefix.into(),
                status,
                body: body.into(),
                chunk: 4096,
            });
        }

        /// Removes every route.
        pub fn clear_routes(&self) {
            self.routes.lock().unwrap().clear();
        }

        /// The requests sent so far.
        pub fn requests(&self) -> Vec<Request> {
            self.requests.lock().unwrap().clone()
        }
    }

    fn reason(status: u16) -> &'static str {
        reqwest::StatusCode::from_u16(status)
            .ok()
            .and_then(|s| s.canonical_reason())
            .unwrap_or("")
    }

    impl Http for ScriptedHttp {
        fn send(&self, request: Request) -> BoxFuture<'static, Result<Response, String>> {
            self.requests.lock().unwrap().push(request.clone());
            let route = self
                .routes
                .lock()
                .unwrap()
                .iter()
                .find(|r| r.method == request.method && request.url.starts_with(&r.url_prefix))
                .cloned();
            Box::pin(async move {
                let Some(route) = route else {
                    return Err("Connection refused".to_string());
                };
                let chunks: Vec<Result<Vec<u8>, String>> = route
                    .body
                    .chunks(route.chunk.max(1))
                    .map(|c| Ok(c.to_vec()))
                    .collect();
                Ok(Response {
                    status: route.status,
                    reason: reason(route.status).to_string(),
                    content_length: Some(route.body.len() as u64),
                    url: None,
                    body: futures_util::stream::iter(chunks).boxed(),
                })
            })
        }
    }
}
