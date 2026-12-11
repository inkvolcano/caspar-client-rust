//! `QTcpServer::listen(address, port)` on tokio: the one place the ports
//! open a listening socket the way Qt does.
//!
//! * `QHostAddress::Any` ([`listen_any`]) is dual stack: one IPv6 socket that
//!   also takes IPv4. A `::` socket is IPv6-only by default on Windows, so
//!   dual stack is asked for explicitly. IPv4 alone is used only when the
//!   system has no IPv6 (or no dual-stack sockets). Every other failure is
//!   returned: falling back on, say, a port in use would let Windows, where
//!   the IPv4 side of a dual-stack port is not held for it, "listen" on a port
//!   another listener owns. Qt reported "Unable to listen" there.
//! * A given address ([`listen`]) is bound as it is, with its scope id turned
//!   into an interface index as Qt does (a number is used as it is, a name is
//!   looked up; an unknown name binds with no scope).
//! * On Unix the address is reused (`SO_REUSEADDR`), as `QTcpServer` does, so
//!   a restarted listener does not wait out TIME_WAIT.
//!
//! Must be called inside a tokio runtime.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};

use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::TcpListener;

use crate::ip::HostAddress;

/// The listen backlog.
const BACKLOG: i32 = 128;

/// `EAFNOSUPPORT` / `WSAEAFNOSUPPORT`: the system has no IPv6.
fn is_no_ipv6(error: &io::Error) -> bool {
    if error.kind() == io::ErrorKind::AddrNotAvailable {
        return true;
    }
    #[cfg(target_os = "linux")]
    const EAFNOSUPPORT: i32 = 97;
    #[cfg(windows)]
    const EAFNOSUPPORT: i32 = 10047;
    #[cfg(not(any(target_os = "linux", windows)))]
    const EAFNOSUPPORT: i32 = 47; // macOS and the BSDs
    error.raw_os_error() == Some(EAFNOSUPPORT)
}

fn listen_on(socket: Socket, address: SocketAddr) -> io::Result<Socket> {
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.bind(&address.into())?;
    socket.listen(BACKLOG)?;
    Ok(socket)
}

fn into_tokio(socket: Socket) -> io::Result<TcpListener> {
    socket.set_nonblocking(true)?;
    TcpListener::from_std(socket.into())
}

/// `QTcpServer::listen(QHostAddress::Any, port)`. Port 0 picks a free port.
pub fn listen_any(port: u16) -> io::Result<TcpListener> {
    let any_v6 = SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, port, 0, 0));
    let any_v4 = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port));
    let ipv4_only = || {
        listen_on(
            Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?,
            any_v4,
        )
    };

    let socket = match Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP)) {
        Err(_) => ipv4_only()?,
        Ok(v6) => match v6.set_only_v6(false) {
            Err(_) => ipv4_only()?,
            Ok(()) => match listen_on(v6, any_v6) {
                Ok(socket) => socket,
                Err(e) if is_no_ipv6(&e) => ipv4_only()?,
                Err(e) => return Err(e),
            },
        },
    };
    into_tokio(socket)
}

/// `QTcpServer::listen(address, port)`; `None` is `QHostAddress::Any`.
pub fn listen(address: Option<&HostAddress>, port: u16) -> io::Result<TcpListener> {
    let Some(address) = address else {
        return listen_any(port);
    };
    let (domain, socket_address) = match address.ip() {
        IpAddr::V4(v4) => (Domain::IPV4, SocketAddr::V4(SocketAddrV4::new(v4, port))),
        IpAddr::V6(v6) => (
            Domain::IPV6,
            SocketAddr::V6(SocketAddrV6::new(
                v6,
                port,
                0,
                scope_index(address.scope_id()),
            )),
        ),
    };
    let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
    into_tokio(listen_on(socket, socket_address)?)
}

/// `QNetworkInterface::interfaceIndexFromName` as the socket engine uses it:
/// a number is the index, a name is looked up, anything else is 0.
#[allow(unsafe_code)] // if_nametoindex: see docs/unsafe.md
pub fn scope_index(scope_id: &str) -> u32 {
    if scope_id.is_empty() {
        return 0;
    }
    if let Ok(index) = scope_id.parse::<u32>() {
        return index;
    }
    #[cfg(unix)]
    {
        let Ok(name) = std::ffi::CString::new(scope_id) else {
            return 0;
        };
        // SAFETY: if_nametoindex only reads the NUL-terminated string it is
        // given, and `name` (a CString, so NUL-terminated with no interior
        // NUL) outlives the call. It returns 0 for an unknown name.
        unsafe { libc::if_nametoindex(name.as_ptr()) }
    }
    #[cfg(not(unix))]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_index_numbers_names_and_junk() {
        assert_eq!(scope_index(""), 0);
        assert_eq!(scope_index("7"), 7);
        // Exercises the if_nametoindex call: unknown names, and names a
        // CString cannot hold, are 0 rather than a read past the string.
        assert_eq!(scope_index("no-such-interface0"), 0);
        assert_eq!(scope_index("lo\0junk"), 0);
        #[cfg(target_os = "linux")]
        assert_ne!(scope_index("lo"), 0);
        #[cfg(target_os = "macos")]
        assert_ne!(scope_index("lo0"), 0);
    }

    #[tokio::test]
    async fn any_takes_ipv4_and_reports_the_port() {
        let listener = listen_any(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_ne!(port, 0);
        let (accepted, connected) = tokio::join!(
            listener.accept(),
            tokio::net::TcpStream::connect(("127.0.0.1", port))
        );
        accepted.unwrap();
        connected.unwrap();
    }

    #[tokio::test]
    async fn a_given_address_is_bound_as_qt_parses_it() {
        let address = HostAddress::parse(" 127.1 ").unwrap();
        let listener = listen(Some(&address), 0).unwrap();
        assert_eq!(
            listener.local_addr().unwrap().ip(),
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
    }

    #[tokio::test]
    async fn a_port_in_use_is_an_error_not_a_fallback() {
        let first = listen_any(0).unwrap();
        let port = first.local_addr().unwrap().port();
        assert!(listen_any(port).is_err());
    }

    #[test]
    fn scope_ids() {
        assert_eq!(scope_index(""), 0);
        assert_eq!(scope_index("7"), 7);
        assert_eq!(scope_index("no-such-interface-x"), 0);
        #[cfg(target_os = "linux")]
        assert_ne!(scope_index("lo"), 0);
    }
}
