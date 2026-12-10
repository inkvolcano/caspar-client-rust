//! `Widgets/NdiSourceQuery`: asks a CasparCG server which NDI sources it can
//! see (AMCP `NDI LIST`) on a connection of its own, so the reply never mixes
//! with the client's main AMCP traffic. The server is the one that will
//! receive the source, so its list is the one that counts, not this machine's.

use crate::services::ndi_input_rules;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(5);

/// The sources, and a problem that is empty when the server answered with a
/// list (which may itself be empty).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NdiSourceAnswer {
    /// The sources' names.
    pub sources: Vec<String>,
    /// Why there is no list, or empty.
    pub problem: String,
}

impl NdiSourceAnswer {
    fn problem(problem: impl Into<String>) -> Self {
        Self {
            sources: Vec::new(),
            problem: problem.into(),
        }
    }
}

/// A question on its way. Answers once.
pub struct NdiSourceQuery {
    answer: mpsc::Receiver<NdiSourceAnswer>,
    done: bool,
}

impl NdiSourceQuery {
    /// `NdiSourceQuery::ask`.
    pub fn ask(address: &str, port: u16) -> Self {
        let (send, answer) = mpsc::channel();
        let address = address.to_string();
        let on_failure = send.clone();
        let spawned = std::thread::Builder::new()
            .name("NdiSourceQuery".to_string())
            .spawn(move || {
                let _ = send.send(query(&address, port, TIMEOUT));
            });
        if spawned.is_err() {
            let _ = on_failure.send(NdiSourceAnswer::problem(
                "Could not reach the server: no thread to ask on",
            ));
        }
        Self {
            answer,
            done: false,
        }
    }

    /// The answer, the first time it is there; `None` before and after.
    pub fn poll(&mut self) -> Option<NdiSourceAnswer> {
        if self.done {
            return None;
        }
        let answer = self.answer.try_recv().ok()?;
        self.done = true;
        Some(answer)
    }
}

/// Ask and wait for the answer, at most `timeout`.
pub fn query(address: &str, port: u16, timeout: Duration) -> NdiSourceAnswer {
    const NO_ANSWER: &str = "The server did not answer within 5 seconds.";
    let started = Instant::now();
    let left = |started: Instant| {
        timeout
            .checked_sub(started.elapsed())
            .filter(|d| !d.is_zero())
    };
    let unreachable = |e: &std::io::Error| {
        NdiSourceAnswer::problem(format!("Could not reach the server: {}", error_text(e)))
    };

    let targets = match (address, port).to_socket_addrs() {
        Ok(targets) => targets.collect::<Vec<_>>(),
        Err(_) => return NdiSourceAnswer::problem("Could not reach the server: Host not found"),
    };
    if targets.is_empty() {
        return NdiSourceAnswer::problem("Could not reach the server: Host not found");
    }

    // Every address, then the whole list again, as QTcpSocket::connectToHost
    // tries them; an error only once all have failed.
    let mut connected = None;
    let mut failure = None;
    for target in qtcompat::socket::connect_order(&targets) {
        let Some(remaining) = left(started) else {
            return NdiSourceAnswer::problem(NO_ANSWER);
        };
        match TcpStream::connect_timeout(&target, remaining) {
            Ok(socket) => {
                connected = Some(socket);
                break;
            }
            Err(e) => failure = Some(e),
        }
    }
    let mut socket = match (connected, failure) {
        (Some(socket), _) => socket,
        (None, Some(e)) if e.kind() == std::io::ErrorKind::TimedOut => {
            return NdiSourceAnswer::problem(NO_ANSWER)
        }
        (None, Some(e)) => return unreachable(&e),
        (None, None) => return NdiSourceAnswer::problem(NO_ANSWER),
    };
    if let Err(e) = socket.write_all(b"NDI LIST\r\n") {
        return unreachable(&e);
    }

    let mut reply: Vec<u8> = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let Some(remaining) = left(started) else {
            return NdiSourceAnswer::problem(NO_ANSWER);
        };
        let _ = socket.set_read_timeout(Some(remaining));
        match socket.read(&mut buffer) {
            Ok(0) => {
                return NdiSourceAnswer::problem(
                    "Could not reach the server: The remote host closed the connection",
                )
            }
            Ok(read) => reply.extend_from_slice(&buffer[..read]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return NdiSourceAnswer::problem(NO_ANSWER);
            }
            Err(e) => return unreachable(&e),
        }

        let text = String::from_utf8_lossy(&reply);
        if !ndi_input_rules::reply_complete(&text) {
            continue;
        }
        return if text.starts_with("200") {
            NdiSourceAnswer {
                sources: ndi_input_rules::parse_list(&text),
                problem: String::new(),
            }
        } else {
            NdiSourceAnswer::problem(
                "The server could not list NDI sources. Its NDI runtime may be missing, or the server is older than 2.4.",
            )
        };
    }
}

