//! Without CA certificates (no ca-certificates package) the HTTP client is
//! still made: plain HTTP works and HTTPS fails its certificate check, as in
//! the original's QNetworkAccessManager. Its own test binary, because it
//! points the process's certificate store at an empty file.
#![cfg(target_os = "linux")]

use caspar_updater::http::{Http, Request, ReqwestHttp};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[tokio::test]
async fn http_client_without_ca_certificates_does_not_panic() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty.pem");
    std::fs::write(&empty, "").unwrap();
    // The only test in this binary, so nothing else reads the store.
    std::env::set_var("SSL_CERT_FILE", &empty);
    std::env::set_var("SSL_CERT_DIR", dir.path());
    assert!(
        reqwest::Client::builder().build().is_err(),
        "the store should look empty to reqwest, or this test proves nothing"
    );

    let http = ReqwestHttp::new();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let _ = socket.read(&mut buf).await.unwrap();
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await
            .unwrap();
    });
    let reply = http
        .send(Request::get(format!("http://127.0.0.1:{port}/")))
        .await
        .expect("plain HTTP works without CA certificates");
    assert_eq!(reply.status, 200);
    server.await.unwrap();

    // An HTTPS server: refused (no TLS server here at all, but the request
    // must come back as an error, not a panic).
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    assert!(http
        .send(Request::get(format!("https://127.0.0.1:{port}/")))
        .await
        .is_err());
}
