//! caspar-web, differential (wave 14, item 178).
//!
//! Random (seeded) scenarios from `oracle/web/web_http_random.py`: random
//! URLs (host spellings that reach the local server, IDNA and IPv6 hosts that
//! reach nothing, credentials in the URL, odd paths, typed queries,
//! fragments) with random query items, sent as GET or POST, against random
//! responses (status lines, Content-Length, chunked with extensions and
//! trailers, close-delimited, HTTP/1.0, gzip/deflate, empty bodies, invalid
//! UTF-8, redirects of every kind, Basic authentication).
//!
//! `oracle/web/build.sh` ran the same scenarios through the original
//! `src/Web/HttpRequest.cpp` on Qt's `QNetworkAccessManager`
//! (`oracle/web/web_http_oracle.cpp`); this test replays them through the port
//! against the same scripted server and compares, per scenario, the bytes the
//! server received and the line `HttpResponseLog` was given.
//!
//! Larger or other runs (`oracle/web/README.md`):
//!
//! ```text
//! python3 oracle/web/web_http_random.py 20000 7 > /tmp/s.txt
//! oracle/build/web/web_http_oracle /tmp/s.txt > /tmp/g.txt
//! CASPAR_WEB_DIFF_SCENARIOS=/tmp/s.txt CASPAR_WEB_DIFF_GOLDEN=/tmp/g.txt \
//!     cargo test -p caspar-web --test differential
//! ```

use std::collections::HashMap;
use std::io::Read;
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

fn gunzip(bytes: &[u8]) -> String {
    let mut text = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// The committed run (scenarios, golden, variants), or the files the
/// environment names.
fn inputs() -> (String, String, String) {
    match (
        std::env::var("CASPAR_WEB_DIFF_SCENARIOS"),
        std::env::var("CASPAR_WEB_DIFF_GOLDEN"),
    ) {
        (Ok(s), Ok(g)) => (
            std::fs::read_to_string(s).unwrap(),
            std::fs::read_to_string(g).unwrap(),
            std::env::var("CASPAR_WEB_DIFF_VARIANTS")
                .map(|v| std::fs::read_to_string(v).unwrap())
                .unwrap_or_default(),
        ),
        _ => (
            gunzip(include_bytes!("data/differential/scenarios.txt.gz")),
            gunzip(include_bytes!("data/differential/golden.txt.gz")),
            gunzip(include_bytes!("data/differential/variants.txt.gz")),
        ),
    }
}

/// What `oracle/web/web_http_oracle.cpp`'s server answers.
fn respond(routes: &HashMap<Vec<u8>, Vec<u8>>, head: &[u8], port: &str) -> Vec<u8> {
    let target = head.split(|&b| b == b' ').nth(1).unwrap_or_default();
    let path = target.split(|&b| b == b'?').next().unwrap_or_default();
    let resp = routes
        .get(path)
        .cloned()
        .unwrap_or_else(|| b"HTTP/1.1 404 Not Found\r\nContent-Length: 7\r\n\r\nmissing".to_vec());
    if let Some(rule) = resp.strip_prefix(b"AUTH ") {
        // "AUTH <realm> <base64>": only "Basic <base64>" gets in
        let mut f = rule.splitn(2, |&b| b == b' ');
        let (realm, wanted) = (f.next().unwrap_or_default(), f.next().unwrap_or_default());
        let value = find(head, b"\r\nAuthorization: ").map(|at| {
            let rest = &head[at + 17..];
            &rest[..find(rest, b"\r\n").unwrap()]
        });
        let mut expected = b"Basic ".to_vec();
        expected.extend_from_slice(wanted);
        return match value {
            Some(value) if value == expected.as_slice() => {
                let mut r = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", value.len())
                    .into_bytes();
                r.extend_from_slice(value);
                r
            }
            _ => {
                let mut r =
                    b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"".to_vec();
                r.extend_from_slice(realm);
                r.extend_from_slice(b"\"\r\nContent-Length: 6\r\n\r\ndenied");
                r
            }
        };
    }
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
    let mut out = Vec::new();
    let mut i = 0;
    while i < resp.len() {
        if resp[i..].starts_with(b"PORT") {
            out.extend_from_slice(port.as_bytes());
            i += 4;
        } else {
            out.push(resp[i]);
            i += 1;
        }
    }
    out
}

async fn serve(
    listener: TcpListener,
    routes: Arc<HashMap<Vec<u8>, Vec<u8>>>,
    received: Arc<Mutex<Vec<u8>>>,
    port: String,
) {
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
                    // QByteArray::toInt: anything unparsable is 0
                    let length = find(&head, b"Content-Length: ")
                        .map(|cl| {
                            let rest = &head[cl + 16..];
                            String::from_utf8_lossy(&rest[..find(rest, b"\r\n").unwrap()])
                                .parse::<usize>()
                                .unwrap_or(0)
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
                    if sock.write_all(&resp).await.is_err() {
                        return;
                    }
                    if find(&resp, b"Connection: close").is_some() || resp.starts_with(b"HTTP/1.0")
                    {
                        let _ = sock.shutdown().await;
                        return;
                    }
                }
            }
        });
    }
}

