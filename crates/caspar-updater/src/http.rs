//! The little of QNetworkAccessManager this crate relies on, behind a trait so
//! the logic can be driven by a scripted server in tests.
//!
//! What is kept from Qt:
//! - redirects are followed and only the final body is delivered;
//! - an HTTP status of 400 or more is an error, with Qt's wording
//!   (`"Error transferring <url> - server replied: <reason>"`);
//! - a transfer timeout is an inactivity limit, not a total one, and ends the
//!   request as "Operation canceled" the way Qt's does.

use std::time::Duration;

use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use futures_util::StreamExt;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub url: String,
    /// In the order the original sets them.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// `QNetworkRequest::setTransferTimeout`, in Qt's sense: no data for this
    /// long ends the request.
    pub transfer_timeout: Option<Duration>,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Request {
            method: "GET".into(),
            url: url.into(),
            ..Request::default()
        }
    }

    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub type Body = BoxStream<'static, Result<Vec<u8>, String>>;

pub struct Response {
    pub status: u16,
    pub reason: String,
    pub content_length: Option<u64>,
    pub body: Body,
}

/// Sends a request. Err is a transport failure (no response at all), with the
/// text Qt's errorString() would give as near as can be told.
pub trait Http: Send + Sync {
    fn send(&self, request: Request) -> BoxFuture<'static, Result<Response, String>>;
}

/// A finished reply, read whole: what the original's `finished` handlers see.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    /// `HttpStatusCodeAttribute`: 0 when there was no response.
    pub status: u16,
    pub body: Vec<u8>,
    /// `reply->error() != NoError`, with `errorString()`.
    pub error: Option<String>,
}

pub fn qt_http_error(url: &str, reason: &str) -> String {
    format!("Error transferring {url} - server replied: {reason}")
}

pub const OPERATION_CANCELED: &str = "Operation canceled";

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

    let error = (response.status >= 400).then(|| qt_http_error(&url, &response.reason));
    Reply {
        status: response.status,
        body,
        error,
    }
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
    pub fn new() -> Self {
        ReqwestHttp {
            // reqwest sets no User-Agent of its own; every request here names one.
            client: reqwest::Client::builder()
                .build()
                .expect("a client with default settings"),
        }
    }
}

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
            Ok(Response {
                status: status.as_u16(),
                reason: status.canonical_reason().unwrap_or("").to_string(),
                content_length: response.content_length(),
                body: response
                    .bytes_stream()
                    .map(|chunk| chunk.map(|b| b.to_vec()).map_err(describe_error))
                    .boxed(),
            })
        })
    }
}

/// Qt's wording for the transport failures an operator actually meets.
fn describe_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        return OPERATION_CANCELED.to_string();
    }
    if error.is_connect() {
        let text = format!("{error:?}");
        if text.contains("dns") || text.contains("resolve") || text.contains("lookup") {
            let host = error
                .url()
                .and_then(|u| u.host_str().map(str::to_string))
                .unwrap_or_default();
            return format!("Host {host} not found");
        }
        return "Connection refused".to_string();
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
    pub struct Route {
        pub method: String,
        pub url_prefix: String,
        pub status: u16,
        pub body: Vec<u8>,
        /// Served in chunks of this size, to exercise streaming.
        pub chunk: usize,
    }

    #[derive(Clone, Default)]
    pub struct ScriptedHttp {
        pub routes: Arc<Mutex<Vec<Route>>>,
        pub requests: Arc<Mutex<Vec<Request>>>,
    }

    impl ScriptedHttp {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn route(&self, method: &str, url_prefix: &str, status: u16, body: impl Into<Vec<u8>>) {
            self.routes.lock().unwrap().push(Route {
                method: method.into(),
                url_prefix: url_prefix.into(),
                status,
                body: body.into(),
                chunk: 4096,
            });
        }

        pub fn clear_routes(&self) {
            self.routes.lock().unwrap().clear();
        }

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
                    body: futures_util::stream::iter(chunks).boxed(),
                })
            })
        }
    }
}
