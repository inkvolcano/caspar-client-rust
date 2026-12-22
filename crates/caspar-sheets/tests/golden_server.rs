//! `server.golden`: the sheet cache server over a real socket, byte for byte
//! against the original; and tools/test-server.cpp's checks.

mod support;

use caspar_sheets::cache_server::{self, CacheContext, SheetCacheServer};
use caspar_sheets::project::SheetsProjectRegistry;
use caspar_sheets::resolver::SheetDataResolver;
use caspar_sheets::InstallerPacks;
use caspar_sheets::{MemorySettings, Settings, TemplatePacks};
use regex::Regex;
use std::net::IpAddr;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use support::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn scrub(bytes: &[u8], sandbox: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes).into_owned();
    // The port allows X-Template-Token in CORS preflights, the original does
    // not (DIFFERENCES.md); the rest of every answer is compared as it is.
    let text = text.replace("Accept, Origin, X-Template-Token\r\n", "Accept, Origin\r\n");
    let before = text.clone();
    let mut t = text.replace(sandbox, "<sandbox>");
    t = Regex::new(r#""(at|newest)": ?"[^"]*""#)
        .unwrap()
        .replace_all(&t, "\"$1\": \"<time>\"")
        .into_owned();
    t = Regex::new(r#""ageSeconds": ?[-0-9.e+]+"#)
        .unwrap()
        .replace_all(&t, "\"ageSeconds\": <age>")
        .into_owned();
    t = Regex::new(r#""(host|os)": ?"[^"]*""#)
        .unwrap()
        .replace_all(&t, "\"$1\": \"<$1>\"")
        .into_owned();
    if t != before {
        t = Regex::new(r"Content-Length: \d+")
            .unwrap()
            .replace_all(&t, "Content-Length: <scrubbed>")
            .into_owned();
    }
    t.into_bytes()
}

fn with_length(mut request: Vec<u8>) -> Vec<u8> {
    if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
        let length = (request.len() - end - 4).to_string();
        let text = String::from_utf8_lossy(&request).replace("<auto>", &length);
        request = text.into_bytes();
    }
    request
}

async fn send_raw(port: u16, request: &[u8], wait_ms: u64) -> Vec<u8> {
    let Ok(mut socket) = TcpStream::connect(("127.0.0.1", port)).await else {
        return b"NO CONNECTION".to_vec();
    };
    let _ = socket.write_all(request).await;
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(
        Duration::from_millis(wait_ms),
        socket.read_to_end(&mut answer),
    )
    .await;
    answer
}

struct Running {
    port: u16,
    server: SheetCacheServer,
    settings: Arc<MemorySettings>,
    _sandbox: tempfile::TempDir,
    sandbox: String,
}

async fn start(enable_cache: bool, extra: &[(&str, &str)]) -> Running {
    let dir = tempfile::tempdir().unwrap();
    // Resolved, for macOS's /var. Windows would make it a \\?\ path, in which
    // the `/` that Qt's paths are written with is not a separator.
    let sandbox = if cfg!(windows) {
        dir.path().to_string_lossy().replace('\\', "/")
    } else {
        std::fs::canonicalize(dir.path())
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let settings = Arc::new(MemorySettings::new());
    settings.set(
        "SheetsHostCache",
        if enable_cache { "true" } else { "false" },
    );
    settings.set("SheetsCacheDirectory", &format!("{sandbox}/cache"));
    settings.set("SheetsHostCachePort", &port.to_string());
    settings.set("TemplatePushPath", &format!("{sandbox}/templates"));
    settings.set("WebServerAddress", "127.0.0.1");
    std::fs::create_dir_all(format!("{sandbox}/templates")).unwrap();
    for (name, value) in extra {
        settings.set(name, value);
    }

    let dyn_settings: Arc<dyn Settings> = settings.clone();
    let resolver = SheetDataResolver::new(
        dyn_settings.clone(),
        Arc::new(RwLock::new(SheetsProjectRegistry::new())),
    );
    let packs: Arc<dyn TemplatePacks> = Arc::new(InstallerPacks::new(dyn_settings.clone()));
    let ctx = CacheContext {
        settings: dyn_settings,
        resolver,
        packs,
        run_sheet: None,
    };
    let server = SheetCacheServer::new();
    server.start(ctx).await.unwrap();
    Running {
        port,
        server,
        settings,
        _sandbox: dir,
        sandbox,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_server_answers_as_the_original_does() {
    replay_server("server").await;
}

/// Random cases from `oracle/sheets/gen_cases.py` (item 176).
#[tokio::test(flavor = "multi_thread")]
async fn the_server_answers_as_the_original_does_on_random_cases() {
    replay_server("random/server").await;
}

async fn replay_server(mode: &str) {
    let r = start(true, &[]).await;
    assert!(r.server.is_running());
    let fixed = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_767_323_045); // 2026-01-02T03:04:05Z
    let mut out = String::new();

    for line in cases(mode) {
        let (kind, rest) = line.split_once('|').unwrap_or((line.as_str(), ""));
        out += &format!("case {}\n", shows(&line));
        match kind {
            "env" => {
                let (name, value) = rest.split_once('|').unwrap_or((rest, ""));
                r.settings
                    .set(name, &value.replace("<sandbox>", &r.sandbox));
            }
            "file" => {
                let (rel, body) = rest.split_once('|').unwrap();
                std::fs::write(format!("{}/{rel}", r.sandbox), unescape(body)).unwrap();
            }
            "cat" => {
                let path = format!("{}/{rest}", r.sandbox);
                let exists = std::path::Path::new(&path).exists();
                out += &format!(
                    "  exists {} [{}]\n",
                    exists as i32,
                    show(&std::fs::read(&path).unwrap_or_default())
                );
            }
            "count" => {
                let (n, bytes) = cache_server::cached_sheet_count(&*r.settings);
                out += &format!("  {n} files {bytes} bytes\n");
            }
            "clear" => {
                let result = cache_server::clear_cache(&*r.settings);
                let (n, e) = match result {
                    Ok(n) => (n as i64, String::new()),
                    Err(e) => (-1, e),
                };
                out += &format!("  {n} [{}]\n", shows(&e));
            }
            "bypassrule" => {
                let (address, token) = rest.split_once('|').unwrap();
                let peer: IpAddr = address.parse().unwrap();
                let expected = r.settings.get("TemplatePushToken").trim().to_string();
                out += &format!(
                    "  {}\n",
                    cache_server::may_change_bypass(peer, token, &expected) as i32
                );
            }
            "req" => {
                if let Ok(entries) = std::fs::read_dir(format!("{}/cache", r.sandbox)) {
                    for e in entries.flatten() {
                        if e.path().is_file() {
                            let f = std::fs::File::options().write(true).open(e.path()).unwrap();
                            f.set_modified(fixed).unwrap();
                        }
                    }
                }
                let answer = send_raw(r.port, &with_length(unescape(rest)), 1500).await;
                out += &format!("  {}\n", show(&scrub(&answer, &r.sandbox)));
            }
            other => panic!("unknown case {other}"),
        }
    }
    r.server.stop();
    assert_golden(mode, &out);
}

// ---- tools/test-server.cpp ----

fn status_of(answer: &[u8]) -> u16 {
    if !answer.starts_with(b"HTTP/1.1 ") || answer.len() < 12 {
        return 0;
    }
    std::str::from_utf8(&answer[9..12])
        .unwrap_or("0")
        .parse()
        .unwrap_or(0)
}

fn request(method: &str, target: &str, token: Option<&str>, body: &[u8]) -> Vec<u8> {
    let mut head = format!("{method} {target} HTTP/1.1\r\nHost: localhost\r\n");
    if let Some(token) = token {
        head += &format!("X-Template-Token: {token}\r\n");
    }
    if !body.is_empty() {
        head += &format!("Content-Length: {}\r\n", body.len());
    }
    let mut out = (head + "\r\n").into_bytes();
    out.extend_from_slice(body);
    out
}

const TOKEN: &str = "a-token-worth-having";

#[tokio::test(flavor = "multi_thread")]
async fn the_http_parser_survives_a_real_socket() {
    let r = start(
        false,
        &[
            ("TemplatePushEnabled", "true"),
            ("TemplatePushToken", TOKEN),
        ],
    )
    .await;
    // Started for template push alone: the cache being off does not stop it.
    assert!(r.server.is_running(), "the server is listening");
    let root = format!("{}/templates", r.sandbox);
    let port = r.port;

    // Ordinary requests
    assert_eq!(
        status_of(&send_raw(port, &request("GET", "/templates", Some(TOKEN), b""), 3000).await),
        200,
        "a listing with the right token"
    );
    assert_eq!(
        status_of(
            &send_raw(
                port,
                &request("GET", "/templates/info", Some(TOKEN), b""),
                3000
            )
            .await
        ),
        200,
        "identify with the right token"
    );
    assert_eq!(
        status_of(
            &send_raw(
                port,
                &request(
                    "PUT",
                    "/templates/SEVILLE/a.html",
                    Some(TOKEN),
                    b"<h1>hi</h1>"
                ),
                3000
            )
            .await
        ),
        200,
        "a file installed over TCP"
    );
    assert!(
        std::path::Path::new(&format!("{root}/SEVILLE/a.html")).exists(),
        "and it is on disk where it belongs"
    );

    // The token
    assert_eq!(
        status_of(
            &send_raw(
                port,
                &request("GET", "/templates", Some("wrong"), b""),
                3000
            )
            .await
        ),
        401,
        "a wrong token"
    );
    assert_eq!(
        status_of(&send_raw(port, &request("GET", "/templates", None, b""), 3000).await),
        401,
        "no token at all"
    );
    let lower =
        format!("GET /templates HTTP/1.1\r\nhost: localhost\r\nx-template-token: {TOKEN}\r\n\r\n");
    assert_eq!(
        status_of(&send_raw(port, lower.as_bytes(), 3000).await),
        200,
        "a lower-case header name is accepted"
    );

    // Rubbish: an answer or a refusal, and the server still listening.
    let nasty: [(&str, &[u8]); 10] = [
        ("an empty request", b"\r\n\r\n"),
        ("no method or target", b"GARBAGE\r\n\r\n"),
        ("one word", b"GET\r\n\r\n"),
        ("no HTTP version", b"GET /templates\r\n\r\n"),
        (
            "a header with no colon",
            b"GET /templates HTTP/1.1\r\nnonsense\r\n\r\n",
        ),
        ("binary noise", b"\x01\x02\x00\xff\xfe garbage \r\n\r\n"),
        (
            "a negative length",
            b"PUT /templates/A/b.html HTTP/1.1\r\nContent-Length: -5\r\n\r\nxx",
        ),
        (
            "a huge declared length",
            b"PUT /templates/A/b.html HTTP/1.1\r\nContent-Length: 999999999\r\n\r\nxx",
        ),
        (
            "a length of nonsense",
            b"PUT /templates/A/b.html HTTP/1.1\r\nContent-Length: banana\r\n\r\nxx",
        ),
        ("only a newline", b"\n\n"),
    ];
    for (what, bytes) in nasty {
        send_raw(port, bytes, 1200).await;
        assert!(r.server.is_running(), "still listening after {what}");
    }
    let injected = format!(
        "GET /templates HTTP/1.1\r\nX-Template-Token: x\r\nX-Template-Token: {TOKEN}\r\n\r\n"
    );
    send_raw(port, injected.as_bytes(), 1200).await;
    assert!(
        r.server.is_running(),
        "still listening after a repeated header"
    );

    // Bodies that arrive oddly: split across two packets with a gap.
    let split = request(
        "PUT",
        "/templates/SEVILLE/split.html",
        Some(TOKEN),
        b"<h1>whole</h1>",
    );
    let mut socket = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let cut = split.len() - 6;
    socket.write_all(&split[..cut]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    socket.write_all(&split[cut..]).await.unwrap();
    let mut answer = Vec::new();
    let _ =
        tokio::time::timeout(Duration::from_millis(4000), socket.read_to_end(&mut answer)).await;
    assert_eq!(
        status_of(&answer),
        200,
        "a request split across two packets"
    );
    assert_eq!(
        std::fs::read(format!("{root}/SEVILLE/split.html")).unwrap(),
        b"<h1>whole</h1>",
        "and the whole body was used, not the first packet"
    );

    let lying = format!("PUT /templates/SEVILLE/short.html HTTP/1.1\r\nX-Template-Token: {TOKEN}\r\nContent-Length: 5\r\n\r\nHELLOAND MORE THAT SHOULD NOT LAND");
    assert_eq!(
        status_of(&send_raw(port, lying.as_bytes(), 3000).await),
        200,
        "a body longer than its declared length is accepted"
    );
    assert_eq!(
        std::fs::read(format!("{root}/SEVILLE/short.html")).unwrap(),
        b"HELLO",
        "and only the declared length was written"
    );

    // Who may flip bypass
    assert_eq!(
        status_of(&send_raw(port, &request("GET", "/bypass", None, b""), 3000).await),
        200,
        "anyone can read the bypass state"
    );
    assert_eq!(
        status_of(&send_raw(port, &request("GET", "/bypass?on=1", None, b""), 3000).await),
        200,
        "this machine can flip it without a token"
    );
    assert_eq!(
        status_of(&send_raw(port, &request("GET", "/bypass?on=0", None, b""), 3000).await),
        200,
        "and back"
    );
    let lan: IpAddr = "192.168.1.20".parse().unwrap();
    assert!(
        cache_server::may_change_bypass("127.0.0.1".parse().unwrap(), "", TOKEN),
        "127.0.0.1 may change it"
    );
    assert!(
        cache_server::may_change_bypass("::1".parse().unwrap(), "", TOKEN),
        "::1 may change it"
    );
    assert!(
        cache_server::may_change_bypass("::ffff:127.0.0.1".parse().unwrap(), "", TOKEN),
        "a dual-stack listener's view of localhost may change it"
    );
    assert!(
        !cache_server::may_change_bypass(lan, "", TOKEN),
        "a LAN peer with no token may not"
    );
    assert!(
        !cache_server::may_change_bypass(lan, "wrong", TOKEN),
        "nor with the wrong token"
    );
    assert!(
        cache_server::may_change_bypass(lan, TOKEN, TOKEN),
        "a LAN peer with the push token may"
    );
    assert!(
        !cache_server::may_change_bypass(lan, "", ""),
        "no token set and none sent is still refused"
    );

    // Still working afterwards
    assert_eq!(
        status_of(&send_raw(port, &request("GET", "/templates", Some(TOKEN), b""), 3000).await),
        200,
        "an ordinary request still works after all of that"
    );
    assert!(r.server.is_running(), "the server is still listening");
    r.server.stop();
}

// difference: sheets/cache-server-limits
#[test]
fn a_request_announcing_too_large_a_body_is_dropped() {
    use caspar_sheets::cache_server::{parse_request, Parsed, MAX_BODY};
    let head = format!(
        "POST /x HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY + 1
    );
    assert!(matches!(parse_request(head.as_bytes()), Parsed::Abort));
    let head = format!("POST /x HTTP/1.1\r\nContent-Length: {MAX_BODY}\r\n\r\n");
    assert!(matches!(parse_request(head.as_bytes()), Parsed::Incomplete));
}

/// Not in the original (DIFFERENCES.md): a web page's script reaches the
/// server from loopback too, so a request carrying `Origin` needs the token,
/// and wrong tokens sent to /bypass count towards the push lockout.
// difference: sheets/bypass-from-web-page-needs-token
#[tokio::test(flavor = "multi_thread")]
async fn bypass_from_a_web_page_needs_the_token_and_guesses_are_throttled() {
    let r = start(
        true,
        &[
            ("TemplatePushEnabled", "true"),
            ("TemplatePushToken", TOKEN),
        ],
    )
    .await;
    let port = r.port;
    let from_page = |token: Option<&str>| {
        let mut raw = request("GET", "/bypass?on=1", token, b"");
        let at = raw.len() - 2;
        raw.splice(at..at, b"Origin: https://example.com\r\n".iter().copied());
        raw
    };

    assert_eq!(
        status_of(&send_raw(port, &from_page(None), 3000).await),
        403,
        "a script on a web page in this machine's browser may not flip it"
    );
    assert_eq!(
        status_of(&send_raw(port, &from_page(Some(TOKEN)), 3000).await),
        200,
        "with the push token it may"
    );
    assert_eq!(
        status_of(&send_raw(port, &request("GET", "/bypass?on=0", None, b""), 3000).await),
        200,
        "a tool on this machine (no browser headers) still needs no token"
    );
    let from_page_to = |target: &str, token: &str| {
        let mut raw = request("GET", target, Some(token), b"");
        let at = raw.len() - 2;
        raw.splice(at..at, b"Origin: https://example.com\r\n".iter().copied());
        raw
    };
    let fetched = |site: &str| {
        let mut raw = request("GET", "/bypass?on=1", None, b"");
        let at = raw.len() - 2;
        let header = format!("Sec-Fetch-Site: {site}\r\n");
        raw.splice(at..at, header.bytes());
        raw
    };
    for site in ["cross-site", "same-site", "same-origin"] {
        assert_eq!(
            status_of(&send_raw(port, &fetched(site), 3000).await),
            403,
            "an <img>, prefetch or link from a page ({site}) sends no Origin but may not flip it"
        );
    }
    assert_eq!(
        status_of(&send_raw(port, &fetched("None"), 3000).await),
        200,
        "a typed URL or a bookmark in this machine's browser needs no token"
    );

    for _ in 0..5 {
        assert_eq!(
            status_of(&send_raw(port, &from_page(Some("guess")), 3000).await),
            403,
            "a wrong token is refused"
        );
    }
    assert_eq!(
        status_of(&send_raw(port, &from_page(Some(TOKEN)), 3000).await),
        429,
        "five wrong tokens lock the address out, even before the right one"
    );
    assert_eq!(
        status_of(&send_raw(port, &from_page_to("/templates", TOKEN), 3000).await),
        429,
        "the same lockout as template push, for pages"
    );
    r.server.stop();
}

/// A page's wrong guesses from loopback lock out pages, not this machine: a
/// tool or a typed URL needs no token, so the lockout does not apply to it.
// difference: sheets/bypass-from-web-page-needs-token
#[tokio::test(flavor = "multi_thread")]
async fn the_push_lockout_never_stops_this_machine_changing_bypass() {
    let r = start(
        true,
        &[
            ("TemplatePushEnabled", "true"),
            ("TemplatePushToken", TOKEN),
        ],
    )
    .await;
    let port = r.port;
    let mut from_page = request("GET", "/bypass?on=1", Some("guess"), b"");
    let at = from_page.len() - 2;
    from_page.splice(at..at, b"Origin: https://example.com\r\n".iter().copied());
    for _ in 0..5 {
        assert_eq!(status_of(&send_raw(port, &from_page, 3000).await), 403);
    }
    assert_eq!(
        status_of(&send_raw(port, &from_page, 3000).await),
        429,
        "loopback is locked out for pages"
    );

    assert_eq!(
        status_of(&send_raw(port, &request("GET", "/bypass?on=1", None, b""), 3000).await),
        200,
        "a tool on this machine with no token still flips it"
    );
    assert_eq!(r.settings.get("SheetsCacheBypass"), "true");
    let mut typed = request("GET", "/bypass?on=0", None, b"");
    let at = typed.len() - 2;
    typed.splice(at..at, b"Sec-Fetch-Site: none\r\n".iter().copied());
    assert_eq!(
        status_of(&send_raw(port, &typed, 3000).await),
        200,
        "a typed URL in this machine's browser still flips it"
    );
    assert_eq!(r.settings.get("SheetsCacheBypass"), "false");
    assert_eq!(
        status_of(
            &send_raw(
                port,
                &request("GET", "/bypass?on=1", Some("stale"), b""),
                3000
            )
            .await
        ),
        200,
        "a tool that sends an old token is still this machine, and is not counted"
    );
    r.server.stop();
}

/// A browser asks before sending X-Template-Token across origins; the
/// preflight's answer has to name it, or no page can push templates.
// difference: sheets/cors-allows-template-token
#[tokio::test(flavor = "multi_thread")]
async fn cors_preflight_allows_the_template_token() {
    let r = start(true, &[("TemplatePushEnabled", "true")]).await;
    let mut preflight = request("OPTIONS", "/templates/pack/index.html", None, b"");
    let at = preflight.len() - 2;
    preflight.splice(
        at..at,
        b"Origin: http://pusher.local\r\nAccess-Control-Request-Method: PUT\r\nAccess-Control-Request-Headers: x-template-token\r\n"
            .iter()
            .copied(),
    );
    let answer = String::from_utf8_lossy(&send_raw(r.port, &preflight, 3000).await).into_owned();
    assert!(answer.starts_with("HTTP/1.1 204"), "{answer}");
    let allowed = answer
        .lines()
        .find_map(|l| l.strip_prefix("Access-Control-Allow-Headers: "))
        .expect("an Allow-Headers line");
    assert!(
        allowed
            .split(", ")
            .any(|h| h.eq_ignore_ascii_case("X-Template-Token")),
        "{allowed}"
    );
    r.server.stop();
}

/// A page in the operator's browser and the Push tool both come from
/// loopback. A page's wrong guesses lock out pages only, so a drive-by page
/// cannot stop the show's template push.
// difference: sheets/page-guesses-lock-out-pages-only
#[tokio::test(flavor = "multi_thread")]
async fn a_web_page_cannot_lock_the_push_tool_out() {
    let r = start(
        true,
        &[
            ("TemplatePushEnabled", "true"),
            ("TemplatePushToken", TOKEN),
        ],
    )
    .await;
    let port = r.port;
    let from_page = |target: &str, token: &str| {
        let mut raw = request("GET", target, Some(token), b"");
        let at = raw.len() - 2;
        raw.splice(at..at, b"Origin: http://evil.example\r\n".iter().copied());
        raw
    };
    for target in [
        "/templates",
        "/bypass?on=1",
        "/templates",
        "/bypass?on=1",
        "/templates",
    ] {
        let status = status_of(&send_raw(port, &from_page(target, "guess"), 3000).await);
        assert!(status == 401 || status == 403, "{target}: {status}");
    }
    assert_eq!(
        status_of(&send_raw(port, &from_page("/templates", TOKEN), 3000).await),
        429,
        "pages are locked out"
    );
    assert_eq!(
        status_of(&send_raw(port, &request("GET", "/templates", Some(TOKEN), b""), 3000).await),
        200,
        "the Push tool on this machine, with the right token, is not"
    );
    r.server.stop();
}

/// The right token on /bypass clears the address's count of wrong ones, as
/// it does on /templates: four wrong, one right, four wrong is no lockout.
// difference: sheets/bypass-from-web-page-needs-token
#[tokio::test(flavor = "multi_thread")]
async fn a_good_bypass_token_clears_the_wrong_token_count() {
    let r = start(
        true,
        &[
            ("TemplatePushEnabled", "true"),
            ("TemplatePushToken", TOKEN),
        ],
    )
    .await;
    let port = r.port;
    let from_page = |token: &str| {
        let mut raw = request("GET", "/bypass?on=1", Some(token), b"");
        let at = raw.len() - 2;
        raw.splice(at..at, b"Origin: http://pusher.local\r\n".iter().copied());
        raw
    };
    for _ in 0..4 {
        assert_eq!(
            status_of(&send_raw(port, &from_page("guess"), 3000).await),
            403
        );
    }
    assert_eq!(
        status_of(&send_raw(port, &from_page(TOKEN), 3000).await),
        200
    );
    for _ in 0..4 {
        assert_eq!(
            status_of(&send_raw(port, &from_page("typo"), 3000).await),
            403
        );
    }
    assert_eq!(
        status_of(&send_raw(port, &from_page(TOKEN), 3000).await),
        200,
        "the count started again after the right token"
    );
    r.server.stop();
}
