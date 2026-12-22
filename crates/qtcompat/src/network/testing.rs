//! The servers of `oracle/network/cases.txt`, in Rust, so each HTTP client in
//! the workspace can be held against Qt's answers in
//! `tests/golden/network.golden`. Tests only.

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// `crates/qtcompat`.
fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The test certificates.
pub fn certs_dir() -> PathBuf {
    crate_dir().join("tests/data/tls")
}

/// The CA the tests treat as one the system trusts, as DER.
pub fn trusted_ca() -> CertificateDer<'static> {
    CertificateDer::from_pem_file(certs_dir().join("trusted-ca.crt")).expect("trusted-ca.crt")
}

/// 1 July 2025: the "good" test certificates are valid for two years only,
/// since macOS refuses a server certificate valid for more than 825 days.
#[derive(Debug)]
struct FixedClock;

impl rustls::time_provider::TimeProvider for FixedClock {
    fn current_time(&self) -> Option<rustls::pki_types::UnixTime> {
        Some(rustls::pki_types::UnixTime::since_unix_epoch(
            Duration::from_secs(1_751_328_000),
        ))
    }
}

/// [`super::client_config_with_roots`] trusting [`trusted_ca`] too, at the
/// time the test certificates are for.
pub fn client_config() -> rustls::ClientConfig {
    let mut config =
        super::client_config_with_roots(vec![trusted_ca()]).expect("a client configuration");
    config.time_provider = Arc::new(FixedClock);
    config
}

/// One line of the golden file: Qt's `errorString()` ("ok" for none) and
/// HTTP status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    /// `errorString()`, or "ok".
    pub error: String,
    /// `HttpStatusCodeAttribute`, 0 for none.
    pub status: u16,
}

/// `tests/golden/network.golden`, by case name.
pub fn golden() -> BTreeMap<String, Expected> {
    let text = std::fs::read_to_string(crate_dir().join("tests/golden/network.golden"))
        .expect("network.golden");
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let mut f = l.split('\t');
            let name = f.next().unwrap().to_string();
            let error = f.next().unwrap().to_string();
            let status = f.next().unwrap().parse().unwrap();
            (name, Expected { error, status })
        })
        .collect()
}

/// Every case of `cases.txt` with its server running: `(name, url)`.
pub fn start() -> Vec<(String, String)> {
    let cases = std::fs::read_to_string(crate_dir().join("../../oracle/network/cases.txt"))
        .expect("oracle/network/cases.txt");
    let mut out = Vec::new();
    for line in cases
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
    {
        let mut f = line.split('\t');
        let (name, kind, url) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap());
        if kind == "none" {
            out.push((
                name.to_string(),
                url.replace("{port}", &refusing_port().to_string()),
            ));
            continue;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        {
            let kind = kind.to_string();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let kind = kind.clone();
                    std::thread::spawn(move || handle(&kind, stream));
                }
            });
        }
        out.push((name.to_string(), url.replace("{port}", &port.to_string())));
    }
    out
}

/// A port that refuses connections for the rest of the process: a socket
/// bound to it but never listening. Dropping a listener instead freed the
/// port, and a server started next (in this test or a parallel one) could be
/// handed it, so "refused" was answered (coverage CI, "Connection closed").
/// macOS drops a connection to such a socket without an answer, so there it is
/// port 1, where nothing listens.
fn refusing_port() -> u16 {
    if cfg!(target_os = "macos") {
        return 1;
    }
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
    socket
        .bind(&std::net::SocketAddr::from(([127, 0, 0, 1], 0)).into())
        .unwrap();
    let port = socket.local_addr().unwrap().as_socket().unwrap().port();
    std::mem::forget(socket);
    port
}

fn server_config(name: &str) -> Arc<rustls::ServerConfig> {
    let dir = certs_dir();
    let key = if name == "untrusted-chain" {
        "untrusted"
    } else {
        name
    };
    let chain: Vec<CertificateDer<'static>> =
        CertificateDer::pem_file_iter(dir.join(format!("{name}.crt")))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
    let key = PrivateKeyDer::from_pem_file(dir.join(format!("{key}.key"))).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    Arc::new(
        rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .unwrap(),
    )
}

fn read_request(stream: &mut impl Read) -> String {
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    while !data.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => data.extend_from_slice(&buf[..n]),
        }
    }
    String::from_utf8_lossy(&data).into_owned()
}

fn answer(stream: &mut impl Write, status: &str, headers: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn handle(kind: &str, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    if kind == "redirect" || kind.starts_with("tls:") {
        let name = kind.strip_prefix("tls:").unwrap_or("good");
        let Ok(conn) = rustls::ServerConnection::new(server_config(name)) else {
            return;
        };
        let mut tls = rustls::StreamOwned::new(conn, stream);
        let request = read_request(&mut tls);
        let path = request.split(' ').nth(1).unwrap_or("/").to_string();
        if kind == "redirect" && path == "/insecure" {
            answer(
                &mut tls,
                "302 Found",
                "Location: http://localhost:9/\r\n",
                b"",
            );
        } else if kind == "redirect" && path == "/no-location" {
            answer(&mut tls, "302 Found", "", b"");
        } else if kind == "redirect" && path == "/ftp" {
            answer(
                &mut tls,
                "302 Found",
                "Location: ftp://localhost/x\r\n",
                b"",
            );
        } else if let Some(n) = path
            .strip_prefix("/n")
            .and_then(|n| n.parse::<u32>().ok())
            .filter(|&n| kind == "redirect" && n > 0)
        {
            answer(
                &mut tls,
                "302 Found",
                &format!("Location: /n{}\r\n", n - 1),
                b"",
            );
        } else {
            answer(&mut tls, "200 OK", "", b"ok");
        }
        tls.conn.send_close_notify();
        let _ = tls.flush();
        return;
    }
    match kind {
        "close" => {
            let _ = stream.read(&mut [0u8; 4096]);
        }
        "reset" => {
            let _ = stream.read(&mut [0u8; 4096]);
            let _ = socket2::SockRef::from(&stream).set_linger(Some(Duration::ZERO));
        }
        "not-http" => {
            read_request(&mut stream);
            let _ = stream.write_all(b"NOT HTTP AT ALL\r\n\r\n");
        }
        "short-body" => {
            read_request(&mut stream);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nabc");
        }
        "plain-http" => {
            let _ = stream.read(&mut [0u8; 4096]);
            answer(&mut stream, "400 Bad Request", "", b"");
        }
        other => panic!("unknown server kind {other}"),
    }
}
