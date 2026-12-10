//! Requests through a proxy, as Qt 6 sends them when the system names one
//! (`qtcompat::proxy`; which proxy is picked is pinned in
//! `crates/qtcompat/tests/proxy.rs`). The expected bytes are what Qt 6.4
//! wrote to a recording proxy (`oracle/network_env`), with the release
//! builds' Accept-Encoding.

use std::sync::{Arc, Mutex};

use caspar_web::client::{Client, ProxyPicker};
use caspar_web::http::Method;
use qtcompat::proxy::{Proxy, ProxyKind};
use qtcompat::url::QUrl;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn through(kind: ProxyKind, port: u16) -> ProxyPicker {
    Arc::new(move |_| Some(Proxy::new(kind, "127.0.0.1", port)))
}

/// A proxy with `alice` / `s3cret` (from `http://alice:s3cret@...` in the
/// environment).
fn through_with_login(kind: ProxyKind, port: u16) -> ProxyPicker {
    Arc::new(move |_| {
        let mut proxy = Proxy::new(kind, "127.0.0.1", port);
        proxy.user = "alice".into();
        proxy.password = "s3cret".into();
        Some(proxy)
    })
}

async fn read_head(stream: &mut tokio::net::TcpStream) -> String {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).await.unwrap() == 0 {
            break;
        }
        head.push(byte[0]);
    }
    String::from_utf8(head).unwrap()
}

/// A proxy that answers every request itself and keeps what it was sent.
async fn recording_proxy(answer: &'static [u8]) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = seen.clone();
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let head = read_head(&mut stream).await;
            keep.lock().unwrap().push(head);
            let _ = stream.write_all(answer).await;
            let _ = stream.shutdown().await;
        }
    });
    (port, seen)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn plain_http_names_the_whole_url_to_an_http_proxy() {
    let (port, seen) = recording_proxy(
        b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\nvia proxy",
    )
    .await;
    let client =
        Client::with_accept_language("en,*".into()).with_proxies(through(ProxyKind::Http, port));
    let reply = client
        .execute(
            Method::Get,
            QUrl::parse("http://example.com:8080/a%20b?x=1"),
            None,
        )
        .await;
    assert_eq!((reply.status, reply.body.as_str()), (200, "via proxy"));
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        ["GET http://example.com:8080/a%20b?x=1 HTTP/1.1\r\nHost: example.com:8080\r\nConnection: Keep-Alive\r\nAccept-Encoding: gzip, deflate\r\nAccept-Language: en,*\r\nUser-Agent: Mozilla/5.0\r\n\r\n"]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn https_asks_the_http_proxy_for_a_tunnel_and_fails_when_refused() {
    let (port, seen) =
        recording_proxy(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n").await;
    let client =
        Client::with_accept_language("en,*".into()).with_proxies(through(ProxyKind::Http, port));
    let reply = client
        .execute(Method::Get, QUrl::parse("https://example.com/z"), None)
        .await;
    // No HTTP response from the server itself: status 0, as QNetworkReply's
    // ProxyConnectionRefused-style errors leave it.
    assert_eq!((reply.status, reply.body.as_str()), (0, ""));
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        ["CONNECT example.com:443 HTTP/1.1\r\nProxy-Connection: keep-alive\r\nHost: example.com\r\nUser-Agent: Mozilla/5.0\r\n\r\n"]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn socks5_carries_the_request_to_the_server() {
    // The server.
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin_port = origin.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut stream, _) = origin.accept().await.unwrap();
        let head = read_head(&mut stream).await;
        assert!(
            head.starts_with("GET /s HTTP/1.1\r\nHost: caspar-graphics:"),
            "{head}"
        );
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nsocks5")
            .await
            .unwrap();
    });
    // A SOCKS 5 proxy that resolves "caspar-graphics" to the server.
    let socks = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socks_port = socks.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::<u8>::new()));
    let keep = asked.clone();
    tokio::spawn(async move {
        let (mut client, _) = socks.accept().await.unwrap();
        let mut greeting = [0u8; 3];
        client.read_exact(&mut greeting).await.unwrap();
        assert_eq!(greeting, [5, 1, 0]);
        client.write_all(&[5, 0]).await.unwrap();
        let mut head = [0u8; 5];
        client.read_exact(&mut head).await.unwrap();
        let mut rest = vec![0u8; usize::from(head[4]) + 2];
        client.read_exact(&mut rest).await.unwrap();
        keep.lock().unwrap().extend(head.iter().chain(rest.iter()));
        client
            .write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0])
            .await
            .unwrap();
        let mut server = tokio::net::TcpStream::connect(("127.0.0.1", origin_port))
            .await
            .unwrap();
        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
    });
    let client = Client::with_accept_language("en,*".into())
        .with_proxies(through(ProxyKind::Socks5, socks_port));
    let reply = client
        .execute(
            Method::Get,
            QUrl::parse(&format!("http://caspar-graphics:{origin_port}/s")),
            None,
        )
        .await;
    assert_eq!((reply.status, reply.body.as_str()), (200, "socks5"));
    let mut expected = vec![5, 1, 0, 3, 15];
    expected.extend(b"caspar-graphics");
    expected.extend(origin_port.to_be_bytes());
    assert_eq!(*asked.lock().unwrap(), expected);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_proxy_goes_straight_to_the_server() {
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = origin.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut stream, _) = origin.accept().await.unwrap();
        let head = read_head(&mut stream).await;
        assert!(head.starts_with("GET /d HTTP/1.1\r\n"), "{head}");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\ndirect")
            .await
            .unwrap();
    });
    let client = Client::with_accept_language("en,*".into()).with_proxies(Arc::new(|_| None));
    let reply = client
        .execute(
            Method::Get,
            QUrl::parse(&format!("http://127.0.0.1:{port}/d")),
            None,
        )
        .await;
    assert_eq!((reply.status, reply.body.as_str()), (200, "direct"));
}

