//! `QNetworkReply::errorString()` for a request that got no HTTP answer, in
//! Qt's words, from a reqwest error.
//!
//! The words are Qt 6.4's (`QHttpNetworkConnectionPrivate::errorDetail`,
//! the socket engine and the OpenSSL backend's `QSslError` texts), checked
//! with a `QNetworkAccessManager` against the same failures the tests below
//! make: a refused port, an unknown host, a peer that closes, a peer that
//! stays silent past the transfer timeout, TLS to a plain server, and
//! certificates that do not verify.

use std::error::Error as _;

/// What `reply->errorString()` says for `error`.
pub fn reply_error_string(error: &reqwest::Error) -> String {
    // `setTransferTimeout`: Qt aborts the reply.
    if error.is_timeout() {
        return "Operation canceled".to_string();
    }
    if error.is_redirect() {
        // A redirect the Qt policy refused names its own reason.
        let mut source = error.source();
        while let Some(e) = source {
            if let Some(crate::RedirectRefused(text)) = e.downcast_ref() {
                return text.to_string();
            }
            source = e.source();
        }
        return "Too many redirects".to_string();
    }
    let host = error
        .url()
        .and_then(|u| u.host_str())
        .unwrap_or("")
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    if error.is_builder() {
        if let Some(url) = error.url() {
            return format!("Protocol \"{}\" is unknown", url.scheme());
        }
    }
    let mut source = error.source();
    while let Some(e) = source {
        if let Some(tls) = e.downcast_ref::<rustls::Error>() {
            return format!("SSL handshake failed: {}", tls_error_string(tls));
        }
        // hyper-util's connector names a failed lookup "dns error".
        if e.to_string().starts_with("dns error") {
            return format!("Host {host} not found");
        }
        if let Some(io) = e.downcast_ref::<std::io::Error>() {
            // A wrapped error (TLS inside an I/O error inside another) is
            // the next link; `io::Error::source` would skip it.
            if let Some(inner) = io.get_ref() {
                source = Some(inner);
                continue;
            }
            if let Some(text) = io_error_string(io) {
                return text;
            }
        }
        source = e.source();
    }
    // A peer that answers with something other than HTTP, or hangs up
    // half way: Qt's channel reports the connection closed.
    if error.is_connect() || error.is_request() || error.is_body() || error.is_decode() {
        return "Connection closed".to_string();
    }
    // `QNetworkReply::UnknownNetworkError` with no detail.
    "Unknown error".to_string()
}

/// The socket's words for the errors a connection meets.
/// The reason Qt puts after "server replied: ": the phrase the server sent
/// on its status line (`QHttpNetworkReply::reasonPhrase`), which an HTTP/2
/// reply does not have.
pub fn reply_reason(reply: &reqwest::Response) -> String {
    if reply.version() >= reqwest::Version::HTTP_2 {
        return String::new();
    }
    // hyper keeps a phrase only where it is not the status's usual one.
    match reply.extensions().get::<hyper::ext::ReasonPhrase>() {
        Some(phrase) => String::from_utf8_lossy(phrase.as_bytes()).into_owned(),
        None => reply.status().canonical_reason().unwrap_or("").to_string(),
    }
}

fn io_error_string(error: &std::io::Error) -> Option<String> {
    use std::io::ErrorKind::*;
    Some(
        match error.kind() {
            ConnectionRefused => "Connection refused",
            // Reset, aborted or closed before a whole answer:
            // `RemoteHostClosedError`.
            ConnectionReset | ConnectionAborted | UnexpectedEof | BrokenPipe => "Connection closed",
            // ETIMEDOUT from connect: the socket engine's text, passed on as
            // `UnknownNetworkError`.
            TimedOut => "Connection timed out",
            NetworkUnreachable => "Network unreachable",
            HostUnreachable => "Host unreachable",
            _ => return None,
        }
        .to_string(),
    )
}

