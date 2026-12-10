//! Web items to an IPv6 server (work item 297): `http://[::1]:port/` reaches
//! a server listening on `::1` only, with the Host header Qt writes
//! (`[::1]:port`). Skipped where the loopback has no IPv6.

use caspar_web::client::Client;
use caspar_web::http::Method;
use qtcompat::url::QUrl;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_ipv6_literal_url_reaches_the_server() {
    let listener = match TcpListener::bind("[::1]:0").await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("no IPv6 on this machine's loopback ({error}); skipped");
            return;
        }
    };
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).await.unwrap();
            head.push(byte[0]);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nv6")
            .await
            .unwrap();
        String::from_utf8(head).unwrap()
    });
    let client = Client::with_accept_language("en,*".into()).with_proxies(Arc::new(|_| None));
    let reply = client
        .execute(
            Method::Get,
            QUrl::parse(&format!("http://[::1]:{port}/item")),
            None,
        )
        .await;
    assert_eq!((reply.status, reply.body.as_str()), (200, "v6"));
    let head = server.await.unwrap();
    assert!(
        head.starts_with(&format!("GET /item HTTP/1.1\r\nHost: [::1]:{port}\r\n")),
        "{head}"
    );
}
