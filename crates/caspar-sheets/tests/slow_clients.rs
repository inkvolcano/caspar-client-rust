//! Slow and greedy clients against the sheet cache server (item 371): a
//! client that trickles its headers or body, sends nothing, opens many
//! connections or announces a huge body must not hold the server, and the
//! server must answer the next ordinary request once they are gone. None of
//! this was limited in the original (DIFFERENCES.md).

use caspar_sheets::cache_server::{
    parse_request, CacheContext, Parsed, RequestReader, ServerLimits, SheetCacheServer,
};
use caspar_sheets::project::SheetsProjectRegistry;
use caspar_sheets::resolver::SheetDataResolver;
use caspar_sheets::InstallerPacks;
use caspar_sheets::{MemorySettings, Settings, TemplatePacks};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

struct Running {
    port: u16,
    _server: SheetCacheServer,
    _sandbox: tempfile::TempDir,
}

async fn start(limits: ServerLimits) -> Running {
    let dir = tempfile::tempdir().unwrap();
    let sandbox = dir.path().to_string_lossy().into_owned();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let settings = Arc::new(MemorySettings::new());
    settings.set("SheetsHostCache", "true");
    settings.set("SheetsCacheDirectory", &format!("{sandbox}/cache"));
    settings.set("SheetsHostCachePort", &port.to_string());
    settings.set("WebServerAddress", "127.0.0.1");
    let settings: Arc<dyn Settings> = settings;
    let ctx = CacheContext {
        settings: settings.clone(),
        resolver: SheetDataResolver::new(
            settings.clone(),
            Arc::new(RwLock::new(SheetsProjectRegistry::new())),
        ),
        packs: Arc::new(InstallerPacks::new(settings)) as Arc<dyn TemplatePacks>,
        run_sheet: None,
    };
    let server = SheetCacheServer::new();
    server.start_with_limits(ctx, limits).await.unwrap();
    Running {
        port,
        _server: server,
        _sandbox: dir,
    }
}

/// Short limits, so each test takes about a second.
fn short() -> ServerLimits {
    ServerLimits {
        header_timeout: Duration::from_millis(400),
        idle_timeout: Duration::from_secs(5),
        body_grace: Duration::from_millis(400),
        min_body_rate: u64::MAX,
        max_connections: 16,
        max_connections_per_peer: 3,
        max_buffered: 1024 * 1024,
        write_timeout: Duration::from_secs(5),
    }
}

const GET: &[u8] = b"GET /?spreadsheetId=a&sheetNumber=1 HTTP/1.1\r\nHost: x\r\n\r\n";

/// Sends `request` and reads the answer to the end.
async fn ask(port: u16, request: &[u8]) -> Vec<u8> {
    let mut socket = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    socket.write_all(request).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), socket.read_to_end(&mut answer))
        .await
        .expect("the server answers an ordinary request")
        .unwrap();
    answer
}

/// Writes `head` and then one byte of `trickle` every 50 ms, until the
/// server closes the connection. Returns what the server sent and how long
/// it held the connection.
async fn trickle(port: u16, head: &[u8], trickle: u8) -> (Vec<u8>, Duration) {
    let socket = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let started = Instant::now();
    let (mut read, mut write) = socket.into_split();
    write.write_all(head).await.unwrap();
    let writer = tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if write.write_all(&[trickle]).await.is_err() {
                return;
            }
        }
    });
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(10), read.read_to_end(&mut answer))
        .await
        .expect("the server drops a client that trickles");
    writer.abort();
    (answer, started.elapsed())
}

// difference: sheets/cache-server-limits
#[tokio::test(flavor = "multi_thread")]
async fn headers_sent_a_byte_at_a_time_are_dropped_at_the_header_deadline() {
    let r = start(short()).await;
    // Never idle for long, never done: the classic slowloris.
    let (answer, held) = trickle(
        r.port,
        b"GET /?spreadsheetId=a&sheetNumber=1 HTTP/1.1\r\nX-a: ",
        b'a',
    )
    .await;
    assert!(
        answer.is_empty(),
        "no answer: {}",
        String::from_utf8_lossy(&answer)
    );
    assert!(held < Duration::from_secs(3), "held for {held:?}");
    assert!(ask(r.port, GET).await.starts_with(b"HTTP/1.1 404"));
}

// difference: sheets/cache-server-limits
#[tokio::test(flavor = "multi_thread")]
async fn a_body_sent_a_byte_at_a_time_is_dropped_at_its_deadline() {
    let r = start(short()).await;
    let head = b"POST /?spreadsheetId=a&sheetNumber=1 HTTP/1.1\r\nContent-Length: 100000\r\n\r\n";
    let (answer, held) = trickle(r.port, head, b'x').await;
    assert!(answer.is_empty());
    assert!(held < Duration::from_secs(3), "held for {held:?}");
}

// difference: sheets/cache-server-limits
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_connection_is_dropped_when_idle() {
    let r = start(ServerLimits {
        header_timeout: Duration::from_secs(30),
        idle_timeout: Duration::from_millis(300),
        ..short()
    })
    .await;
    let mut socket = TcpStream::connect(("127.0.0.1", r.port)).await.unwrap();
    let started = Instant::now();
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), socket.read_to_end(&mut answer))
        .await
        .expect("dropped")
        .unwrap();
    assert!(answer.is_empty());
    assert!(started.elapsed() < Duration::from_secs(3));
}

