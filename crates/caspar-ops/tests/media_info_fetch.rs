//! `media_info_client::fetch` against fake scanners on localhost: the bytes
//! the C++ `MediaInfoClient`'s `QNetworkAccessManager` sends, its 3 s
//! transfer timeout (a scanner that never answers), and the texts the
//! Inspector shows for each outcome.

use std::io::Write as _;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_ops::host::DeviceInfo;
use caspar_ops::media_info_client::{self, FetchRequest, Lookup, MediaInfoClient, TIMEOUT};
use caspar_ops::mock::MockDevices;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const CLIP: &[u8] = br#"{"streams":[{"codec":{"type":"video","long_name":"H.264 / AVC"},"width":1920,"height":1080,"nb_frames":"250","duration":"10"}],"field_order":"progressive","format":{"duration":"10.2"}}"#;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

fn devices() -> MockDevices {
    let mut d = MockDevices::default();
    d.devices.push(DeviceInfo {
        name: "Main".into(),
        address: "127.0.0.1".into(),
        ..Default::default()
    });
    d
}

/// What to do with each connection, by the order it was accepted.
#[derive(Clone, Copy)]
enum Scanner {
    /// Read the request, send this reply, keep the connection.
    Answer(&'static [u8]),
    /// Read the request and never write anything.
    Silent,
    /// Read the request, send this head, then nothing more.
    HeadOnly(&'static [u8]),
    /// Read the request, send this head, then close the connection.
    HeadThenClose(&'static [u8]),
}

/// A fake scanner. Returns its port and the requests it read, one per
/// request (a kept-alive connection may carry several).
async fn scanner(plan: Vec<Scanner>, last: Scanner) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        let mut n = 0;
        loop {
            let Ok((socket, _)) = listener.accept().await else {
                return;
            };
            let what = plan.get(n).copied().unwrap_or(last);
            n += 1;
            tokio::spawn(serve(socket, what, log.clone()));
        }
    });
    (port, seen)
}

async fn serve(mut socket: TcpStream, what: Scanner, log: Arc<Mutex<Vec<String>>>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let Ok(n) = socket.read(&mut chunk).await else {
            return;
        };
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
        while let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head: Vec<u8> = buf.drain(..end + 4).collect();
            log.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&head).into_owned());
            match what {
                Scanner::Answer(reply) => {
                    if socket.write_all(reply).await.is_err() {
                        return;
                    }
                }
                Scanner::Silent => {}
                Scanner::HeadOnly(head) => {
                    let _ = socket.write_all(head).await;
                }
                Scanner::HeadThenClose(head) => {
                    let _ = socket.write_all(head).await;
                    let _ = socket.shutdown().await;
                    return;
                }
            }
        }
    }
}

fn ok(body: &[u8]) -> &'static [u8] {
    let mut reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    reply.extend_from_slice(body);
    Box::leak(reply.into_boxed_slice())
}

fn request(port: u16, name: &str) -> (MediaInfoClient, FetchRequest) {
    let client = MediaInfoClient::new();
    let Lookup::Fetch(request) = client.request(&devices(), port, "Main", name, false, 0) else {
        panic!("nothing is cached yet");
    };
    (client, request)
}

