//! The tool's `QNetworkAccessManager`: one request in, one reply out.
//!
//! The rest of the crate sees only [`Http`], so the conversation with a client,
//! a relay or GitHub is tested against a local server, and the real thing is
//! [`Network`] (ureq).

use std::io::Read;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
/// An HTTP request, as the push tool builds it.
pub struct Request {
    /// The method, such as `GET` or `PUT`.
    pub method: String,
    /// The full URL.
    pub url: String,
    /// Headers in the order set.
    pub headers: Vec<(String, String)>,
    /// The body, if there is one.
    pub body: Option<Vec<u8>>,
}

impl Request {
    /// A `method` request to `url` with no headers and no body.
    pub fn new(method: &str, url: impl Into<String>) -> Self {
        Self {
            method: method.to_string(),
            url: url.into(),
            headers: Vec::new(),
            body: None,
        }
    }

    /// `setRawHeader`: a second set of the same header replaces the first.
    pub fn header(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        if let Some(existing) = self
            .headers
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            existing.1 = value;
        } else {
            self.headers.push((name.to_string(), value));
        }
    }

    /// The value of header `name`, matched without case.
    pub fn get_header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Adds the target's authorisation headers.
    pub fn authorised(mut self, target: &crate::target::PushTarget) -> Self {
        for (name, value) in target.auth_headers() {
            self.header(name, value);
        }
        self
    }

    /// Sets the body and its `Content-Type`.
    pub fn with_body(mut self, content_type: &str, body: Vec<u8>) -> Self {
        self.header("Content-Type", content_type);
        self.body = Some(body);
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
/// What came back for a [`Request`].
pub struct Reply {
    /// `HttpStatusCodeAttribute`: 0 when no HTTP answer came at all.
    pub status: u16,
    /// The HTTP reason phrase.
    pub reason: String,
    /// The response body.
    pub body: Vec<u8>,
    /// Set when the transfer itself failed: no connection, a timeout.
    pub transport_error: Option<String>,
    /// The URL the request went to, for error messages.
    pub url: String,
}

impl Reply {
    /// `reply->error() != QNetworkReply::NoError`. Qt counts any 4xx or 5xx as
    /// an error as well as a failed transfer.
    pub fn is_error(&self) -> bool {
        self.transport_error.is_some() || self.status >= 400 || self.status == 0
    }

    /// `reply->errorString()`, worded as Qt words it.
    pub fn error_string(&self) -> String {
        if let Some(error) = &self.transport_error {
            return error.clone();
        }
        if self.status >= 400 {
            return format!(
                "Error transferring {} - server replied: {}",
                self.url, self.reason
            );
        }
        "Unknown error".to_string()
    }
}

/// Sends requests: the real network, or a script in tests.
pub trait Http: Send + Sync {
    /// Sends `request` and waits for the whole reply.
    fn send(&self, request: Request) -> Reply;
}

/// The real network.
pub struct Network {
    agent: ureq::Agent,
}

impl Default for Network {
    fn default() -> Self {
        Self::new()
    }
}

impl Network {
    /// A client with the original's 20 s inactivity timeout.
    pub fn new() -> Self {
        // A machine without a certificate store still starts, as Qt does;
        // only an https request then fails, naming the certificate.
        Self::with_tls(qtcompat::network::client_config_or_untrusting().0)
    }

    /// [`Network::new`] with its own TLS configuration (tests trust a test CA).
    pub fn with_tls(tls: qtcompat::network::ClientConfig) -> Self {
        // An INACTIVITY timeout rather than a deadline, as the original's
        // setTransferTimeout(20000): a transfer still delivering bytes is left
        // alone however long it takes, and one that has stopped is cut.
        let idle = Duration::from_secs(20);
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(idle)
            .timeout_read(idle)
            .timeout_write(idle)
            // Certificates are checked against what the system trusts, as Qt
            // does, and a refusal names Qt's reason.
            .tls_config(std::sync::Arc::new(tls))
            // Redirects are followed below, by Qt's rules.
            .redirects(0)
            .build();
        Self { agent }
    }

    /// One request, no redirects followed: the response, or Qt's text for
    /// a failed transfer.
    fn send_once(&self, request: &Request) -> Result<ureq::Response, String> {
        let mut call = self.agent.request(&request.method, &request.url);

        // Qt's own defaults, where the caller set none.
        if request.get_header("User-Agent").is_none() {
            call = call.set("User-Agent", "Mozilla/5.0");
        }
        // Qt names a type for a POST that has none, and says so on stderr.
        if request.method == "POST" && request.get_header("Content-Type").is_none() {
            call = call.set("Content-Type", "application/x-www-form-urlencoded");
        }
        for (name, value) in &request.headers {
            call = call.set(name, value);
        }

        let result = match &request.body {
            Some(body) => call.send_bytes(body),
            None => call.call(),
        };
        match result {
            Ok(response) | Err(ureq::Error::Status(_, response)) => Ok(response),
            Err(ureq::Error::Transport(transport)) => {
                Err(transport_message(&transport, &request.url))
            }
        }
    }
}

impl Http for Network {
    fn send(&self, request: Request) -> Reply {
        let mut reply = Reply {
            url: request.url.clone(),
            ..Default::default()
        };
        let mut current = request;
        let mut followed = 0;
        let response = loop {
            let response = match self.send_once(&current) {
                Ok(response) => response,
                Err(error) => {
                    reply.transport_error = Some(error);
                    return reply;
                }
            };
            let status = response.status();
            if !qtcompat::network::is_redirect_status(status) {
                break response;
            }
            // Qt fails a redirect without a usable Location rather than
            // handing the 3xx back as an answer.
            let Some(location) = response.header("Location").filter(|l| !l.is_empty()) else {
                reply.status = status;
                reply.reason = response.status_text().to_string();
                reply.transport_error =
                    Some(qtcompat::network::UNKNOWN_PROTOCOL_SPECIFIED.to_string());
                return reply;
            };
            let location = location.to_string();
            // QNetworkAccessManager follows redirects itself (Qt 6's default
            // NoLessSafeRedirectPolicy), keeping the headers set.
            let from = qtcompat::url::QUrl::parse(&current.url);
            let to = from.resolved(&qtcompat::url::QUrl::parse(&location));
            // parseRedirectResponse: only an http or https target is followed.
            if !matches!(to.scheme(), "http" | "https") {
                reply.status = status;
                reply.reason = response.status_text().to_string();
                reply.transport_error =
                    Some(qtcompat::network::UNKNOWN_PROTOCOL_SPECIFIED.to_string());
                return reply;
            }
            if let Some(refused) =
                qtcompat::network::redirect_refused(followed, from.scheme(), to.scheme())
            {
                reply.status = status;
                reply.reason = response.status_text().to_string();
                reply.transport_error = Some(refused.to_string());
                return reply;
            }
            followed += 1;
            let method = qtcompat::network::redirect_method(&current.method, status).to_string();
            if method != current.method {
                current.body = None;
                current
                    .headers
                    .retain(|(n, _)| !n.eq_ignore_ascii_case("Content-Type"));
            }
            current.method = method;
            current.url = to.to_encoded();
            // Qt's "Error transferring <url>" names the request that failed.
            reply.url = current.url.clone();
        };

        reply.status = response.status();
        reply.reason = response.status_text().to_string();
        let mut body = Vec::new();
        if let Err(error) = response.into_reader().read_to_end(&mut body) {
            reply.transport_error =
                Some(qtcompat::network::error_string(&error).unwrap_or_else(|| error.to_string()));
        }
        reply.body = body;
        reply
    }
}

/// The nearest `QNetworkReply::errorString()` for a failed transfer.
fn transport_message(transport: &ureq::Transport, url: &str) -> String {
    use ureq::ErrorKind;

    if let Some(text) = qtcompat::network::error_string(transport) {
        return text;
    }
    let host = transport
        .url()
        .and_then(|u| u.host_str().map(str::to_string))
        .or_else(|| {
            url.split("://")
                .nth(1)
                .map(|rest| rest.split(['/', ':', '?']).next().unwrap_or("").to_string())
        })
        .unwrap_or_default();

    match transport.kind() {
        ErrorKind::Dns => qtcompat::network::host_not_found(&host),
        ErrorKind::ConnectionFailed => qtcompat::network::CONNECTION_REFUSED.to_string(),
        // An answer that is not HTTP.
        ErrorKind::BadStatus | ErrorKind::BadHeader => {
            qtcompat::network::CONNECTION_CLOSED.to_string()
        }
        ErrorKind::InvalidUrl | ErrorKind::UnknownScheme => {
            qtcompat::network::protocol_unknown(url.split(':').next().unwrap_or(""))
        }
        _ => transport.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: push/errorstring-wording
    #[test]
    fn failures_are_worded_as_qt_words_them() {
        let refused = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = refused.local_addr().unwrap().port();
        drop(refused);
        let reply = Network::new().send(Request::new("GET", format!("http://127.0.0.1:{port}/")));
        assert_eq!(reply.status, 0);
        assert_eq!(reply.error_string(), "Connection refused");

        let reply = Network::new().send(Request::new("GET", "http://no-such-host.invalid/"));
        assert_eq!(reply.error_string(), "Host no-such-host.invalid not found");

        let reply = Reply {
            status: 503,
            reason: "Service Unavailable".into(),
            url: "http://r/x".into(),
            ..Reply::default()
        };
        assert_eq!(
            reply.error_string(),
            "Error transferring http://r/x - server replied: Service Unavailable"
        );
        assert_eq!(
            qtcompat::network::error_string(&std::io::Error::from(std::io::ErrorKind::TimedOut))
                .as_deref(),
            Some("Operation canceled")
        );
    }

    #[test]
    fn io_errors_are_worded_as_qt_words_them() {
        let word =
            |kind| qtcompat::network::error_string(&std::io::Error::from(kind)).unwrap_or_default();
        assert_eq!(word(std::io::ErrorKind::WouldBlock), "Operation canceled");
        assert_eq!(
            word(std::io::ErrorKind::ConnectionRefused),
            "Connection refused"
        );
        assert_eq!(
            word(std::io::ErrorKind::ConnectionReset),
            "Connection closed"
        );
        assert_eq!(
            qtcompat::network::error_string(&std::io::Error::other("odd")),
            None
        );
        let reply = Network::new().send(Request::new("GET", "ftp://127.0.0.1/x"));
        assert_eq!(reply.error_string(), "Protocol \"ftp\" is unknown");
        assert_eq!(reply.url, "ftp://127.0.0.1/x");
    }

    /// One request read off a socket: its head, lowercased.
    fn request_head(send: impl FnOnce(String) + Send + 'static) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://127.0.0.1:{}/x",
            listener.local_addr().unwrap().port()
        );
        let client = std::thread::spawn(move || send(url));
        let (mut socket, _) = listener.accept().unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") && socket.read(&mut byte).unwrap() == 1 {
            head.push(byte[0]);
        }
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
            .unwrap();
        client.join().unwrap();
        String::from_utf8(head).unwrap().to_ascii_lowercase()
    }

    #[test]
    fn a_post_without_a_type_gets_qt_s_default() {
        let head = request_head(|url| {
            let request = Request {
                body: Some(b"a=1".to_vec()),
                ..Request::new("POST", url.clone())
            };
            let reply = Network::new().send(request);
            assert_eq!(reply.url, url);
            assert_eq!(reply.body, b"ok");
        });
        assert!(
            head.contains("content-type: application/x-www-form-urlencoded"),
            "{head}"
        );
        assert!(head.contains("user-agent: mozilla/5.0"), "{head}");
        let head = request_head(|url| {
            Network::new().send(Request::new("GET", url));
        });
        assert!(!head.contains("content-type"), "{head}");
        let head = request_head(|url| {
            let mut request = Request::new("POST", url);
            request.header("Content-Type", "text/plain");
            request.header("User-Agent", "Push");
            Network::new().send(request);
        });
        assert!(
            head.contains("content-type: text/plain") && !head.contains("x-www-form"),
            "{head}"
        );
        assert!(
            head.contains("user-agent: push") && !head.contains("mozilla"),
            "{head}"
        );
    }
}