/// The words Qt's socket uses for the errors an operator meets, so the
/// message reads as it did.
fn error_text(error: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match error.kind() {
        ConnectionRefused => "Connection refused".to_string(),
        ConnectionReset | ConnectionAborted | UnexpectedEof => {
            "The remote host closed the connection".to_string()
        }
        TimedOut => "Connection timed out".to_string(),
        _ => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A server that answers one connection with `reply` after reading the command.
    fn server(reply: &'static [u8]) -> (u16, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let thread = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut asked = [0u8; 64];
            let read = socket.read(&mut asked).unwrap();
            // In two pieces, as a network delivers it.
            let half = reply.len() / 2;
            socket.write_all(&reply[..half]).unwrap();
            socket.flush().unwrap();
            std::thread::sleep(Duration::from_millis(30));
            socket.write_all(&reply[half..]).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            String::from_utf8_lossy(&asked[..read]).to_string()
        });
        (port, thread)
    }

    #[test]
    fn the_server_is_asked_and_its_list_read() {
        let (port, thread) = server(b"200 NDI LIST OK\r\n1 \"PLAYOUT (GFX 1)\" 10.0.0.5:5961\r\n2 \"CAM (One)\" 10.0.0.6:5961\r\n\r\n");
        let answer = query("127.0.0.1", port, TIMEOUT);
        assert_eq!(
            thread.join().unwrap(),
            "NDI LIST\r\n",
            "exactly the command, on a connection of its own"
        );
        assert_eq!(
            answer,
            NdiSourceAnswer {
                sources: vec!["PLAYOUT (GFX 1)".to_string(), "CAM (One)".to_string()],
                problem: String::new()
            }
        );
    }

    #[test]
    fn a_server_with_no_sources_answers_with_an_empty_list_and_no_problem() {
        let (port, thread) = server(b"200 NDI LIST OK\r\n\r\n");
        let answer = query("127.0.0.1", port, TIMEOUT);
        thread.join().unwrap();
        assert_eq!(
            answer,
            NdiSourceAnswer {
                sources: Vec::new(),
                problem: String::new()
            }
        );
    }

    #[test]
    fn a_server_that_cannot_list_says_why_it_might_be() {
        let (port, thread) = server(b"400 ERROR\r\nNDI LIST\r\n");
        let answer = query("127.0.0.1", port, TIMEOUT);
        thread.join().unwrap();
        assert_eq!(answer.problem, "The server could not list NDI sources. Its NDI runtime may be missing, or the server is older than 2.4.");
    }

    #[test]
    fn a_server_that_is_not_there_is_said_to_be_unreachable() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let answer = query("127.0.0.1", port, TIMEOUT);
        assert_eq!(
            answer.problem,
            "Could not reach the server: Connection refused"
        );
    }

    #[test]
    fn a_server_that_says_nothing_is_given_up_on() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let thread = std::thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            std::thread::sleep(Duration::from_millis(400));
            drop(socket);
        });
        let answer = query("127.0.0.1", port, Duration::from_millis(150));
        thread.join().unwrap();
        assert_eq!(
            answer.problem,
            "The server did not answer within 5 seconds."
        );
    }

    #[test]
    fn the_question_answers_once() {
        let (port, thread) = server(b"200 NDI LIST OK\r\n\r\n");
        let mut question = NdiSourceQuery::ask("127.0.0.1", port);
        let started = Instant::now();
        let mut answer = None;
        while answer.is_none() && started.elapsed() < Duration::from_secs(5) {
            answer = question.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        thread.join().unwrap();
        assert!(answer.is_some_and(|a| a.problem.is_empty()));
        assert!(question.poll().is_none());
    }
}
