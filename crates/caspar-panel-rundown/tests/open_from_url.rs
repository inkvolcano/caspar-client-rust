//! The Open Rundown from URL dialog and the URL rundown download against a
//! local HTTP server, compared with the original compiled against Qt
//! (oracle/open_from_url/build.sh writes tests/open_from_url/golden.txt).

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use caspar_panel_rundown::open_from_url::{
    download_rundown, repository_host, subscription, OpenRundownFromUrlDialog,
};
use caspar_web::client::Client;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn unescape(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c != b'\\' || i + 1 >= bytes.len() {
            out.push(c);
            i += 1;
            continue;
        }
        let n = bytes[i + 1];
        i += 2;
        match n {
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'\\' => out.push(b'\\'),
            b'x' => {
                let hex = std::str::from_utf8(&bytes[i..i + 2]).unwrap();
                out.push(u8::from_str_radix(hex, 16).unwrap());
                i += 2;
            }
            other => {
                out.push(b'\\');
                out.push(other);
            }
        }
    }
    out
}

fn esc(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out
}

type Served = Arc<Mutex<Vec<(u16, Vec<u8>)>>>;

async fn serve(listener: TcpListener, served: Served) {
    loop {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let served = served.clone();
        tokio::spawn(async move {
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match socket.read(&mut buf).await {
                    Ok(0) | Err(_) => return,
                    Ok(n) => request.extend_from_slice(&buf[..n]),
                }
            }
            let text = String::from_utf8_lossy(&request);
            let path = text.split(' ').nth(1).unwrap_or("");
            let index: usize = path.rsplit('/').next().unwrap().parse().unwrap();
            let (status, body) = served.lock().unwrap()[index].clone();
            let reason = if status == 200 { "OK" } else { "Error" };
            let mut reply = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .into_bytes();
            reply.extend_from_slice(&body);
            let _ = socket.write_all(&reply).await;
            let _ = socket.shutdown().await;
        });
    }
}

fn run_dialog(out: &mut String, url: &str, rt: &tokio::runtime::Runtime) {
    let mut dialog = OpenRundownFromUrlDialog::open_with(url, rt.handle(), Arc::new(Client::new()));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while dialog.is_loading() && std::time::Instant::now() < deadline {
        dialog.poll();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!dialog.is_loading(), "listing for {url} never arrived");
    out.push_str(&format!("rows {}\n", dialog.rows().len()));
    for row in dialog.rows() {
        out.push_str(&format!("row {}\t{}\n", esc(&row.name), esc(&row.url)));
    }
    out.push_str(&format!("path none {}\n", esc(&dialog.path())));
    if !dialog.rows().is_empty() {
        dialog.select(Some(dialog.rows().len() - 1));
        out.push_str(&format!("path last {}\n", esc(&dialog.path())));
    }
}

#[test]
fn matches_the_original() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()
        .unwrap();
    let served: Served = Arc::default();
    let listener = rt.block_on(TcpListener::bind("127.0.0.1:0")).expect("bind");
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    rt.spawn(serve(listener, served.clone()));

    let corpus = include_str!("open_from_url/corpus.txt");
    let golden = include_str!("open_from_url/golden.txt");
    let mut out = String::new();
    for line in corpus.split('\n') {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        out.push_str(&format!("case {line}\n"));
        let (kind, rest) = line.split_once(' ').unwrap();
        match kind {
            "listing" | "rundown" => {
                let (status, body) = rest.split_once(' ').unwrap();
                let body = unescape(&body.replace("SERVER", &base));
                let index = {
                    let mut s = served.lock().unwrap();
                    s.push((status.parse().unwrap(), body));
                    s.len() - 1
                };
                let url = format!("{base}/case/{index}");
                if kind == "listing" {
                    run_dialog(&mut out, &url, &rt);
                } else {
                    let rundown = rt.block_on(download_rundown(&Client::new(), &url));
                    out.push_str(&format!(
                        "data {}\nhash {}\n",
                        esc(&rundown.data),
                        rundown.hex_hash
                    ));
                }
            }
            "listing_url" => run_dialog(&mut out, rest, &rt),
            "url" => {
                out.push_str(&format!("host {}\n", esc(&repository_host(rest))));
                match subscription(rest) {
                    Some((rundown, profile)) => {
                        out.push_str(&format!("subscribe {}\t{}\n", esc(&rundown), esc(&profile)))
                    }
                    None => out.push_str("subscribe none\n"),
                }
            }
            other => panic!("unknown case kind {other}"),
        }
    }

    let mut failures = Vec::new();
    let mut case = "";
    for (want, got) in golden.lines().zip(out.lines()) {
        if want.starts_with("case ") {
            case = want;
        }
        if want != got {
            failures.push(format!("{case}\n  want: {want}\n  got:  {got}"));
        }
    }
    assert_eq!(golden.lines().count(), out.lines().count(), "{out}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