/// The first `QSslError` the OpenSSL backend reports, or its handshake
/// error text.
fn tls_error_string(error: &rustls::Error) -> String {
    use rustls::CertificateError::*;
    match error {
        rustls::Error::InvalidCertificate(cert) => match cert {
            Expired | ExpiredContext { .. } => "The certificate has expired".to_string(),
            NotValidYet | NotValidYetContext { .. } => {
                "The certificate is not yet valid".to_string()
            }
            Revoked => "The certificate has been revoked".to_string(),
            NotValidForName | NotValidForNameContext { .. } => {
                "The host name did not match any of the valid hosts for this certificate"
                    .to_string()
            }
            UnknownIssuer => {
                "The issuer certificate of a locally looked up certificate could not be found"
                    .to_string()
            }
            BadSignature | UnsupportedSignatureAlgorithmContext { .. } => {
                "The signature of the certificate is invalid".to_string()
            }
            InvalidPurpose | InvalidPurposeContext { .. } => {
                "The purpose of the certificate is invalid".to_string()
            }
            _ => "The certificate is invalid".to_string(),
        },
        other => format!("Error during SSL handshake: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    /// A local server that does `serve` with each connection.
    fn server(serve: fn(std::net::TcpStream)) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || serve(stream));
            }
        });
        port
    }

    fn get(url: &str, timeout: Option<Duration>) -> String {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut builder = reqwest::Client::builder().no_proxy();
            if let Some(t) = timeout {
                builder = builder.read_timeout(t);
            }
            let error = builder
                .build()
                .unwrap()
                .get(url)
                .send()
                .await
                .expect_err("a failure");
            reply_error_string(&error)
        })
    }

    // difference: sheets/error-texts-from-network
    #[test]
    fn the_reason_is_the_one_the_server_sent() {
        fn reason_of(serve: fn(std::net::TcpStream)) -> String {
            let port = server(serve);
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let reply = reqwest::Client::builder()
                    .no_proxy()
                    .build()
                    .unwrap()
                    .get(format!("http://127.0.0.1:{port}/"))
                    .send()
                    .await
                    .unwrap();
                reply_reason(&reply)
            })
        }
        fn answer(mut stream: std::net::TcpStream, line: &str) {
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(
                format!("{line}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes(),
            );
        }
        assert_eq!(
            reason_of(|s| answer(s, "HTTP/1.1 403 Forbidden")),
            "Forbidden"
        );
        assert_eq!(
            reason_of(|s| answer(s, "HTTP/1.1 403 The caller does not have permission")),
            "The caller does not have permission"
        );
        assert_eq!(reason_of(|s| answer(s, "HTTP/1.1 502 ")), "");
    }

    fn free_port() -> u16 {
        TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    // difference: sheets/error-texts-from-network
    #[test]
    fn network_failures_read_as_qt_words_them() {
        // Each expected text is what a Qt 6.4 QNetworkAccessManager said for
        // the same failure.
        assert_eq!(
            get(&format!("http://127.0.0.1:{}/", free_port()), None),
            "Connection refused"
        );
        assert_eq!(
            get("http://nonexistent.invalid/", None),
            "Host nonexistent.invalid not found"
        );
        let closes = server(|mut s| {
            let _ = s.read(&mut [0; 4096]);
        });
        assert_eq!(
            get(&format!("http://127.0.0.1:{closes}/"), None),
            "Connection closed"
        );
        let garbage = server(|mut s| {
            let _ = s.read(&mut [0; 4096]);
            let _ = s.write_all(b"NOT HTTP AT ALL\r\n\r\n");
        });
        assert_eq!(
            get(&format!("http://127.0.0.1:{garbage}/"), None),
            "Connection closed"
        );
        let silent = server(|s| {
            std::thread::sleep(Duration::from_secs(5));
            drop(s);
        });
        assert_eq!(
            get(
                &format!("http://127.0.0.1:{silent}/"),
                Some(Duration::from_millis(300))
            ),
            "Operation canceled"
        );
        let text = get(&format!("https://127.0.0.1:{garbage}/"), None);
        assert!(text.starts_with("SSL handshake failed: "), "{text}");
    }

    /// What the Sheets clients' redirect policy makes of `url`.
    fn get_following(url: &str) -> Result<u16, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            crate::qnam_sockets(reqwest::Client::builder())
                .no_proxy()
                .build()
                .unwrap()
                .get(url)
                .send()
                .await
                .map(|reply| reply.status().as_u16())
                .map_err(|error| reply_error_string(&error))
        })
    }

    /// `/N` redirects to `/N+1` up to `/60`; `/ftp` redirects to an ftp URL.
    fn redirect_chain(mut stream: std::net::TcpStream) {
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).unwrap_or(0);
        let request = String::from_utf8_lossy(&buf[..n]);
        let path = request.split(' ').nth(1).unwrap_or("/").to_string();
        let reply = match path.trim_start_matches('/') {
            "ftp" => "HTTP/1.1 302 Found\r\nLocation: ftp://127.0.0.1/x\r\n".to_string(),
            step => match step.parse::<u32>() {
                Ok(n) if n < 60 => format!("HTTP/1.1 302 Found\r\nLocation: /{}\r\n", n + 1),
                _ => "HTTP/1.1 200 OK\r\n".to_string(),
            },
        };
        let _ = stream
            .write_all(format!("{reply}Content-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
    }

    // Qt 6's NoLessSafeRedirectPolicy: 50 redirects followed, the 51st
    // refused, only http/https targets. https to http is refused by the same
    // qtcompat::network::redirect_refused, tested there.
    #[test]
    fn redirects_follow_qt_s_no_less_safe_policy() {
        let port = server(redirect_chain);
        assert_eq!(
            get_following(&format!("http://127.0.0.1:{port}/10")),
            Ok(200)
        );
        assert_eq!(
            get_following(&format!("http://127.0.0.1:{port}/9")),
            Err("Too many redirects".to_string())
        );
        assert_eq!(
            get_following(&format!("http://127.0.0.1:{port}/ftp")),
            Err("Unknown protocol specified".to_string())
        );
        assert_eq!(
            qtcompat::network::redirect_refused(1, "https", "http"),
            Some("Insecure redirect")
        );
    }

    #[test]
    fn certificate_failures_read_as_qt_s_ssl_errors() {
        use rustls::CertificateError as C;
        let cert = |e| {
            format!(
                "SSL handshake failed: {}",
                tls_error_string(&rustls::Error::InvalidCertificate(e))
            )
        };
        assert_eq!(
            cert(C::NotValidForName),
            "SSL handshake failed: The host name did not match any of the valid hosts for this certificate"
        );
        assert_eq!(
            cert(C::UnknownIssuer),
            "SSL handshake failed: The issuer certificate of a locally looked up certificate could not be found"
        );
        assert_eq!(
            cert(C::Expired),
            "SSL handshake failed: The certificate has expired"
        );
    }
}
