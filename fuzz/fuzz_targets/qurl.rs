//! URLs typed into web devices and HTTP requests: the `QUrl` port in
//! qtcompat (parse, IDNA, IPv4/IPv6 hosts, recoding, `resolved`) and the
//! request line built from it.
//!
//! Besides "no panic": a valid URL's string form parses to the same string,
//! and its request line and Host header cannot be broken by the URL.
#![no_main]

use caspar_web::http::{encode_request, Method};
use libfuzzer_sys::fuzz_target;
use qtcompat::url::QUrl;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let (base, relative) = text.split_once('\n').unwrap_or((&text, ""));

    let url = QUrl::parse(base);
    let _ = QUrl::from_encoded(base.as_bytes());
    let _ = url.host();
    let _ = url.host_encoded();
    let _ = url.port_or(80);
    let _ = url.credentials();
    let _ = url.request_uri();
    let _ = url.query_encoded();
    let shown = url.to_qstring();
    let _ = url.to_encoded();

    if url.is_valid() && !url.is_relative() {
        // An IPv6 zone id may hold a ']' and, decoded from "%3A", a ':'
        // after it; shown again, that ':' reads as a port and the URL is
        // invalid. Qt 6.4 does the same ("ep://[::1%25a]%3A9]" shows as
        // "ep://[::1%25a]:9]", which QUrl rejects), so only other URLs must
        // come back the same.
        let zone_with_bracket = url.host_encoded().contains(']');
        let reparsed = QUrl::parse(&shown);
        assert!(
            zone_with_bracket || reparsed.to_qstring() == shown,
            "to_qstring does not round-trip: {shown:?} came back as {:?}",
            reparsed.to_qstring()
        );
        let request = encode_request(Method::Get, &url, None, "en,*", None);
        // Nothing in the URL may end the request line or the Host header early.
        let head = String::from_utf8_lossy(&request);
        let mut lines = head.split("\r\n");
        let request_line = lines.next().unwrap();
        assert_eq!(
            request_line.split(' ').count(),
            3,
            "request line: {request_line:?}"
        );
        let host_line = lines.next().unwrap();
        assert!(
            host_line.starts_with("Host: ") && !host_line.contains(['\r', '\n']),
            "{host_line:?}"
        );
        let _ = url.resolved(&QUrl::parse(relative));
    }
});