/// The response the last request of a scenario got, by its request line.
fn last_route<'a>(routes: &'a HashMap<Vec<u8>, Vec<u8>>, wire: &[u8]) -> Option<&'a Vec<u8>> {
    let heads: Vec<&[u8]> = wire
        .split(|&b| b == b'\n')
        .filter(|l| l.starts_with(b"GET ") || l.starts_with(b"POST "))
        .collect();
    let target = heads.last()?.split(|&b| b == b' ').nth(1)?;
    routes.get(target.split(|&b| b == b'?').next()?)
}

/// Deliberate difference (DIFFERENCES.md, "Raw deflate in small chunks"):
/// Qt falls back from zlib to raw deflate only within the piece of body that
/// fails the zlib header check. When a raw deflate body is chunked and its
/// first chunk is a single byte, that piece is the second chunk, the
/// fallback starts mid-stream and fails, and Qt passes the rest of the body
/// through undecoded. The port decodes the whole body. Returns the decoded
/// body the port must log instead.
fn raw_deflate_split(response: &[u8]) -> Option<Vec<u8>> {
    let mut response = response;
    while response.starts_with(b"HTTP/1.1 1") {
        response = &response[find(response, b"\r\n\r\n")? + 4..];
    }
    let end = find(response, b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&response[..end]).to_ascii_lowercase();
    if !head.contains("content-encoding: deflate") || !head.contains("transfer-encoding: chunked") {
        return None;
    }
    let mut rest = &response[end + 4..];
    let mut body = Vec::new();
    let mut first = None;
    loop {
        let line_end = find(rest, b"\r\n")?;
        let size_text = String::from_utf8_lossy(&rest[..line_end]);
        let size = usize::from_str_radix(size_text.split(';').next()?.trim(), 16).ok()?;
        if size == 0 {
            break;
        }
        first.get_or_insert(size);
        body.extend_from_slice(&rest[line_end + 2..line_end + 2 + size]);
        rest = &rest[line_end + 2 + size + 2..];
    }
    if first? >= 2 {
        return None;
    }
    // a zlib stream is not affected: only the fallback to raw deflate is
    let zlib_header = body.len() >= 2
        && (body[0] & 0x0f) == 8
        && (u16::from(body[0]) << 8 | u16::from(body[1])).is_multiple_of(31);
    if zlib_header {
        return None;
    }
    caspar_web::http::decompress("deflate", &body)
}

/// `localhost.` (with the trailing dot) was not found where the oracle ran,
/// so the original never connected; systemd-resolved (GitHub's runners)
/// answers it. The requests go to a name that resolves nowhere (RFC 6761
/// `.invalid`) instead, and the log is compared with the original's name.
const DOTTED_LOCALHOST: &str = "localhost.:";
const DOTTED_NOWHERE: &str = "localhost.invalid.:";

