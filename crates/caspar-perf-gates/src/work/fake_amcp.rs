//! A CasparCG server that only lists media: `CLS` answers with
//! `caspar_perf::cls_reply(clips)`, the other Library queries with empty
//! lists, everything else `202 <COMMAND> OK`. It runs on threads of this
//! process; the Library gate times the client side only.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

/// A running server. It stops listening when the process ends; each gate
/// round starts its own on a new port.
#[derive(Debug)]
pub struct FakeAmcp {
    /// The port it listens on (127.0.0.1).
    pub port: u16,
}

impl FakeAmcp {
    /// Starts listening on a free port.
    pub fn start(clips: usize) -> std::io::Result<Self> {
        Self::listing(caspar_perf::cls_reply(clips))
    }

    /// Starts listening on a free port, answering `CLS` with `reply`.
    pub fn listing(reply: Vec<u8>) -> std::io::Result<Self> {
        Self::listing_on("127.0.0.1", reply)
    }

    /// The same on another loopback address: the client tells servers apart
    /// by address (`getDeviceByAddress`), so a show of several needs one
    /// each (Linux answers on all of 127.0.0.0/8).
    pub fn listing_on(address: &str, reply: Vec<u8>) -> std::io::Result<Self> {
        let listener = TcpListener::bind((address, 0))?;
        let port = listener.local_addr()?.port();
        let cls: Arc<Vec<u8>> = Arc::new(reply);
        std::thread::Builder::new()
            .name("fake-amcp".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let cls = Arc::clone(&cls);
                    let _ = std::thread::Builder::new()
                        .name("fake-amcp-conn".into())
                        .spawn(move || serve(stream, &cls));
                }
            })?;
        Ok(Self { port })
    }
}

fn serve(stream: TcpStream, cls: &[u8]) {
    let _ = stream.set_nodelay(true);
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        let reply = answer(line.trim());
        let written = match reply {
            Reply::Cls => writer.write_all(cls),
            Reply::Text(text) => writer.write_all(text.as_bytes()),
        };
        if written.is_err() {
            return;
        }
    }
}

enum Reply {
    Cls,
    Text(String),
}

fn answer(line: &str) -> Reply {
    let verb = line
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    Reply::Text(match verb.as_str() {
        "" => String::new(),
        "CLS" => return Reply::Cls,
        "VERSION" => "201 VERSION OK\r\n2.4.3 perf\r\n".into(),
        "INFO" => "200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n".into(),
        "TLS" => "200 TLS OK\r\n\r\n".into(),
        "DATA" => "200 DATA LIST OK\r\n\r\n".into(),
        "THUMBNAIL" => "200 THUMBNAIL LIST OK\r\n\r\n".into(),
        _ => format!("202 {verb} OK\r\n"),
    })
}
