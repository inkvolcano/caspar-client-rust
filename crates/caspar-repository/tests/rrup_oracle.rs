//! Runs `RepositoryDevice` through the script the original was run through
//! (`oracle/repository/rrup_oracle.cpp`) and compares every signal and every
//! byte the server received with `tests/data/rrup_golden.txt`.
//!
//! The reconnect interval is shortened from five seconds; nothing in the
//! output depends on it.

use std::time::Duration;

use caspar_repository::device::RepositoryDevice;
use caspar_repository::RepositoryEvent;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc::unbounded_channel;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repository_device_matches_the_original() {
    let script = include_str!("data/rrup_script.txt");
    let golden = include_str!("data/rrup_golden.txt");
    let (mut c1, mut c2, mut resolve) = (Vec::new(), Vec::new(), Vec::new());
    for line in script
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (tag, value) = line.split_once('\t').unwrap();
        match tag {
            "C1" => c1.push(unhex(value)),
            "C2" => c2.push(unhex(value)),
            _ => resolve.push(unhex(value)),
        }
    }

    // Lines go through one channel so server and client output interleave
    // in the order they happen.
    let (out_tx, mut out_rx) = unbounded_channel::<String>();
    for a in &resolve {
        let address = String::from_utf8(a.clone()).unwrap();
        let resolved = caspar_repository::resolve::resolve_ip_address(&address);
        out_tx
            .send(format!("resolve {} {}", hex(a), hex(resolved.as_bytes())))
            .unwrap();
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (done_tx, mut done_rx) = unbounded_channel::<()>();
    {
        let out_tx = out_tx.clone();
        tokio::spawn(async move {
            for (number, chunks) in [(1, c1), (2, c2)] {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut received = Vec::new();
                let mut buf = [0u8; 1024];
                while !received.ends_with(b"\r\n") {
                    let n = sock.read(&mut buf).await.unwrap();
                    received.extend_from_slice(&buf[..n]);
                }
                out_tx
                    .send(format!("server{number} received {}", hex(&received)))
                    .unwrap();
                for chunk in chunks {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    sock.write_all(&chunk).await.unwrap();
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
                if number == 1 {
                    drop(sock);
                } else {
                    done_tx.send(()).unwrap();
                    // keep the socket open until the test ends
                    std::mem::forget(sock);
                }
            }
        });
    }

    let (device, mut events) =
        RepositoryDevice::with_reconnect_interval("127.0.0.1", port, Duration::from_millis(300));
    device.connect_device();
    loop {
        tokio::select! {
            event = events.recv() => match event.unwrap() {
                RepositoryEvent::ConnectionStateChanged { connected } => {
                    out_tx.send(format!("state {}", connected as i32)).unwrap();
                    device.subscribe("news 18:00", "web");
                }
                RepositoryEvent::RepositoryChanged(m) => {
                    out_tx.send(format!("change {} {} {}", m.get_type(), hex(m.story_id().as_bytes()), hex(m.data().as_bytes()))).unwrap();
                }
            },
            _ = done_rx.recv() => break,
        }
    }
    device.disconnect_device();
    match tokio::time::timeout(Duration::from_secs(2), events.recv())
        .await
        .unwrap()
        .unwrap()
    {
        RepositoryEvent::ConnectionStateChanged { connected } => {
            out_tx.send(format!("state {}", connected as i32)).unwrap()
        }
        other => panic!("unexpected {other:?}"),
    }
    drop(out_tx);
    let mut actual = Vec::new();
    while let Some(line) = out_rx.recv().await {
        actual.push(line);
    }
    let expected: Vec<&str> = golden.lines().collect();
    assert_eq!(actual, expected);
}