/// Scenario name and its two output lines.
type Case = (String, Vec<String>);

fn cases(golden: &str) -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    for line in golden.lines() {
        if let Some(name) = line.strip_prefix("== ") {
            out.push((name.to_string(), Vec::new()));
        } else {
            let mut line = line.to_string();
            // Deliberate difference (DIFFERENCES.md): the port logs a password
            // typed into the URL as ***.
            let fields: Vec<&str> = line.split(' ').collect();
            if fields.len() == 5 && fields[0] == "log" {
                let url = String::from_utf8(unhex(fields[2])).unwrap();
                let url = caspar_web::request::without_password(&url);
                line = format!(
                    "log {} {} {} {}",
                    fields[1],
                    hex(url.as_bytes()),
                    fields[3],
                    fields[4]
                );
            }
            out.last_mut().unwrap().1.push(line);
        }
    }
    out
}

fn show(line: &str) -> String {
    let fields: Vec<&str> = line.split(' ').collect();
    match fields[0] {
        "wire" => format!("wire {:?}", String::from_utf8_lossy(&unhex(fields[1]))),
        "log" if fields.len() == 5 => format!(
            "log {} {:?} {} {:?}",
            fields[1],
            String::from_utf8_lossy(&unhex(fields[2])),
            fields[3],
            String::from_utf8_lossy(&unhex(fields[4]))
        ),
        _ => line.to_string(),
    }
}

// difference: web/basic-authentication-follows-qt-s-per
// difference: web/credentials-sent-latin-1
// difference: web/redirect-whose-next-hop-fails-keeps
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn random_requests_match_the_original() {
    let (scenarios_text, golden, variants_text) = inputs();
    replay(&scenarios_text, &golden, &variants_text, 1000).await;
    if std::env::var("CASPAR_WEB_DIFF_SCENARIOS").is_err() {
        // A second committed run, `WEB_RANDOM_AUTH=1 web_http_random.py 800 363`:
        // credentials in most URLs and a quarter of the routes behind Basic
        // authentication, so the per-channel authenticators and the credential
        // cache are reused across requests (added by mutation testing, item
        // 364: the default mix left most of that bookkeeping unchecked). In
        // the same test because HttpResponseLog is one per process.
        replay(
            &gunzip(include_bytes!("data/differential-auth/scenarios.txt.gz")),
            &gunzip(include_bytes!("data/differential-auth/golden.txt.gz")),
            &gunzip(include_bytes!("data/differential-auth/variants.txt.gz")),
            800,
        )
        .await;
        // Hand-written sequences on one client (oracle/web/auth_cases.py): a
        // URL without credentials after one with them, a redirect into the
        // protected route, other users, a path-less URL, a new client.
        replay(
            include_str!("data/differential-auth-cases/scenarios.txt"),
            include_str!("data/differential-auth-cases/golden.txt"),
            include_str!("data/differential-auth-cases/variants.txt"),
            49,
        )
        .await;
    }
}

