//! A GPI box on an in-memory serial port: answers the client's keep-alives
//! and count requests, and toggles an input when asked.
//!
//! The client's `caspar_gpi::GpiDevice` talks to it through
//! [`SerialOpener`], exactly as it talks to a box on `/dev/ttyUSB0`.

use std::sync::{Arc, Mutex};

use caspar_gpi::serial::{OpenFuture, SerialIo};
use caspar_gpi::SerialOpener;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::mpsc;

/// Inputs and outputs the box says it has.
pub const PORTS: u8 = 8;

/// The opener the client gets, and the switch the soak flips.
#[derive(Clone, Default)]
pub struct GpiBox {
    /// Where toggles go: the box on the port opened last.
    toggles: Arc<Mutex<Option<mpsc::UnboundedSender<u8>>>>,
}

impl GpiBox {
    /// A box with no port opened yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Take input `port` low and back high: one rising edge. False while no
    /// port is open.
    pub fn toggle(&self, port: u8) -> bool {
        self.toggles
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|tx| tx.send(port).is_ok())
    }
}

impl SerialOpener for GpiBox {
    fn open<'a>(&'a self, _port: &'a str, _baud_rate: u32) -> OpenFuture<'a> {
        Box::pin(async move {
            let (client, ours) = tokio::io::duplex(256);
            let (tx, rx) = mpsc::unbounded_channel();
            *self.toggles.lock().unwrap() = Some(tx);
            tokio::spawn(run_box(ours, rx));
            Ok(Box::new(client) as Box<dyn SerialIo>)
        })
    }
}

async fn run_box(port: DuplexStream, mut toggles: mpsc::UnboundedReceiver<u8>) {
    let (mut reader, mut writer) = tokio::io::split(port);
    let mut frame = [0u8; 4];
    loop {
        tokio::select! {
            read = reader.read_exact(&mut frame) => {
                if read.is_err() {
                    return; // The client closed the port.
                }
                let answer: Option<[u8; 4]> = match &frame[..2] {
                    b"a?" => Some(*b"a!\r\n"),
                    b"i?" => Some([b'i', b'0' + PORTS, b'\r', b'\n']),
                    b"o?" => Some([b'o', b'0' + PORTS, b'\r', b'\n']),
                    _ => None, // An output level: nothing to say.
                };
                if let Some(answer) = answer {
                    if writer.write_all(&answer).await.is_err() {
                        return;
                    }
                }
            }
            port = toggles.recv() => {
                let Some(port) = port else { return };
                let digit = b'0' + port;
                let edge = [digit, b'0', b'\r', b'\n', digit, b'1', b'\r', b'\n'];
                if writer.write_all(&edge).await.is_err() {
                    return;
                }
            }
        }
    }
}
