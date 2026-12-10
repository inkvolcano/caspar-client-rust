//! `QAbstractSocket` rules that reach the wire without needing a socket.

/// The addresses `QTcpSocket::connectToHost` tries, in order, for the
/// addresses a lookup gave: the whole list, then the whole list again
/// (`QAbstractSocketPrivate::_q_startConnecting`, Qt 6.4: "Try all
/// addresses twice."). A server that refuses sees two connection attempts
/// per address in each attempt of the client's.
pub fn connect_order<T: Clone>(addresses: &[T]) -> Vec<T> {
    addresses.iter().chain(addresses.iter()).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_address_is_tried_twice_list_after_list() {
        assert_eq!(connect_order(&["a"]), ["a", "a"]);
        assert_eq!(
            connect_order(&["::1", "127.0.0.1"]),
            ["::1", "127.0.0.1", "::1", "127.0.0.1"]
        );
        assert!(connect_order::<&str>(&[]).is_empty());
    }
}