async fn replay(scenarios_text: &str, golden: &str, variants_text: &str, min_scenarios: usize) {
    // Other answers Qt gave for the same scenario in other runs
    // (oracle/web/web_http_variants.py)
    let mut variants: HashMap<String, Vec<Vec<String>>> = HashMap::new();
    for (name, lines) in cases(variants_text) {
        variants.entry(name).or_default().push(lines);
    }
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
    // "N": a new HttpRequest from there on
    let fresh: Vec<bool> = {
        let mut out = Vec::new();
        let mut pending = false;
        for f in &scenarios {
            if f[0] == "N" {
                pending = true;
            } else {
                out.push(std::mem::take(&mut pending));
            }
        }
        out
    };
    scenarios.retain(|f| f[0] != "N");
    let expected = cases(golden);
    assert_eq!(
        expected.len(),
        scenarios.len(),
        "golden and scenarios differ in length"
    );
    assert!(
        scenarios.len() >= min_scenarios,
        "the committed run is shorter than {min_scenarios} scenarios"
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let received = Arc::new(Mutex::new(Vec::<u8>::new()));
    let routes = Arc::new(routes);
    tokio::spawn(serve(
        listener,
        routes.clone(),
        received.clone(),
        port.clone(),
    ));

    let log = HttpResponseLog::instance().subscribe();
    let new_request = || HttpRequest::with_client(Client::with_accept_language("en,*".to_string()));
    let mut request = new_request();
    let mut diffs = Vec::new();
    let mut known = 0;
    let mut unstable = 0;
    for ((f, (name, want)), fresh) in scenarios.iter().zip(&expected).zip(&fresh) {
        assert_eq!(&f[1], name);
        if *fresh {
            request = new_request();
        }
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
        // `fe80::1%eth0` fails at once where the oracle ran, but on a machine
        // whose eth0 has a link-local route (GitHub's runners) the SYN goes
        // out and nothing answers until TCP gives up. An interface that is
        // nowhere keeps the case (a scoped link-local address that fails)
        // and its quick failure.
        let url = String::from_utf8(unhex(&f[3]))
            .unwrap()
            .replace("PORT", &port)
            .replace("%25eth0]", "%25nosuchif0]")
            .replace(DOTTED_LOCALHOST, DOTTED_NOWHERE);
        let handle = if f[2] == "GET" {
            request.send_get(&url, &query)
        } else {
            request.send_post(&url, &query)
        };
        tokio::time::timeout(Duration::from_secs(10), handle)
            .await
            .unwrap_or_else(|_| panic!("{name}: no reply in 10 s"))
            .unwrap();
        let r = log.recv_timeout(Duration::from_secs(1)).expect("logged");
        let raw_wire = received.lock().unwrap().clone();
        let wire = String::from_utf8_lossy(&raw_wire).replace(&port, "PORT");
        let mut answers: Vec<Vec<String>> = vec![want.clone()];
        answers.extend(variants.get(name).cloned().unwrap_or_default());
        if let Some(decoded) = last_route(&routes, &raw_wire).and_then(|r| raw_deflate_split(r)) {
            known += 1;
            let body = caspar_web::http::body_text(&decoded);
            for want in &mut answers {
                let fields: Vec<&str> = want[1].split(' ').collect();
                want[1] = format!(
                    "log {} {} {} {}",
                    fields[1],
                    fields[2],
                    fields[3],
                    hex(body.as_bytes())
                );
            }
        }
        let got = [
            format!("wire {}", hex(wire.as_bytes())),
            format!(
                "log {} {} {} {}",
                r.method,
                hex(r
                    .url
                    .replace(&port, "PORT")
                    .replace("%25nosuchif0]", "%25eth0]")
                    .replace(DOTTED_NOWHERE, DOTTED_LOCALHOST)
                    .as_bytes()),
                r.status_code,
                hex(r.body.as_bytes())
            ),
        ];
        let want = &answers[0];
        if answers.len() > 1 {
            unstable += 1;
        }
        if !answers.iter().any(|a| a.as_slice() == got.as_slice()) {
            let url_text = String::from_utf8_lossy(&unhex(&f[3])).into_owned();
            let mut d = format!("{name} {} {url_text:?}", f[2]);
            for (w, g) in want.iter().zip(&got) {
                if w != g {
                    d += &format!("\n  original: {}\n  port:     {}", show(w), show(g));
                }
            }
            diffs.push(d);
        }
    }
    eprintln!(
        "{} scenarios: {known} hit the raw-deflate difference, Qt answered {unstable} in more than one way",
        scenarios.len()
    );
    assert!(
        diffs.is_empty(),
        "{} of {} scenarios differ from the original:\n{}",
        diffs.len(),
        scenarios.len(),
        diffs
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
