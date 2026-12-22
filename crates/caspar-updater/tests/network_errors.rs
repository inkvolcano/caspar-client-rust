//! Transport failures read as `QNetworkReply::errorString()` does in Qt 6.4.2:
//! every case of `oracle/network/cases.txt` against
//! `crates/qtcompat/tests/golden/network.golden`.

use caspar_updater::http::{fetch, Request, ReqwestHttp};
use qtcompat::network::testing;

/// OpenSSL's own words for a handshake that failed on something other than
/// the certificate; only Qt's prefix is kept.
const OPENSSL_TEXT: &[&str] = &["tls_to_plain_http"];

// difference: updater/network-error-texts-close-qt-s
#[tokio::test(flavor = "multi_thread")]
async fn transport_failures_read_as_qt_reads_them() {
    let golden = testing::golden();
    let http = ReqwestHttp::with_tls(testing::client_config());
    let mut mismatches = Vec::new();
    for (name, url) in testing::start() {
        let mut request = Request::get(&url);
        // Long enough for the 51 handshakes of `redirects_50` in a debug build
        // on Windows; no case ends by its timeout.
        request.transfer_timeout = Some(std::time::Duration::from_secs(60));
        let reply = fetch(&http, request).await;
        let got = reply.error.clone().unwrap_or_else(|| "ok".to_string());
        let want = &golden[&name].error;
        let same = if OPENSSL_TEXT.contains(&name.as_str()) {
            let prefix = "SSL handshake failed: Error during SSL handshake: ";
            want.starts_with(prefix) && got.starts_with(prefix)
        } else {
            &got == want
        };
        if !same {
            mismatches.push(format!("{name}: got {got:?}, Qt {want:?}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