// Review of PR 297: a proxy's user name and password are sent. Qt answers
// the proxy's 407 with them; the port sends Basic credentials with the
// first request (see caspar-web DIFFERENCES.md).
// difference: web/proxy-credentials-sent-first
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn proxy_credentials_go_with_plain_http_and_the_tunnel() {
    let (port, seen) =
        recording_proxy(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await;
    let client = Client::with_accept_language("en,*".into())
        .with_proxies(through_with_login(ProxyKind::Http, port));
    let reply = client
        .execute(Method::Get, QUrl::parse("http://example.com/p"), None)
        .await;
    assert_eq!(reply.status, 200);
    let _ = client
        .execute(Method::Get, QUrl::parse("https://example.com/t"), None)
        .await;
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        [
            "GET http://example.com/p HTTP/1.1\r\nHost: example.com\r\nConnection: Keep-Alive\r\nAccept-Encoding: gzip, deflate\r\nAccept-Language: en,*\r\nUser-Agent: Mozilla/5.0\r\nProxy-Authorization: Basic YWxpY2U6czNjcmV0\r\n\r\n",
            "CONNECT example.com:443 HTTP/1.1\r\nProxy-Connection: keep-alive\r\nHost: example.com\r\nUser-Agent: Mozilla/5.0\r\nProxy-Authorization: Basic YWxpY2U6czNjcmV0\r\n\r\n",
        ]
    );
}

// QSocks5SocketEngine offers only the password method when the proxy has
// credentials and sends them as RFC 1929 asks.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn socks5_logs_in_with_the_proxy_s_credentials() {
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin_port = origin.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut stream, _) = origin.accept().await.unwrap();
        read_head(&mut stream).await;
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nlogin")
            .await
            .unwrap();
    });
    let socks = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socks_port = socks.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::<u8>::new()));
    let keep = asked.clone();
    tokio::spawn(async move {
        let (mut client, _) = socks.accept().await.unwrap();
        let mut greeting = [0u8; 3];
        client.read_exact(&mut greeting).await.unwrap();
        client.write_all(&[5, 2]).await.unwrap();
        let mut login = vec![0u8; 2 + 5 + 1 + 6];
        client.read_exact(&mut login).await.unwrap();
        keep.lock()
            .unwrap()
            .extend(greeting.iter().chain(login.iter()));
        client.write_all(&[1, 0]).await.unwrap();
        let mut head = [0u8; 4];
        client.read_exact(&mut head).await.unwrap();
        let mut rest = vec![0u8; 4 + 2];
        client.read_exact(&mut rest).await.unwrap();
        client
            .write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0])
            .await
            .unwrap();
        let mut server = tokio::net::TcpStream::connect(("127.0.0.1", origin_port))
            .await
            .unwrap();
        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
    });
    let client = Client::with_accept_language("en,*".into())
        .with_proxies(through_with_login(ProxyKind::Socks5, socks_port));
    let reply = client
        .execute(
            Method::Get,
            QUrl::parse(&format!("http://127.0.0.1:{origin_port}/s")),
            None,
        )
        .await;
    assert_eq!((reply.status, reply.body.as_str()), (200, "login"));
    let mut expected = vec![5, 1, 2, 1, 5];
    expected.extend(b"alice");
    expected.push(6);
    expected.extend(b"s3cret");
    assert_eq!(*asked.lock().unwrap(), expected);
}
