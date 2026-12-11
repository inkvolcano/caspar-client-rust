//! Port of `Osc/OscSender`: one OSC message per call, over UDP.

use std::fmt;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket};

use crate::outbound::{OutboundPacketStream, StreamError, IMMEDIATE};
use crate::value::OscValue;

/// oscpack's `OutboundPacketStream` in `OscSender::send` is 256 bytes.
pub const SEND_BUFFER_SIZE: usize = 256;

/// The datagram `OscSender::send(address, port, path, value, useBundle)` puts
/// on the wire, byte for byte.
///
/// - `Bool` is a `T`/`F` tag, `Double` a `d`, `Float` an `f`, `Int` an `i`
///   and `String` an `s` (UTF-8).
/// - Any other value (`LongLong`) adds no message: with `use_bundle` an empty
///   bundle is sent, without it an empty datagram, as the original did.
/// - The path and a string are cut at their first NUL, as C strings.
/// - A message that does not fit in 256 bytes is [`StreamError::OutOfBufferMemory`]
///   at the same length the original refused it. (There the exception left
///   `send` uncaught and ended the client; see DIFFERENCES.md.)
pub fn encode(path: &str, value: &OscValue, use_bundle: bool) -> Result<Vec<u8>, StreamError> {
    let mut stream = OutboundPacketStream::new(SEND_BUFFER_SIZE);
    if use_bundle {
        stream.begin_bundle(IMMEDIATE)?;
    }
    let path = path.as_bytes();
    match value {
        OscValue::Bool(b) => message(&mut stream, path, |s| s.bool(*b))?,
        OscValue::Double(d) => message(&mut stream, path, |s| s.double(*d))?,
        OscValue::Float(f) => message(&mut stream, path, |s| s.float(*f))?,
        OscValue::Int(i) => message(&mut stream, path, |s| s.int32(*i))?,
        OscValue::String(text) => message(&mut stream, path, |s| s.string(text.as_bytes()))?,
        OscValue::LongLong(_) => {}
    }
    if use_bundle {
        stream.end_bundle()?;
    }
    Ok(stream.data().to_vec())
}

fn message(
    stream: &mut OutboundPacketStream,
    path: &[u8],
    argument: impl FnOnce(&mut OutboundPacketStream) -> Result<(), StreamError>,
) -> Result<(), StreamError> {
    stream.begin_message(path)?;
    argument(stream)?;
    stream.end_message()
}

/// Why a send did not happen.
#[derive(Debug)]
pub enum SendError {
    /// The message does not fit the 256 byte buffer.
    Encode(StreamError),
    /// The host name has no IPv4 address.
    Resolve(String),
    /// The socket failed.
    Io(io::Error),
}

impl fmt::Display for SendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SendError::Encode(e) => write!(f, "{e}"),
            SendError::Resolve(host) => write!(f, "unable to resolve {host}"),
            SendError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SendError {}

/// Resolves the address the way `IpEndpointName(const char*)` does
/// (`gethostbyname`): IPv4 only, first address.
fn resolve(address: &str, port: u16) -> Result<SocketAddr, SendError> {
    if let Ok(ip) = address.parse::<Ipv4Addr>() {
        return Ok(SocketAddr::V4(SocketAddrV4::new(ip, port)));
    }
    (address, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut addrs| addrs.find(SocketAddr::is_ipv4))
        .ok_or_else(|| SendError::Resolve(address.to_owned()))
}

/// Sends OSC messages, one UDP datagram each.
#[derive(Debug, Default, Clone, Copy)]
pub struct OscSender;

impl OscSender {
    /// Creates an `OscSender` with the original's defaults.
    pub fn new() -> Self {
        Self
    }

    /// `OscSender::send`: encodes, connects a fresh UDP socket to
    /// `address:port` and sends. Blocking, as the original was; it only
    /// resolves and sends one datagram.
    ///
    /// Unlike the original, a host that does not resolve is an error. There
    /// `gethostbyname` failing gave address 0, and the message went to
    /// 0.0.0.0 (this machine, on Linux).
    pub fn send(
        &self,
        address: &str,
        port: u16,
        path: &str,
        value: &OscValue,
        use_bundle: bool,
    ) -> Result<(), SendError> {
        let packet = encode(path, value, use_bundle).map_err(SendError::Encode)?;
        let target = resolve(address, port)?;
        let socket = UdpSocket::bind(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)))
            .map_err(SendError::Io)?;
        socket.connect(target).map_err(SendError::Io)?;
        // oscpack ignores what send() returns.
        let _ = socket.send(&packet);
        Ok(())
    }
}
