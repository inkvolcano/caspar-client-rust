//! Transport failures read as `QNetworkReply::errorString()` does in Qt 6.4.2,
//! with the status Qt reports beside them: every case of
//! `oracle/network/cases.txt` against
//! `crates/qtcompat/tests/golden/network.golden`.

use caspar_push::http::{Http, Network, Request};
use qtcompat::network::testing;

/// OpenSSL's own words for a handshake that failed on something other than
/// the certificate; only Qt's prefix is kept.
const OPENSSL_TEXT: &[&str] = &["tls_to_plain_http"];

// difference: push/errorstring-wording
#[test]
fn transport_failures_read_as_qt_reads_them() {
    let golden = testing::golden();
    let network = Network::with_tls(testing::client_config());
    let mut mismatches = Vec::new();
    for (name, url) in testing::start() {
        let reply = network.send(Request::new("GET", &url));
        let got = if reply.is_error() {
            reply.error_string()
        } else {
            "ok".to_string()
        };
        let want = &golden[&name];
        let same_text = if OPENSSL_TEXT.contains(&name.as_str()) {
            let prefix = "SSL handshake failed: Error during SSL handshake: ";
            want.error.starts_with(prefix) && got.starts_with(prefix)
        } else {
            got == want.error
        };
        if !same_text || reply.status != want.status {
            mismatches.push(format!(
                "{name}: got {got:?} ({}), Qt {:?} ({})",
                reply.status, want.error, want.status
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// With no certificate store the tool still starts, as Qt does, and an
/// https request names the certificate. Captured from Qt 6.4.2 run with
/// `SSL_CERT_FILE`/`SSL_CERT_DIR` pointing at an empty folder and no extra CA.
#[test]
fn an_empty_certificate_store_refuses_as_qt_does() {
    let network = Network::with_tls(qtcompat::network::untrusting_config());
    let qt = [
        ("tls_good", "SSL handshake failed: The issuer certificate of a locally looked up certificate could not be found"),
        ("tls_self_signed", "SSL handshake failed: The certificate is self-signed, and untrusted"),
        ("tls_wrong_host", "SSL handshake failed: The host name did not match any of the valid hosts for this certificate"),
    ];
    let servers = testing::start();
    for (name, want) in qt {
        let url = &servers.iter().find(|(n, _)| n == name).unwrap().1;
        let reply = network.send(Request::new("GET", url));
        assert!(reply.is_error(), "{name}");
        assert_eq!(reply.error_string(), want, "{name}");
    }
}

/// An HTTP error after a redirect names the URL that failed, as Qt does.
#[test]
fn an_error_after_a_redirect_names_the_redirect_target() {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(2) {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let answer = if first.contains(" /a ") {
                "HTTP/1.1 302 Found\r\nLocation: /b\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            } else {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            };
            stream.write_all(answer.as_bytes()).unwrap();
        }
    });
    let reply = Network::new().send(Request::new("GET", format!("http://127.0.0.1:{port}/a")));
    assert_eq!(
        reply.error_string(),
        format!("Error transferring http://127.0.0.1:{port}/b - server replied: Not Found")
    );
}
