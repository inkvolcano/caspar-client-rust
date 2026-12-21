//! The real HTTP client against a local socket: what goes on the wire, and
//! failures worded as Qt words them. Added by mutation testing (item 364).

use caspar_updater::http::{Http, Request, ReqwestHttp};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Serves one request; returns its head, lowercased.
async fn one_request(request: Request) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://127.0.0.1:{}/x",
        listener.local_addr().unwrap().port()
    );
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") && socket.read(&mut byte).await.unwrap() == 1 {
            head.push(byte[0]);
        }
        // The body too: closing with it unread resets the connection on
        // Windows, and the client loses the answer.
        let head = String::from_utf8(head).unwrap().to_ascii_lowercase();
        let length = head
            .lines()
            .find_map(|l| l.strip_prefix("content-length: "))
            .map_or(0, |n| n.parse().unwrap());
        socket.read_exact(&mut vec![0; length]).await.unwrap();
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await
            .unwrap();
        head
    });
    let request = Request { url, ..request };
    let response = ReqwestHttp::new().send(request).await.expect("answered");
    assert_eq!(response.status, 200);
    assert_eq!(response.content_length, Some(2));
    server.await.unwrap()
}

fn request(method: &str, body: &[u8]) -> Request {
    Request {
        method: method.to_string(),
        url: String::new(),
        headers: vec![("User-Agent".to_string(), "CasparCG-Client".to_string())],
        body: body.to_vec(),
        transfer_timeout: None,
    }
}

#[tokio::test]
async fn a_body_is_sent_when_there_is_one() {
    let get = one_request(request("GET", b"")).await;
    assert!(!get.contains("content-length"), "{get}");
    assert!(get.contains("user-agent: casparcg-client"), "{get}");
    let post = one_request(request("POST", b"x")).await;
    assert!(post.contains("content-length: 1"), "{post}");
    // An empty body puts nothing on the wire either way (reqwest sends no
    // Content-Length: 0), so whether a bare POST sets one is not visible.
    let get_with_body = one_request(request("GET", b"abc")).await;
    assert!(
        get_with_body.contains("content-length: 3"),
        "{get_with_body}"
    );
}

#[tokio::test]
async fn failures_are_worded_as_qt_words_them() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let refused = Request {
        url: format!("http://127.0.0.1:{port}/"),
        ..request("GET", b"")
    };
    assert_eq!(
        ReqwestHttp::new().send(refused).await.err().as_deref(),
        Some("Connection refused")
    );
    let unknown = Request {
        url: "http://no-such-host.invalid/".to_string(),
        ..request("GET", b"")
    };
    assert_eq!(
        ReqwestHttp::new().send(unknown).await.err().as_deref(),
        Some("Host no-such-host.invalid not found")
    );
}
