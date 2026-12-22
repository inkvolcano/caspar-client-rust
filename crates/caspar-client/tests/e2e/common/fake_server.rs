//! A CasparCG 2.4 server on a local socket that answers what the client asks
//! and keeps every line it was sent, so a test can assert on the AMCP bytes.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

/// One media file as the server lists it in `CLS`.
pub struct Clip {
    pub name: &'static str,
    /// `MOVIE`, `STILL` or `AUDIO`.
    pub kind: &'static str,
    /// Frames, at 1/25.
    pub frames: u32,
}

impl Clip {
    /// A video file `frames` long.
    pub fn movie(name: &'static str, frames: u32) -> Clip {
        Clip {
            name,
            kind: "MOVIE",
            frames,
        }
    }

    /// An image file.
    pub fn still(name: &'static str) -> Clip {
        Clip {
            name,
            kind: "STILL",
            frames: 0,
        }
    }
}

/// The server. It accepts any number of connections (the client opens one
/// per server, and again after a reconnect) and answers each command line.
pub struct FakeServer {
    port: u16,
    lines: Arc<Mutex<Vec<String>>>,
    fail: Arc<Mutex<Option<u16>>>,
}

impl FakeServer {
    /// Starts listening on a free port with `clips` in its media folder.
    pub fn start(clips: Vec<Clip>) -> FakeServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free local port");
        let port = listener.local_addr().unwrap().port();
        let lines = Arc::new(Mutex::new(Vec::new()));
        let fail = Arc::new(Mutex::new(None));
        let clips = Arc::new(clips);
        let seen = Arc::clone(&lines);
        let failing = Arc::clone(&fail);
        thread::spawn(move || {
            for socket in listener.incoming() {
                let Ok(socket) = socket else { break };
                let seen = Arc::clone(&seen);
                let clips = Arc::clone(&clips);
                let failing = Arc::clone(&failing);
                thread::spawn(move || serve(socket, &seen, &clips, &failing));
            }
        });
        FakeServer { port, lines, fail }
    }

    /// From now on, every command that is not polling is refused with
    /// `code`, worded as a CasparCG server words it (`404 PLAY ERROR`,
    /// `400 ERROR` and the command, ...); `None` answers normally again.
    pub fn refuse_commands(&self, code: Option<u16>) {
        *self.fail.lock().unwrap() = code;
    }

    /// The port the client must connect to.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Every line received so far, in order, without the line ending.
    pub fn lines(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }

    /// How many lines have been received: a mark for [`since`](Self::since).
    pub fn mark(&self) -> usize {
        self.lines.lock().unwrap().len()
    }

    /// The lines received after `mark`, leaving out the client's library and
    /// status polling, which runs on its own timers, and the layer resets.
    pub fn since(&self, mark: usize) -> Vec<String> {
        self.lines.lock().unwrap()[mark..]
            .iter()
            .filter(|line| !is_polling(line) && !is_reset(line))
            .cloned()
            .collect()
    }
}

/// What the client asks on its own (on connect and on its refresh timers),
/// not because the operator did something.
pub fn is_polling(line: &str) -> bool {
    const POLLS: [&str; 7] = [
        "VERSION",
        "INFO",
        "CLS",
        "TLS",
        "DATA LIST",
        "THUMBNAIL LIST",
        "THUMBNAIL RETRIEVE",
    ];
    POLLS.iter().any(|poll| line.starts_with(poll))
}

/// The `MIXER c-l CLEAR` that every item sends ahead of its content, which
/// these tests leave out of what they compare.
fn is_reset(line: &str) -> bool {
    let address = line.trim_end().strip_suffix(" CLEAR");
    let address = address.and_then(|line| line.strip_prefix("MIXER "));
    address.is_some_and(|address| address.contains('-'))
}

fn serve(socket: TcpStream, seen: &Mutex<Vec<String>>, clips: &[Clip], fail: &Mutex<Option<u16>>) {
    let Ok(mut writer) = socket.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(socket);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let command = line.trim_end_matches(['\r', '\n']).to_string();
        let reply = match *fail.lock().unwrap() {
            Some(code) if !is_polling(&command) => refusal(code, &command),
            _ => answer(&command, clips),
        };
        seen.lock().unwrap().push(command);
        if writer.write_all(reply.as_bytes()).is_err() {
            return;
        }
    }
}

/// What a CasparCG 2.4 server says to `command`.
fn answer(command: &str, clips: &[Clip]) -> String {
    match command {
        "VERSION SERVER" | "VERSION" => "201 VERSION OK\r\n2.4.3 Stable\r\n".into(),
        "INFO" => "200 INFO OK\r\n1 1080i5000 PLAYING\r\n2 1080i5000 PLAYING\r\n\r\n".into(),
        "CLS" => {
            let mut reply = String::from("200 CLS OK\r\n");
            for clip in clips {
                reply.push_str(&format!(
                    "\"{}\"  {}  6445960 20260101120000 {} 1/25\r\n",
                    clip.name, clip.kind, clip.frames
                ));
            }
            reply.push_str("\r\n");
            reply
        }
        "TLS" => "200 TLS OK\r\n\r\n".into(),
        "DATA LIST" => "200 DATA LIST OK\r\n\r\n".into(),
        "THUMBNAIL LIST" => "200 THUMBNAIL LIST OK\r\n\r\n".into(),
        other => {
            let verb = other.split_whitespace().next().unwrap_or("");
            format!("202 {verb} OK\r\n")
        }
    }
}

/// What a CasparCG server writes when `command` fails with `code`.
fn refusal(code: u16, command: &str) -> String {
    let words: Vec<&str> = command.split_whitespace().collect();
    let name = match words.as_slice() {
        ["CG", _, sub, ..] => format!("CG {sub}"),
        [verb, ..] => verb.to_string(),
        [] => String::new(),
    };
    match code {
        400 => format!("400 ERROR\r\n{command}\r\n"),
        500 => "500 FAILED\r\n".into(),
        401 | 403 | 404 => format!("{code} {name} ERROR\r\n"),
        _ => format!("{code} {name} FAILED\r\n"),
    }
}
