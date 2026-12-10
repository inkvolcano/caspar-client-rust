//! A proxy's user name and password (`http_proxy=http://user:pw@host:port`)
//! reach the proxy from the reqwest clients (updater, sheets): reqwest reads
//! them from `qtcompat::proxy::Proxy::url()` and sends Basic
//! `Proxy-Authorization`, where Qt answered the proxy's 407 with them.

use qtcompat::proxy::{Proxy, ProxyKind};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

// difference: web/proxy-credentials-sent-first
#[tokio::test]
async fn the_proxy_s_login_goes_with_the_request() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte).await.unwrap() == 0 {
                break;
            }
            head.push(byte[0]);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        String::from_utf8(head).unwrap()
    });
    let mut proxy = Proxy::new(ProxyKind::Http, "127.0.0.1", port);
    proxy.user = "al@ice".into();
    proxy.password = "s:cret".into();
    let url = proxy.url();
    let client = reqwest::Client::builder()
        .proxy(reqwest::Proxy::custom(move |_| Some(url.clone())))
        .build()
        .unwrap();
    let reply = client
        .get("http://updates.example/latest.json")
        .send()
        .await
        .unwrap();
    assert_eq!(reply.status(), 200);
    let head = seen.await.unwrap();
    assert!(
        head.starts_with("GET http://updates.example/latest.json HTTP/1.1\r\n"),
        "{head}"
    );
    assert!(
        head.lines()
            .any(|l| l.eq_ignore_ascii_case("proxy-authorization: Basic YWxAaWNlOnM6Y3JldA==")),
        "{head}"
    );
}
