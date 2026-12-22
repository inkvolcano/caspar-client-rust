//! Runs `HttpRequest` through the scenarios in `tests/data/http_scenarios.txt`
//! against the same scripted server `oracle/web/web_http_oracle.cpp` uses, and
//! compares the bytes the server received and what `HttpResponseLog` was told
//! with what the original C++ client did (`tests/data/http_golden.txt`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use caspar_web::client::Client;
use caspar_web::{HttpRequest, HttpResponseLog, UrlQuery};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

fn respond(routes: &HashMap<Vec<u8>, Vec<u8>>, head: &[u8], port: &str) -> Vec<u8> {
    let target = head.split(|&b| b == b' ').nth(1).unwrap_or_default();
    let path = target.split(|&b| b == b'?').next().unwrap_or_default();
    let resp = routes
        .get(path)
        .cloned()
        .unwrap_or_else(|| b"HTTP/1.1 404 Not Found\r\nContent-Length: 7\r\n\r\nmissing".to_vec());
    if resp == b"AUTH" {
        let Some(at) = find(head, b"\r\nAuthorization: ") else {
            return b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\nContent-Length: 6\r\n\r\ndenied".to_vec();
        };
        let rest = &head[at + 17..];
        let value = &rest[..find(rest, b"\r\n").unwrap()];
        let mut r =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", value.len()).into_bytes();
        r.extend_from_slice(value);
        return r;
    }
    let text = resp;
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if text[i..].starts_with(b"PORT") {
            out.extend_from_slice(port.as_bytes());
            i += 4;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_request_matches_the_original() {
    let scenarios_text = include_str!("data/http_scenarios.txt");
    let golden = include_str!("data/http_golden.txt");
    let mut routes = HashMap::new();
    let mut scenarios = Vec::new();
    for line in scenarios_text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "R" {
            routes.insert(f[1].as_bytes().to_vec(), unhex(f[2]));
        } else {
            scenarios.push(f.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let received = Arc::new(Mutex::new(Vec::<u8>::new()));
    let routes = Arc::new(routes);
    {
        let received = received.clone();
        let port = port.clone();
        tokio::spawn(async move {
            loop {
                let (mut sock, _) = listener.accept().await.unwrap();
                let received = received.clone();
                let routes = routes.clone();
                let port = port.clone();
                tokio::spawn(async move {
                    let mut buffer = Vec::new();
                    let mut chunk = [0u8; 4096];
                    loop {
                        let n = match sock.read(&mut chunk).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => n,
                        };
                        buffer.extend_from_slice(&chunk[..n]);
                        while let Some(end) = find(&buffer, b"\r\n\r\n") {
                            let head = buffer[..end + 4].to_vec();
                            let length = find(&head, b"Content-Length: ")
                                .map(|cl| {
                                    let rest = &head[cl + 16..];
                                    String::from_utf8_lossy(&rest[..find(rest, b"\r\n").unwrap()])
                                        .parse::<usize>()
                                        .unwrap()
                                })
                                .unwrap_or(0);
                            if buffer.len() < end + 4 + length {
                                break;
                            }
                            {
                                let mut r = received.lock().unwrap();
                                r.extend_from_slice(&buffer[..end + 4 + length]);
                                r.extend_from_slice(b"\n--\n");
                            }
                            buffer.drain(..end + 4 + length);
                            let resp = respond(&routes, &head, &port);
                            sock.write_all(&resp).await.unwrap();
                            if find(&resp, b"Connection: close").is_some()
                                || resp.starts_with(b"HTTP/1.0")
                            {
                                let _ = sock.shutdown().await;
                                return;
                            }
                        }
                    }
                });
            }
        });
    }

    let log = HttpResponseLog::instance().subscribe();
    let request = HttpRequest::with_client(Client::with_accept_language("en,*".to_string()));
    let mut actual = String::new();
    for f in &scenarios {
        received.lock().unwrap().clear();
        let mut query = UrlQuery::new();
        let mut i = 4;
        while i + 1 < f.len() {
            query.add_query_item(
                &String::from_utf8(unhex(&f[i])).unwrap(),
                &String::from_utf8(unhex(&f[i + 1])).unwrap(),
            );
            i += 2;
        }
        let url = String::from_utf8(unhex(&f[3]))
            .unwrap()
            .replace("PORT", &port);
        actual += &format!("== {}\n", f[1]);
        let handle = if f[2] == "GET" {
            request.send_get(&url, &query)
        } else {
            request.send_post(&url, &query)
        };
        tokio::time::timeout(Duration::from_secs(10), handle)
            .await
            .expect("reply")
            .unwrap();
        let r = log.recv_timeout(Duration::from_secs(1)).expect("logged");
        let wire = String::from_utf8_lossy(&received.lock().unwrap()).replace(&port, "PORT");
        actual += &format!("wire {}\n", hex(wire.as_bytes()));
        actual += &format!(
            "log {} {} {} {}\n",
            r.method,
            hex(r.url.replace(&port, "PORT").as_bytes()),
            r.status_code,
            hex(r.body.as_bytes())
        );
    }

    // Deliberate difference (DIFFERENCES.md): the original logged a password
    // typed into the URL; the port logs it as ***. Everything else must match.
    let golden: String = golden
        .lines()
        .map(|line| {
            let fields: Vec<&str> = line.split(' ').collect();
            if fields.len() == 5 && fields[0] == "log" {
                let url = String::from_utf8(unhex(fields[2])).unwrap();
                let url = caspar_web::request::without_password(&url);
                format!(
                    "log {} {} {} {}\n",
                    fields[1],
                    hex(url.as_bytes()),
                    fields[3],
                    fields[4]
                )
            } else {
                format!("{line}\n")
            }
        })
        .collect();
    let expected: Vec<&str> = golden.lines().collect();
    let got: Vec<&str> = actual.lines().collect();
    // The case with a bad port asks port 80 of this machine, where nothing
    // answered Qt; the Windows CI runners have a web server there.
    let port_80 = std::net::TcpStream::connect("127.0.0.1:80").is_ok();
    let mut name = "";
    let mut diffs = Vec::new();
    for (e, g) in expected.iter().zip(got.iter()) {
        if e.starts_with("== ") {
            name = e;
        }
        if port_80 && name == "== bad-port-get" && e.starts_with("log ") {
            continue;
        }
        if e != g {
            let show = |l: &str| {
                let (tag, rest) = l.split_once(' ').unwrap_or((l, ""));
                if tag == "wire" {
                    format!("wire {:?}", String::from_utf8_lossy(&unhex(rest)))
                } else {
                    l.to_string()
                }
            };
            diffs.push(format!(
                "{name}\n  original: {}\n  port:     {}",
                show(e),
                show(g)
            ));
        }
    }
    assert_eq!(expected.len(), got.len(), "line counts differ");
    assert!(
        diffs.is_empty(),
        "{} lines differ:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