#[test]
fn asks_the_scanner_as_qt_does_and_keeps_the_answer() {
    let rt = runtime();
    rt.block_on(async {
        let (port, seen) = scanner(vec![], Scanner::Answer(ok(CLIP))).await;
        let (mut client, req) = request(port, "news/Open 1#");
        let network = client.network();
        let reply = media_info_client::fetch(&network, &req).await;
        assert_eq!(reply, Ok((200, CLIP.to_vec())));
        assert_eq!(
            client.answered(&req, reply, 10),
            ("H.264 1920x1080 25p \u{b7} 0:10".into(), true)
        );

        let heads = seen.lock().unwrap().clone();
        assert_eq!(heads.len(), 1);
        let lines: Vec<&str> = heads[0].split("\r\n").collect();
        // QNetworkAccessManager::get with QUrl::setPath("/media/info/" + name.toUpper())
        assert_eq!(lines[0], "GET /media/info/NEWS/OPEN%201%23 HTTP/1.1");
        assert_eq!(lines[1], format!("Host: 127.0.0.1:{port}"));
        for header in [
            "Connection: Keep-Alive",
            "Accept-Encoding: gzip, deflate",
            "User-Agent: Mozilla/5.0",
        ] {
            assert!(lines.contains(&header), "{header} missing from {heads:?}");
        }
        assert!(lines.iter().any(|l| l.starts_with("Accept-Language: ")));

        // kept ten minutes; a Library refresh forgets it
        assert!(matches!(
            client.request(&devices(), port, "Main", "NEWS/OPEN 1#", false, 20),
            Lookup::Done { known: true, .. }
        ));
        client.forget();
        assert!(matches!(
            client.request(&devices(), port, "Main", "NEWS/OPEN 1#", false, 20),
            Lookup::Fetch(_)
        ));

        // the second fetch reuses the kept-alive connection, as Qt's does
        let again = media_info_client::fetch(&network, &req).await;
        assert_eq!(again, Ok((200, CLIP.to_vec())));
        assert_eq!(seen.lock().unwrap().len(), 2);
    });
}

// difference: ops/media-info-fetch-shared-http-client
#[test]
fn a_scanner_that_never_answers_gives_up_after_three_seconds() {
    let rt = runtime();
    rt.block_on(async {
        let (port, seen) = scanner(vec![], Scanner::Silent).await;
        let (mut client, req) = request(port, "clip");
        let started = Instant::now();
        let reply = media_info_client::fetch(&client.network(), &req).await;
        let took = started.elapsed();
        assert_eq!(reply, Err(()));
        assert!(took >= TIMEOUT, "gave up after {took:?}");
        assert!(
            took < TIMEOUT + Duration::from_millis(1500),
            "took {took:?}"
        );
        assert_eq!(seen.lock().unwrap().len(), 1, "the request was sent");
        assert_eq!(
            client.answered(&req, reply, 0),
            (
                format!("The scanner on 127.0.0.1:{port} did not answer"),
                false
            )
        );
    });
}

#[test]
fn no_scanner_listening_does_not_answer() {
    let rt = runtime();
    rt.block_on(async {
        // bind and drop: the port is closed
        let port = TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let (_, req) = request(port, "clip");
        let started = Instant::now();
        let reply = media_info_client::fetch(&MediaInfoClient::new().network(), &req).await;
        assert_eq!(reply, Err(()));
        // Refused, not timed out. Windows tries a refused connection again
        // for two seconds before it says so.
        if !cfg!(windows) {
            assert!(started.elapsed() < TIMEOUT);
        }
    });
}