// difference: sheets/cache-server-limits
#[tokio::test(flavor = "multi_thread")]
async fn connections_past_the_limit_are_closed_and_the_server_recovers() {
    let r = start(short()).await;
    let mut held = Vec::new();
    for _ in 0..3 {
        held.push(TcpStream::connect(("127.0.0.1", r.port)).await.unwrap());
    }
    // Let the accept loop see all three.
    tokio::time::sleep(Duration::from_millis(100)).await;

    // The fourth from this address is closed without an answer.
    let mut fourth = TcpStream::connect(("127.0.0.1", r.port)).await.unwrap();
    let _ = fourth.write_all(GET).await;
    let mut answer = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(2), fourth.read_to_end(&mut answer)).await;
    assert!(read.is_ok(), "closed at once, not held");
    assert!(answer.is_empty());

    // The three silent ones pass their header deadline; then all is well.
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(ask(r.port, GET).await.starts_with(b"HTTP/1.1 404"));
    drop(held);
}

// difference: sheets/cache-server-limits
#[tokio::test(flavor = "multi_thread")]
async fn bodies_past_the_shared_buffer_limit_are_dropped_and_their_memory_returned() {
    let r = start(ServerLimits {
        max_buffered: 256 * 1024,
        body_grace: Duration::from_secs(30),
        ..short()
    })
    .await;
    let mut greedy = TcpStream::connect(("127.0.0.1", r.port)).await.unwrap();
    greedy
        .write_all(
            b"POST /?spreadsheetId=a&sheetNumber=1 HTTP/1.1\r\nContent-Length: 10000000\r\n\r\n",
        )
        .await
        .unwrap();
    let chunk = vec![b'x'; 64 * 1024];
    let mut dropped = false;
    for _ in 0..64 {
        if greedy.write_all(&chunk).await.is_err() {
            dropped = true;
            break;
        }
    }
    let mut answer = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(3), greedy.read_to_end(&mut answer)).await;
    assert!(dropped || read.is_ok(), "the greedy connection was closed");
    assert!(answer.is_empty());
    drop(greedy);
    tokio::time::sleep(Duration::from_millis(100)).await;

    // What it held was given back: a body near the limit still lands.
    let body = vec![b'['; 200 * 1024];
    let mut request = format!(
        "POST /?spreadsheetId=a&sheetNumber=1 HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    request.extend_from_slice(&body);
    assert!(ask(r.port, &request).await.starts_with(b"HTTP/1.1 200"));
}

/// Before item 371 the whole buffer was searched for the end of the headers
/// after every read, so a body sent in small pieces took time in the square
/// of its size (32 MiB in 4 KiB writes: hours).
#[tokio::test(flavor = "multi_thread")]
async fn a_large_body_in_small_pieces_is_read_in_linear_time() {
    let r = start(ServerLimits {
        max_buffered: 64 * 1024 * 1024,
        body_grace: Duration::from_secs(60),
        ..short()
    })
    .await;
    let size = 32 * 1024 * 1024;
    let mut socket = TcpStream::connect(("127.0.0.1", r.port)).await.unwrap();
    socket
        .write_all(
            format!(
                "POST /?spreadsheetId=big&sheetNumber=1 HTTP/1.1\r\nContent-Length: {size}\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let started = Instant::now();
    let piece = vec![b' '; 4096];
    for _ in 0..size / piece.len() {
        socket.write_all(&piece).await.unwrap();
    }
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(60), socket.read_to_end(&mut answer))
        .await
        .unwrap()
        .unwrap();
    assert!(
        answer.starts_with(b"HTTP/1.1 200"),
        "{}",
        String::from_utf8_lossy(&answer)
    );
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
}

/// The reader the server uses answers what `parse_request` answers on the
/// first prefix that is complete, however the bytes arrive.
#[test]
fn the_reader_agrees_with_parse_request_however_the_bytes_arrive() {
    let cases: Vec<Vec<u8>> = vec![
        GET.to_vec(),
        b"POST /x HTTP/1.1\r\nContent-Length: 5\r\n\r\nhelloEXTRA".to_vec(),
        b"POST /x HTTP/1.1\r\nContent-Length: -3\r\n\r\nbody".to_vec(),
        b"BAD\r\n\r\n".to_vec(),
        b"GET / HTTP/1.1\r\n\r".to_vec(),
        [vec![b'a'; 70 * 1024], b"\r\n\r\n".to_vec()].concat(),
        b"POST /x HTTP/1.1\r\nContent-Length: 999999999999\r\n\r\n".to_vec(),
    ];
    for bytes in cases {
        for step in [1, 2, 3, 5, 7, 4096, usize::MAX] {
            // The reference reads every prefix again: keep it quick.
            if step < 4096 && bytes.len() > 4096 {
                continue;
            }
            let mut reader = RequestReader::new();
            let mut expected = Parsed::Incomplete;
            let mut actual = Parsed::Incomplete;
            let mut at = 0;
            while at < bytes.len() {
                let end = at.saturating_add(step).min(bytes.len());
                actual = reader.push(&bytes[at..end]);
                expected = parse_request(&bytes[..end]);
                at = end;
                if actual != Parsed::Incomplete || expected != Parsed::Incomplete {
                    break;
                }
            }
            assert_eq!(
                actual,
                expected,
                "step {step}: {}",
                String::from_utf8_lossy(&bytes[..bytes.len().min(80)])
            );
        }
    }
}
