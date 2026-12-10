//! Transport failures read as `QNetworkReply::errorString()` does in Qt 6.4.2,
//! with the status Qt reports beside them: every case of
//! `oracle/network/cases.txt` against
//! `crates/qtcompat/tests/golden/network.golden`.

use caspar_push::http::{Http, Network, Request};
use qtcompat::network::testing;

/// OpenSSL's own words for a handshake that failed on something other than
/// the certificate; only Qt's prefix is kept.
const OPENSSL_TEXT: &[&str] = &["tls_to_plain_http"];

// difference: push/errorstring-wording
#[test]
fn transport_failures_read_as_qt_reads_them() {
    let golden = testing::golden();
    let network = Network::with_tls(testing::client_config());
    let mut mismatches = Vec::new();
    for (name, url) in testing::start() {
        let reply = network.send(Request::new("GET", &url));
        let got = if reply.is_error() {
            reply.error_string()
        } else {
            "ok".to_string()
        };
        let want = &golden[&name];
        let same_text = if OPENSSL_TEXT.contains(&name.as_str()) {
            let prefix = "SSL handshake failed: Error during SSL handshake: ";
            want.error.starts_with(prefix) && got.starts_with(prefix)
        } else {
            got == want.error
        };
        if !same_text || reply.status != want.status {
            mismatches.push(format!(
                "{name}: got {got:?} ({}), Qt {:?} ({})",
                reply.status, want.error, want.status
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