#[test]
fn any_status_is_an_answer() {
    let rt = runtime();
    rt.block_on(async {
        let (port, _) = scanner(
            vec![],
            Scanner::Answer(b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\n\r\nnot found"),
        )
        .await;
        let (mut client, req) = request(port, "gone");
        let reply = media_info_client::fetch(&client.network(), &req).await;
        assert_eq!(reply, Ok((404, b"not found".to_vec())));
        assert_eq!(
            client.answered(&req, reply, 0),
            ("The scanner has no details for this file".into(), false)
        );
    });
}

#[test]
fn a_gzipped_answer_is_read_as_qt_decodes_it() {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(CLIP).unwrap();
    let body = gz.finish().unwrap();
    let mut reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    reply.extend_from_slice(&body);
    let reply: &'static [u8] = Box::leak(reply.into_boxed_slice());
    let rt = runtime();
    rt.block_on(async {
        let (port, _) = scanner(vec![], Scanner::Answer(reply)).await;
        let (_, req) = request(port, "clip");
        let reply = media_info_client::fetch(&MediaInfoClient::new().network(), &req).await;
        assert_eq!(reply, Ok((200, CLIP.to_vec())));
    });
}

// difference: web/transfer-timeout-restarts-any-bytes
#[test]
fn a_head_then_silence_keeps_the_status_and_shows_no_details() {
    let rt = runtime();
    rt.block_on(async {
        let (port, _) = scanner(
            vec![],
            Scanner::HeadOnly(b"HTTP/1.1 200 OK\r\nContent-Length: 500\r\n\r\n{\"streams\""),
        )
        .await;
        let (mut client, req) = request(port, "clip");
        let reply = media_info_client::fetch(&client.network(), &req).await;
        // Qt: OperationCanceledError, HttpStatusCodeAttribute 200, so the
        // body (incomplete) is summarized
        assert_eq!(reply, Ok((200, Vec::new())));
        assert_eq!(
            client.answered(&req, reply, 0),
            ("The scanner has no details for this file".into(), false)
        );
    });
}

/// The head arrives, then the scanner closes the connection in the middle
/// of the body. Qt has set `HttpStatusCodeAttribute` from the head, so the
/// C++ summarizes the (partial) body: "no details", not "did not answer".
#[test]
fn a_head_then_a_closed_connection_keeps_the_status_and_shows_no_details() {
    let rt = runtime();
    rt.block_on(async {
        let (port, _) = scanner(
            vec![],
            Scanner::HeadThenClose(b"HTTP/1.1 200 OK\r\nContent-Length: 500\r\n\r\n{\"streams\""),
        )
        .await;
        let (mut client, req) = request(port, "clip");
        let reply = media_info_client::fetch(&client.network(), &req).await;
        assert_eq!(reply.as_ref().map(|(status, _)| *status), Ok(200));
        assert_eq!(
            client.answered(&req, reply, 0),
            ("The scanner has no details for this file".into(), false)
        );
    });
}

#[test]
fn timed_out_requests_do_not_keep_the_hosts_connections() {
    // Six silent connections use up all of Qt's six channels to the host;
    // once they time out the next request gets a channel and its answer.
    let rt = runtime();
    rt.block_on(async {
        let (port, _) = scanner(vec![Scanner::Silent; 6], Scanner::Answer(ok(CLIP))).await;
        let client = MediaInfoClient::new();
        let network = client.network();
        let mut waits = Vec::new();
        for i in 0..6 {
            let (_, req) = request(port, &format!("clip{i}"));
            let network = network.clone();
            waits.push(tokio::spawn(async move {
                media_info_client::fetch(&network, &req).await
            }));
        }
        for wait in waits {
            assert_eq!(wait.await.unwrap(), Err(()));
        }
        let (_, req) = request(port, "clip");
        let started = Instant::now();
        assert_eq!(
            media_info_client::fetch(&network, &req).await,
            Ok((200, CLIP.to_vec()))
        );
        assert!(started.elapsed() < TIMEOUT);
    });
}

#[test]
fn dropping_a_fetch_frees_its_channel() {
    // The window closing an Inspector, or a runtime shutting down, drops the
    // fetch mid-flight; the channel must come back.
    let rt = runtime();
    rt.block_on(async {
        let (port, _) = scanner(vec![Scanner::Silent; 6], Scanner::Answer(ok(CLIP))).await;
        let network = MediaInfoClient::new().network();
        for i in 0..6 {
            let (_, req) = request(port, &format!("clip{i}"));
            let dropped = tokio::time::timeout(
                Duration::from_millis(100),
                media_info_client::fetch(&network, &req),
            )
            .await;
            assert!(dropped.is_err());
        }
        let (_, req) = request(port, "clip");
        let answer = tokio::time::timeout(
            Duration::from_secs(2),
            media_info_client::fetch(&network, &req),
        )
        .await;
        assert_eq!(answer, Ok(Ok((200, CLIP.to_vec()))));
    });
}
