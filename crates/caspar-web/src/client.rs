//! The network half of `QNetworkAccessManager` as `HttpRequest` uses it:
//! keep-alive connections reused per host (at most six at a time, Qt's
//! channel count), TLS with the system's root certificates, redirects under
//! Qt 6's default `NoLessSafeRedirectPolicy` (at most 50), Basic
//! authentication from credentials in the URL, and gzip/deflate decoding.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use base64::Engine;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;

use crate::http::{self, Method, ResponseParser};
use qtcompat::url::QUrl;

/// `QHttpNetworkConnectionPrivate::defaultHttpChannelCount`.
const CHANNELS_PER_HOST: usize = 6;
/// `QNetworkRequest::maximumRedirectsAllowed()` default.
const MAX_REDIRECTS: u32 = 50;

/// What a finished reply carries to the log: Qt's `HttpStatusCodeAttribute`
/// (0 when there was no HTTP response) and `readAll()` as UTF-8.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// Status.
    pub status: i32,
    /// Body.
    pub body: String,
}

impl Reply {
    fn network_error() -> Self {
        Reply {
            status: 0,
            body: String::new(),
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
}

#[derive(Default)]
struct Pool {
    idle: Vec<Connection>,
    channels: Option<Arc<Semaphore>>,
}

/// One per `HttpRequest`, made on first use, like the original's
/// `QNetworkAccessManager`.
pub struct Client {
    pools: Mutex<HashMap<PoolKey, Pool>>,
    /// Basic credentials that a server accepted, sent unasked on later
    /// requests to the same host and port, as Qt's authentication cache does.
    auth_cache: Mutex<HashMap<PoolKey, String>>,
    accept_language: String,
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
            // ring rather than aws-lc-rs: no C toolchain beyond the system
            // compiler is needed on Windows and macOS
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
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
            pools: Mutex::new(HashMap::new()),
            auth_cache: Mutex::new(HashMap::new()),
            accept_language,
        }
    }

    fn channels(&self, key: &PoolKey) -> Arc<Semaphore> {
        let mut pools = self.pools.lock().unwrap();
        pools
            .entry(key.clone())
            .or_default()
            .channels
            .get_or_insert_with(|| Arc::new(Semaphore::new(CHANNELS_PER_HOST)))
            .clone()
    }

    fn take_idle(&self, key: &PoolKey) -> Option<Connection> {
        self.pools.lock().unwrap().get_mut(key)?.idle.pop()
    }

    fn put_idle(&self, key: &PoolKey, conn: Connection) {
        self.pools
            .lock()
            .unwrap()
            .entry(key.clone())
            .or_default()
            .idle
            .push(conn);
    }

    async fn connect(key: &PoolKey) -> std::io::Result<Connection> {
        let tcp = TcpStream::connect((key.host.as_str(), key.port)).await?;
        tcp.set_nodelay(true).ok();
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
                    if parser.feed(&buf[..n]).is_err() {
                        return Err(false);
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

    /// Send one request on a pooled or new connection. A reused connection
    /// that the server already closed is retried once on a new one, as
    /// Qt's channel reconnect does.
    async fn send_once(&self, key: &PoolKey, request: &[u8]) -> Outcome {
        let channels = self.channels(key);
        let _permit = channels
            .acquire_owned()
            .await
            .expect("semaphore never closes");
        let mut attempts = 0;
        loop {
            attempts += 1;
            let (mut conn, reused) = match self.take_idle(key) {
                Some(c) => (c, true),
                None => match Self::connect(key).await {
                    Ok(c) => (c, false),
                    Err(_) => return Outcome::Failed,
                },
            };
            match Self::exchange(&mut conn, request).await {
                Ok((head, body, reusable)) => {
                    if reusable {
                        self.put_idle(key, conn);
                    }
                    return Outcome::Done(head, body);
                }
                Err(retryable) => {
                    if reused && retryable && attempts < 3 {
                        continue;
                    }
                    return Outcome::Failed;
                }
            }
        }
    }

    /// Perform a GET or POST and follow it to its final reply.
    pub async fn execute(&self, method: Method, url: QUrl, body: Option<Vec<u8>>) -> Reply {
        let mut method = method;
        let mut url = url;
        let mut body = body;
        let mut redirects_left = MAX_REDIRECTS;
        let mut tried_auth = false;
        let mut authorization: Option<String> = None;
        loop {
            let scheme = url.scheme().to_string();
            if !url.is_valid() || (scheme != "http" && scheme != "https") {
                return Reply::network_error();
            }
            let tls = scheme == "https";
            let host = url.host();
            if host.is_empty() {
                return Reply::network_error();
            }
            let key = PoolKey {
                tls,
                host,
                port: url.port_or(if tls { 443 } else { 80 }),
            };
            if authorization.is_none() {
                authorization = self.auth_cache.lock().unwrap().get(&key).cloned();
            }
            let request = http::encode_request(
                method,
                &url,
                body.as_deref(),
                &self.accept_language,
                authorization.as_deref(),
            );
            let (head, raw_body) = match self.send_once(&key, &request).await {
                Outcome::Done(head, raw_body) => (head, raw_body),
                Outcome::Failed => return Reply::network_error(),
            };
            let status = head.status as i32;
            if tried_auth && status != 401 {
                if let Some(auth) = &authorization {
                    self.auth_cache
                        .lock()
                        .unwrap()
                        .insert(key.clone(), auth.clone());
                }
            }

            // 401 with credentials in the URL: answer a Basic challenge once
            if status == 401 && !tried_auth {
                if let Some((user, password)) = url.credentials() {
                    let challenge = head.header_joined("www-authenticate").unwrap_or_default();
                    if challenge.to_ascii_lowercase().contains("basic") {
                        tried_auth = true;
                        let token = base64::engine::general_purpose::STANDARD
                            .encode(format!("{user}:{password}"));
                        authorization = Some(format!("Basic {token}"));
                        continue;
                    }
                }
            }

            if matches!(status, 301 | 302 | 303 | 305 | 307 | 308) {
                let Some(location) = head.header("location") else {
                    return Reply {
                        status,
                        body: String::new(),
                    };
                };
                let mut target = QUrl::from_encoded(location.as_bytes());
                if !target.is_valid() {
                    return Reply {
                        status,
                        body: String::new(),
                    };
                }
                if redirects_left == 0 {
                    return Reply {
                        status,
                        body: String::new(),
                    };
                }
                if target.is_relative() {
                    target = url.resolved(&target);
                }
                if target.scheme() != "http" && target.scheme() != "https" {
                    return Reply {
                        status,
                        body: String::new(),
                    };
                }
                // NoLessSafeRedirectPolicy
                if url.scheme() == "https" && target.scheme() == "http" {
                    return Reply {
                        status,
                        body: String::new(),
                    };
                }
                redirects_left -= 1;
                if !(status == 307 || status == 308) {
                    method = Method::Get;
                    body = None;
                }
                url = target;
                // credentials belong to the challenge they answered
                authorization = None;
                tried_auth = false;
                continue;
            }

            let decoded = match head.header("content-encoding") {
                Some(enc) => match http::decompress(enc, &raw_body) {
                    Some(d) => d,
                    None => {
                        return Reply {
                            status,
                            body: String::new(),
                        }
                    }
                },
                None => raw_body,
            };
            return Reply {
                status,
                body: http::body_text(&decoded),
            };
        }
    }
}
